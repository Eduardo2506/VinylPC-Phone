mod colour;
mod dsp;
mod dynamics;
mod engine;
pub mod kinds;
pub mod meter;
mod progenitor;
mod space;
pub mod tail;
#[cfg(test)]
mod tests;
mod tone;

pub use engine::{Mixer, MixerControl};
use kinds::Kind;
use serde::{Deserialize, Serialize};

pub const BUSES: usize = 16;
pub const MASTER: usize = BUSES;
pub const SLOTS: usize = 16;
pub const COLORS: usize = 8;
pub const GAIN: (f32, f32) = (-60.0, 12.0);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Focus {
    #[default]
    All,
    Mid,
    Side,
    Left,
    Right,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Slot {
    pub uid: u64,
    pub kind: String,
    #[serde(default)]
    pub values: Vec<f32>,
    #[serde(default)]
    pub bypass: bool,
}

impl Slot {
    pub fn kind(&self) -> Option<&'static Kind> {
        Kind::find(&self.kind)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Bus {
    pub id: usize,
    pub name: String,
    pub color: usize,
    pub song_in: bool,
    pub focus: Focus,
    pub gain_db: f32,
    pub pan: f32,
    pub mute: bool,
    pub solo: bool,
    pub sends: Vec<(usize, f32)>,
    pub slots: Vec<Slot>,
}

impl Default for Bus {
    fn default() -> Self {
        Self::new(0)
    }
}

impl Bus {
    fn new(id: usize) -> Self {
        let sends = if id == MASTER { Vec::new() } else { vec![(MASTER, 1.0)] };
        Self { id, name: String::new(), color: id % COLORS, song_in: false, focus: Focus::All, gain_db: 0.0, pan: 0.0, mute: false, solo: false, sends, slots: Vec::new() }
    }

    pub fn is_master(&self) -> bool {
        self.id == MASTER
    }

    pub fn send(&self, to: usize) -> f32 {
        self.sends.iter().find(|s| s.0 == to).map_or(0.0, |s| s.1)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Mix {
    pub on: bool,
    pub buses: Vec<Bus>,
    pub master: Bus,
    pub next_uid: u64,
}

impl Default for Mix {
    fn default() -> Self {
        Self { on: false, buses: vec![Bus { song_in: true, ..Bus::new(0) }], master: Bus::new(MASTER), next_uid: 1 }
    }
}

impl Mix {
    pub fn read(value: &serde_json::Value) -> Self {
        let mut mix: Self = Self::deserialize(value).unwrap_or_default();
        mix.tidy();
        mix
    }

    fn tidy(&mut self) {
        let mut seen = [false; BUSES];
        self.buses.retain(|b| b.id < BUSES && !std::mem::replace(&mut seen[b.id], true));
        if self.buses.is_empty() {
            self.buses = Self::default().buses;
            seen[0] = true;
        }
        self.master.id = MASTER;
        self.master.sends.clear();
        let mut uids = Vec::new();
        let wrong = |x: f32| !x.is_finite();
        for bus in self.buses.iter_mut().chain([&mut self.master]) {
            if wrong(bus.gain_db) || wrong(bus.pan) {
                (bus.gain_db, bus.pan) = (0.0, 0.0);
            }
            (bus.gain_db, bus.pan) = (bus.gain_db.clamp(GAIN.0, GAIN.1), bus.pan.clamp(-1.0, 1.0));
            bus.color %= COLORS;
            bus.sends.retain(|(to, level)| *to != bus.id && (*to == MASTER || (*to < BUSES && seen[*to])) && *level > 0.0);
            bus.sends.iter_mut().for_each(|s| s.1 = s.1.min(1.0));
            bus.slots.truncate(SLOTS);
            bus.slots.retain_mut(|slot| {
                let Some(kind) = slot.kind() else { return false };
                slot.values = kind.fit(&slot.values);
                let fresh = !uids.contains(&slot.uid);
                uids.push(slot.uid);
                fresh
            });
        }
        self.next_uid = self.next_uid.max(uids.iter().max().map_or(1, |u| u + 1));
        for from in 0..self.buses.len() {
            let id = self.buses[from].id;
            let sends = std::mem::take(&mut self.buses[from].sends);
            for (to, level) in sends {
                if self.can_send(id, to) && self.buses[from].send(to) == 0.0 {
                    self.buses[from].sends.push((to, level));
                }
            }
        }
    }

    pub fn bus(&self, id: usize) -> Option<&Bus> {
        if id == MASTER { Some(&self.master) } else { self.buses.iter().find(|b| b.id == id) }
    }

    pub fn bus_mut(&mut self, id: usize) -> Option<&mut Bus> {
        if id == MASTER { Some(&mut self.master) } else { self.buses.iter_mut().find(|b| b.id == id) }
    }

    pub fn all(&self) -> impl Iterator<Item = &Bus> {
        self.buses.iter().chain([&self.master])
    }

    pub fn effects(&self) -> usize {
        self.all().map(|b| b.slots.len()).sum()
    }

    pub fn can_send(&self, from: usize, to: usize) -> bool {
        if from == to {
            return false;
        }
        let mut waiting = vec![to];
        let mut seen = [false; BUSES + 1];
        while let Some(id) = waiting.pop() {
            if id == from {
                return false;
            }
            if id != MASTER && !std::mem::replace(&mut seen[id], true) {
                waiting.extend(self.bus(id).into_iter().flat_map(|b| b.sends.iter().map(|s| s.0)));
            }
        }
        true
    }

    pub fn set_send(&mut self, from: usize, to: usize, level: f32) {
        if level > 0.0 && !self.can_send(from, to) {
            return;
        }
        if let Some(bus) = self.bus_mut(from) {
            bus.sends.retain(|s| s.0 != to);
            if level > 0.0 {
                bus.sends.push((to, level.min(1.0)));
                bus.sends.sort_by_key(|s| s.0);
            }
        }
    }

    pub fn add_bus(&mut self) -> Option<usize> {
        let id = (0..BUSES).find(|id| self.buses.iter().all(|b| b.id != *id))?;
        self.buses.push(Bus::new(id));
        Some(id)
    }

    pub fn remove_bus(&mut self, id: usize) {
        if self.buses.len() > 1 {
            self.buses.retain(|b| b.id != id);
            self.buses.iter_mut().for_each(|b| b.sends.retain(|s| s.0 != id));
        }
    }

    pub fn add_slot(&mut self, bus: usize, kind: &Kind) {
        let uid = self.next_uid;
        if let Some(bus) = self.bus_mut(bus).filter(|b| b.slots.len() < SLOTS) {
            bus.slots.push(Slot { uid, kind: kind.key.into(), values: kind.usual(), bypass: false });
            self.next_uid += 1;
        }
    }
}
