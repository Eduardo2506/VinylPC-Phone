use super::dsp::{gain, Line};
use super::kinds::{Kind, Plugin};
use super::meter::{LoudnessMeter, NONE};
use super::{Bus, Focus, Mix, BUSES, MASTER};
use std::array::from_fn;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

const CHUNK: usize = 512;
const WATCHED: u32 = 24;
const SWITCH_SECS: f32 = 0.03;

type Plane = Box<[f32; CHUNK]>;

fn plane() -> Plane {
    Box::new([0.0; CHUNK])
}

fn get(x: &AtomicU32) -> f32 {
    f32::from_bits(x.load(Relaxed))
}

fn put(x: &AtomicU32, v: f32) {
    x.store(v.to_bits(), Relaxed);
}

fn raise(x: &AtomicU32, v: f32) {
    if v > get(x) {
        put(x, v);
    }
}

struct SlotControl {
    uid: u64,
    kind: &'static Kind,
    values: Vec<AtomicU32>,
    version: AtomicU32,
    bypass: AtomicBool,
    reading: AtomicU32,
}

impl SlotControl {
    fn set(&self, values: &[f32], bypass: bool) {
        self.bypass.store(bypass, Relaxed);
        let mut moved = false;
        for (kept, v) in self.values.iter().zip(values) {
            moved |= kept.swap(v.to_bits(), Relaxed) != v.to_bits();
        }
        if moved {
            self.version.fetch_add(1, std::sync::atomic::Ordering::Release);
        }
    }
}

struct Node {
    control: Arc<SlotControl>,
    plugin: Box<dyn Plugin>,
    seen: u32,
    wet: f32,
    latency: usize,
    held: [Line; 2],
    values: Vec<f32>,
}

struct Edge {
    from: Option<usize>,
    delay: usize,
    level: f32,
    lines: [Line; 2],
}

struct Channel {
    id: usize,
    focus: Focus,
    sends: u32,
    nodes: Vec<Node>,
    edges: Vec<Edge>,
    sound: [Plane; 2],
    gain: f32,
    pan: f32,
}

pub struct Graph {
    rate: f32,
    channels: Vec<Channel>,
}

#[derive(Default)]
struct Strip {
    gain: AtomicU32,
    pan: AtomicU32,
    mute: AtomicBool,
    solo: AtomicBool,
    peaks: [AtomicU32; 2],
}

#[derive(PartialEq)]
struct Shape {
    rate: f32,
    buses: Vec<(usize, bool, Focus, Vec<usize>, Vec<(u64, &'static str)>)>,
}

#[derive(Default)]
struct Desk {
    rate: f32,
    mix: Option<Mix>,
    shape: Option<Shape>,
    slots: Vec<Arc<SlotControl>>,
}

#[derive(Default)]
pub struct MixerControl {
    on: AtomicBool,
    strips: [Strip; BUSES + 1],
    sends: [[AtomicU32; BUSES + 1]; BUSES],
    watched: AtomicU32,
    restart: AtomicBool,
    loudness: [AtomicU32; 5],
    fresh: Mutex<Option<Box<Graph>>>,
    spent: Mutex<Vec<Box<Graph>>>,
    desk: Mutex<Desk>,
}

impl MixerControl {
    pub fn opened(&self, rate: u32) {
        if let Ok(mut desk) = self.desk.lock() {
            desk.rate = rate as f32;
            desk.shape = None;
            if let Some(mix) = desk.mix.take() {
                self.lay(&mut desk, mix);
            }
        }
    }

    pub fn set(&self, mix: &Mix) {
        if let Ok(mut desk) = self.desk.lock() {
            if desk.mix.as_ref() != Some(mix) {
                self.lay(&mut desk, mix.clone());
            }
        }
        if let Ok(mut spent) = self.spent.try_lock() {
            spent.clear();
        }
    }

    fn lay(&self, desk: &mut Desk, mix: Mix) {
        for bus in mix.all() {
            let strip = &self.strips[bus.id];
            put(&strip.gain, bus.gain_db);
            put(&strip.pan, bus.pan);
            strip.mute.store(bus.mute, Relaxed);
            strip.solo.store(bus.solo, Relaxed);
            if !bus.is_master() {
                (0..=MASTER).for_each(|to| put(&self.sends[bus.id][to], bus.send(to)));
            }
        }
        let kept = std::mem::take(&mut desk.slots);
        for slot in mix.all().flat_map(|b| &b.slots) {
            let Some(kind) = slot.kind() else { continue };
            let old = kept.iter().find(|c| c.uid == slot.uid && c.kind.key == kind.key).cloned();
            let control = old.unwrap_or_else(|| {
                let values = kind.usual().iter().map(|v| AtomicU32::new(v.to_bits())).collect();
                Arc::new(SlotControl { uid: slot.uid, kind, values, version: AtomicU32::new(1), bypass: AtomicBool::new(slot.bypass), reading: AtomicU32::new(0) })
            });
            control.set(&slot.values, slot.bypass);
            desk.slots.push(control);
        }
        let of = |b: &Bus| (b.id, b.song_in, b.focus, b.sends.iter().map(|s| s.0).collect(), b.slots.iter().filter_map(|s| Some((s.uid, s.kind()?.key))).collect());
        let shape = Shape { rate: desk.rate, buses: mix.all().map(of).collect() };
        if mix.on && desk.rate > 0.0 && desk.shape.as_ref() != Some(&shape) {
            let graph = Graph::new(desk.rate, &mix, &desk.slots);
            if let Ok(mut fresh) = self.fresh.lock() {
                *fresh = Some(Box::new(graph));
            }
            desk.shape = Some(shape);
        }
        self.on.store(mix.on, Relaxed);
        desk.mix = Some(mix);
    }

    pub fn watch(&self) {
        self.watched.store(WATCHED, Relaxed);
    }

    pub fn peaks(&self, bus: usize) -> [f32; 2] {
        from_fn(|side| f32::from_bits(self.strips[bus].peaks[side].swap(0, Relaxed)))
    }

    pub fn loudness(&self) -> [f32; 5] {
        from_fn(|i| {
            let v = get(&self.loudness[i]);
            if v == 0.0 { NONE } else { v }
        })
    }

    pub fn restart(&self) {
        self.restart.store(true, Relaxed);
    }

    pub fn reading(&self, uid: u64) -> f32 {
        self.desk.lock().ok().and_then(|d| d.slots.iter().find(|c| c.uid == uid).map(|c| get(&c.reading))).unwrap_or(0.0)
    }
}

impl Graph {
    fn new(rate: f32, mix: &Mix, controls: &[Arc<SlotControl>]) -> Self {
        let mut waiting: Vec<&Bus> = mix.buses.iter().collect();
        let mut order: Vec<&Bus> = Vec::new();
        while !waiting.is_empty() {
            let ready = |b: &&Bus| waiting.iter().all(|other| other.send(b.id) <= 0.0);
            let at = waiting.iter().position(ready).unwrap_or(0);
            order.push(waiting.remove(at));
        }
        order.push(&mix.master);
        let mut late = [0usize; BUSES + 1];
        let mut channels: Vec<Channel> = Vec::new();
        for bus in order {
            let sources = channels.iter().filter(|c| c.sends & 1 << bus.id != 0).map(|c| Some(c.id));
            let sources: Vec<Option<usize>> = bus.song_in.then_some(None).into_iter().chain(sources).collect();
            let behind = |from: &Option<usize>| from.map_or(0, |id| late[id]);
            let most = sources.iter().map(behind).max().unwrap_or(0);
            let line = |delay: usize| if delay > 0 { Line::new(delay + 1) } else { Line::default() };
            let edges = sources.iter().map(|from| {
                let delay = most - behind(from);
                Edge { from: *from, delay, level: if from.is_none() { 1.0 } else { 0.0 }, lines: [line(delay), line(delay)] }
            });
            let edges = edges.collect();
            let nodes: Vec<Node> = bus
                .slots
                .iter()
                .filter_map(|slot| controls.iter().find(|c| c.uid == slot.uid))
                .map(|control| {
                    let plugin = control.kind.make(rate);
                    let latency = plugin.latency();
                    let values = control.kind.usual();
                    Node { control: control.clone(), plugin, seen: 0, wet: if slot_on(control) { 1.0 } else { 0.0 }, latency, held: [line(latency), line(latency)], values }
                })
                .collect();
            late[bus.id] = most + nodes.iter().map(|n| n.latency).sum::<usize>();
            let sends = bus.sends.iter().fold(0, |bits, s| bits | 1 << s.0);
            channels.push(Channel { id: bus.id, focus: bus.focus, sends, nodes, edges, sound: [plane(), plane()], gain: 0.0, pan: bus.pan });
        }
        Self { rate, channels }
    }

    fn inherit(&mut self, old: &mut Self) {
        if self.rate != old.rate {
            return;
        }
        for channel in &mut self.channels {
            if let Some(was) = old.channels.iter_mut().find(|c| c.id == channel.id) {
                (channel.gain, channel.pan) = (was.gain, was.pan);
                for edge in &mut channel.edges {
                    match was.edges.iter_mut().find(|e| e.from == edge.from) {
                        Some(kept) => {
                            edge.level = kept.level;
                            if edge.delay == kept.delay {
                                std::mem::swap(&mut edge.lines, &mut kept.lines);
                            }
                        }
                        None => edge.level = 0.0,
                    }
                }
            }
        }
        for node in self.channels.iter_mut().flat_map(|c| &mut c.nodes) {
            let kept = old.channels.iter_mut().flat_map(|c| &mut c.nodes).find(|n| Arc::ptr_eq(&n.control, &node.control));
            match kept {
                Some(kept) => std::mem::swap(node, kept),
                None => node.wet = 0.0,
            }
        }
    }

    fn clear(&mut self) {
        for channel in &mut self.channels {
            channel.edges.iter_mut().flat_map(|e| &mut e.lines).chain(channel.nodes.iter_mut().flat_map(|n| &mut n.held)).for_each(Line::clear);
            channel.nodes.iter_mut().for_each(|n| n.plugin.clear());
        }
    }
}

fn slot_on(control: &SlotControl) -> bool {
    !control.bypass.load(Relaxed)
}

impl Node {
    fn run(&mut self, sound: &mut [Plane; 2], dry: &mut [Plane; 2], frames: usize, watched: bool) {
        let version = self.control.version.load(std::sync::atomic::Ordering::Acquire);
        if version != self.seen {
            self.values.iter_mut().zip(&self.control.values).for_each(|(v, kept)| *v = get(kept));
            self.plugin.update(&self.values);
            self.seen = version;
        }
        for side in 0..2 {
            dry[side][..frames].copy_from_slice(&sound[side][..frames]);
            if self.latency > 0 {
                for x in &mut dry[side][..frames] {
                    let late = self.held[side].read(self.latency);
                    self.held[side].write(*x);
                    *x = late;
                }
            }
        }
        let target = if slot_on(&self.control) { 1.0 } else { 0.0 };
        if self.wet == 0.0 && target == 0.0 {
            (0..2).for_each(|side| sound[side][..frames].copy_from_slice(&dry[side][..frames]));
            return;
        }
        let [l, r] = sound;
        if self.wet == 0.0 {
            self.plugin.clear();
            for x in [&mut *l, &mut *r] {
                x[..frames].iter_mut().enumerate().for_each(|(i, x)| *x *= i as f32 / frames as f32);
            }
        }
        self.plugin.run(&mut l[..frames], &mut r[..frames]);
        if !(l[frames - 1].is_finite() && r[frames - 1].is_finite()) {
            self.plugin.clear();
            l[..frames].fill(0.0);
            r[..frames].fill(0.0);
        }
        if self.wet != 1.0 || target != 1.0 {
            let step = (target - self.wet) / frames as f32;
            for (x, dry) in [(l, &dry[0]), (r, &dry[1])] {
                let mut wet = self.wet;
                for (x, dry) in x[..frames].iter_mut().zip(&dry[..frames]) {
                    wet += step;
                    *x = dry + (*x - dry) * wet;
                }
            }
            self.wet = target;
        }
        if watched {
            put(&self.control.reading, self.plugin.reading());
        }
    }
}

impl Channel {
    fn gather(&mut self, song: &[Plane; 2], before: &[Self], control: &MixerControl, frames: usize) {
        self.sound.iter_mut().for_each(|p| p[..frames].fill(0.0));
        for edge in &mut self.edges {
            let (source, target) = match edge.from {
                None => (song, 1.0),
                Some(id) => match before.iter().find(|c| c.id == id) {
                    Some(c) => (&c.sound, get(&control.sends[id][self.id])),
                    None => continue,
                },
            };
            let step = (target - edge.level) / frames as f32;
            for side in 0..2 {
                let mut level = edge.level;
                for (out, x) in self.sound[side][..frames].iter_mut().zip(&source[side][..frames]) {
                    level += step;
                    let mut x = *x;
                    if edge.delay > 0 {
                        let late = edge.lines[side].read(edge.delay);
                        edge.lines[side].write(x);
                        x = late;
                    }
                    *out += x * level;
                }
            }
            edge.level = target;
        }
    }

    fn run(&mut self, dry: &mut [Plane; 2], control: &MixerControl, audible: bool, frames: usize, watched: bool) {
        let [l, r] = &mut self.sound;
        if self.focus != Focus::All {
            for (l, r) in l[..frames].iter_mut().zip(&mut r[..frames]) {
                let x = match self.focus {
                    Focus::Mid => (*l + *r) * 0.5,
                    Focus::Side => (*l - *r) * 0.5,
                    Focus::Left => *l,
                    _ => *r,
                };
                (*l, *r) = (x, x);
            }
        }
        self.nodes.iter_mut().for_each(|node| node.run(&mut self.sound, dry, frames, watched));
        let [l, r] = &mut self.sound;
        if self.focus != Focus::All {
            for (l, r) in l[..frames].iter_mut().zip(&mut r[..frames]) {
                let y = (*l + *r) * 0.5;
                (*l, *r) = match self.focus {
                    Focus::Side => (y, -y),
                    Focus::Left => (y, 0.0),
                    Focus::Right => (0.0, y),
                    _ => (y, y),
                };
            }
        }
        let strip = &control.strips[self.id];
        let (goal, lean) = (if audible { gain(get(&strip.gain)) } else { 0.0 }, get(&strip.pan));
        let goal = if get(&strip.gain) <= super::GAIN.0 { 0.0 } else { goal };
        let (up, turn) = ((goal - self.gain) / frames as f32, (lean - self.pan) / frames as f32);
        let mut peaks = [0.0f32; 2];
        for (l, r) in l[..frames].iter_mut().zip(&mut r[..frames]) {
            self.gain += up;
            self.pan += turn;
            *l *= self.gain * (1.0 - self.pan.max(0.0));
            *r *= self.gain * (1.0 + self.pan.min(0.0));
            peaks = [peaks[0].max(l.abs()), peaks[1].max(r.abs())];
        }
        (self.gain, self.pan) = (goal, lean);
        if watched {
            (0..2).for_each(|side| raise(&strip.peaks[side], peaks[side]));
        }
    }
}

pub struct Mixer {
    graph: Option<Box<Graph>>,
    song: [Plane; 2],
    dry: [Plane; 2],
    meter: LoudnessMeter,
    pub amount: f32,
    step: f32,
}

impl Mixer {
    pub fn new(rate: u32) -> Self {
        let rate = rate as f32;
        Self { graph: None, song: [plane(), plane()], dry: [plane(), plane()], meter: LoudnessMeter::new(rate), amount: 0.0, step: 1.0 / (SWITCH_SECS * rate) }
    }

    pub fn clear(&mut self) {
        if let Some(graph) = &mut self.graph {
            graph.clear();
        }
    }

    fn receive(&mut self, control: &MixerControl) {
        let Some(mut fresh) = control.fresh.try_lock().ok().and_then(|mut f| f.take()) else { return };
        if let Some(mut old) = self.graph.take() {
            fresh.inherit(&mut old);
            match control.spent.try_lock() {
                Ok(mut spent) => spent.push(old),
                Err(_) => std::mem::forget(old),
            }
        }
        self.graph = Some(fresh);
    }

    pub fn run(&mut self, control: &MixerControl, sound: &mut [f32], channels: usize) {
        self.receive(control);
        let on = control.on.load(Relaxed) && self.graph.is_some();
        if (!on && self.amount <= 0.0) || channels == 0 {
            return;
        }
        if on && self.amount <= 0.0 {
            self.clear();
        }
        let watching = control.watched.load(Relaxed);
        if watching > 0 {
            control.watched.store(watching - 1, Relaxed);
        }
        if control.restart.swap(false, Relaxed) {
            self.meter.clear();
        }
        let right = 1.min(channels - 1);
        for block in sound.chunks_mut(CHUNK * channels) {
            let frames = block.len() / channels;
            if frames == 0 {
                break;
            }
            for (i, frame) in block.chunks_exact(channels).enumerate() {
                (self.song[0][i], self.song[1][i]) = (frame[0], frame[right]);
            }
            self.mix(control, frames, watching > 0);
            let Some(master) = self.graph.as_ref().and_then(|g| g.channels.last()) else { return };
            if watching > 0 {
                self.meter.hear(&master.sound[0][..frames], &master.sound[1][..frames]);
                control.loudness.iter().zip(self.meter.reading).for_each(|(to, v)| put(to, v));
            }
            for (i, frame) in block.chunks_exact_mut(channels).enumerate() {
                self.amount = super::super::fx::toward(self.amount, if on { 1.0 } else { 0.0 }, self.step);
                let (l, r) = (master.sound[0][i], master.sound[1][i]);
                if channels == 1 {
                    frame[0] += ((l + r) * 0.5 - frame[0]) * self.amount;
                } else {
                    frame[0] += (l - frame[0]) * self.amount;
                    frame[1] += (r - frame[1]) * self.amount;
                }
            }
        }
    }

    fn mix(&mut self, control: &MixerControl, frames: usize, watched: bool) {
        let Some(graph) = &mut self.graph else { return };
        let solo = |id: usize| control.strips[id].solo.load(Relaxed);
        let any = graph.channels.iter().any(|c| c.id != MASTER && solo(c.id));
        let mut feeds = [false; BUSES + 1];
        if any {
            for c in graph.channels.iter().rev() {
                feeds[c.id] = (0..BUSES).any(|to| c.sends & 1 << to != 0 && (solo(to) || feeds[to]));
            }
        }
        for i in 0..graph.channels.len() {
            let (before, rest) = graph.channels.split_at_mut(i);
            let channel = &mut rest[0];
            let id = channel.id;
            let audible = !control.strips[id].mute.load(Relaxed) && (id == MASTER || !any || solo(id) || feeds[id]);
            channel.gather(&self.song, before, control, frames);
            channel.run(&mut self.dry, control, audible, frames, watched);
        }
    }
}
