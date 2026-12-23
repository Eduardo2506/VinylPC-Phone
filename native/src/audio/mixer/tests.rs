use super::engine::{Mixer, MixerControl};
use super::kinds::{Kind, Knob, Scale, KINDS};
use super::meter::LoudnessMeter;
use super::{tail, Bus, Focus, Mix, MASTER};
use serde_json::json;
use std::f32::consts::TAU;

const RATE: u32 = 48_000;

struct Desk {
    control: MixerControl,
    mixer: Mixer,
    at: usize,
}

impl Desk {
    fn new(mix: &Mix) -> Self {
        let control = MixerControl::default();
        control.opened(RATE);
        control.set(mix);
        Self { control, mixer: Mixer::new(RATE), at: 0 }
    }

    fn play(&mut self, seconds: f32, tone: impl Fn(usize) -> [f32; 2]) -> Vec<[f32; 2]> {
        let mut out = Vec::new();
        for _ in 0..(seconds * RATE as f32 / 480.0).ceil() as usize {
            let mut block: Vec<f32> = (self.at..self.at + 480).flat_map(&tone).collect();
            self.at += 480;
            self.mixer.run(&self.control, &mut block, 2);
            out.extend(block.chunks_exact(2).map(|f| [f[0], f[1]]));
        }
        out
    }
}

fn sine(hz: f32, size: f32) -> impl Fn(usize) -> [f32; 2] {
    move |i| [(TAU * (hz * i as f32 / RATE as f32).fract()).sin() * size; 2]
}

fn hiss(i: usize) -> [f32; 2] {
    let of = |n: u32| (n.wrapping_mul(2_654_435_761) ^ n.wrapping_mul(40_503) >> 7) as f32 / u32::MAX as f32 - 0.5;
    [of(i as u32 * 2 + 1), of(i as u32 * 2 + 2)]
}

fn size(sound: &[[f32; 2]], side: usize) -> f32 {
    (sound.iter().map(|f| f[side] * f[side]).sum::<f32>() / sound.len() as f32).sqrt()
}

fn on() -> Mix {
    Mix { on: true, ..Mix::default() }
}

fn with(kind: &str, values: &[(&str, f32)]) -> Mix {
    let mut mix = on();
    let kind = Kind::find(kind).unwrap();
    mix.add_slot(0, kind);
    for (name, v) in values {
        mix.buses[0].slots[0].values[kind.knob(name).unwrap()] = *v;
    }
    mix
}

#[test]
fn an_empty_mix_passes_the_song_through() {
    let mut desk = Desk::new(&on());
    let out = desk.play(0.3, hiss);
    assert!(out[RATE as usize / 5..].iter().enumerate().all(|(i, f)| (f[0] - hiss(i + RATE as usize / 5)[0]).abs() < 1e-5));
    let mut off = Desk::new(&Mix::default());
    assert!(off.play(0.1, hiss).iter().enumerate().all(|(i, f)| *f == hiss(i)));
}

#[test]
fn every_effect_stays_sane_at_any_setting() {
    for kind in KINDS {
        let ends = |f: fn(&Knob) -> f32| kind.knobs.iter().map(f).collect::<Vec<f32>>();
        let mut all = vec![kind.usual(), ends(|k| k.min), ends(|k| k.max)];
        all.extend(kind.presets.iter().map(|p| {
            assert_eq!(p.1.len(), kind.knobs.len(), "{} {}", kind.key, p.0);
            assert_eq!(kind.fit(p.1), p.1, "{} {}", kind.key, p.0);
            p.1.to_vec()
        }));
        for values in all {
            let mut plugin = kind.make(RATE as f32);
            plugin.update(&values);
            let (mut loudest, began) = (0.0f32, std::time::Instant::now());
            for block in 0..60 {
                let mut l: Vec<f32> = (0..512).map(|i| hiss(block * 512 + i)[0]).collect();
                let mut r: Vec<f32> = (0..512).map(|i| hiss(block * 512 + i)[1]).collect();
                plugin.run(&mut l, &mut r);
                loudest = l.iter().chain(&r).fold(loudest, |a, x| a.max(x.abs()));
                assert!(loudest.is_finite(), "{} {values:?}", kind.key);
            }
            println!("{} {:.2}% of a core", kind.key, began.elapsed().as_secs_f32() / 0.64 * 100.0);
            assert!(loudest < 60.0, "{} reached {loudest} with {values:?}", kind.key);
            plugin.clear();
            let (mut l, mut r) = ([0.0; 512], [0.0; 512]);
            plugin.run(&mut l, &mut r);
            assert!(l.iter().chain(&r).all(|x| x.abs() < 1e-3), "{} kept sound after clearing", kind.key);
        }
    }
}

#[test]
fn dynamics_hold_the_level_they_promise() {
    let mut limited = Desk::new(&with("limiter", &[("Input", 18.0), ("Ceiling", -6.0)]));
    let out = limited.play(0.5, hiss);
    let peak = out.iter().flatten().fold(0.0f32, |a, x| a.max(x.abs()));
    assert!((0.45..=0.5016).contains(&peak), "{peak}");
    let mut pressed = Desk::new(&with("compressor", &[("Threshold", -30.0), ("Ratio", 4.0), ("Knee", 0.0)]));
    let out = pressed.play(1.0, sine(200.0, 0.5));
    let db = 20.0 * (size(&out[24_000..], 0) / 0.353_55).log10();
    assert!((-15.5..-14.0).contains(&(db - 0.0)) || (-17.0..-14.0).contains(&db), "{db}");
    let mut gated = Desk::new(&with("gate", &[("Threshold", -30.0), ("Range", -60.0)]));
    assert!(size(&gated.play(2.5, sine(200.0, 0.005))[96_000..], 0) < 0.0002);
}

#[test]
fn paths_with_different_latency_stay_in_step() {
    let mut mix = on();
    let second = mix.add_bus().unwrap();
    mix.bus_mut(second).unwrap().song_in = true;
    mix.add_slot(second, Kind::find("limiter").unwrap());
    let mut desk = Desk::new(&mix);
    let out = desk.play(0.4, sine(3000.0, 0.2));
    assert!((size(&out[9_600..], 0) / (0.4 / 2.0f32.sqrt()) - 1.0).abs() < 0.01);
}

#[test]
fn strips_mute_solo_and_listen_to_one_part() {
    let mut mix = on();
    mix.buses[0].focus = Focus::Side;
    assert!(size(&Desk::new(&mix).play(0.4, sine(300.0, 0.4))[9_600..], 0) < 1e-5);
    let mut mix = on();
    let fx = mix.add_bus().unwrap();
    mix.set_send(0, fx, 1.0);
    mix.set_send(0, MASTER, 0.0);
    let level = |mix: &Mix| size(&Desk::new(mix).play(0.4, sine(300.0, 0.4))[9_600..], 0) / 0.2828;
    assert!((level(&mix) - 1.0).abs() < 0.02);
    mix.bus_mut(fx).unwrap().solo = true;
    assert!((level(&mix) - 1.0).abs() < 0.02);
    mix.bus_mut(fx).unwrap().gain_db = -6.0;
    assert!((level(&mix) - 0.501).abs() < 0.02);
    mix.bus_mut(fx).unwrap().mute = true;
    assert!(level(&mix) < 1e-4);
}

#[test]
fn changing_the_chain_while_it_plays_never_clicks() {
    let mut mix = with("saturation", &[]);
    let mut desk = Desk::new(&mix);
    let mut out = desk.play(0.3, sine(110.0, 0.3));
    mix.add_slot(0, Kind::find("chorus").unwrap());
    desk.control.set(&mix);
    out.extend(desk.play(0.3, sine(110.0, 0.3)));
    mix.buses[0].slots[0].bypass = true;
    mix.buses[0].gain_db = -12.0;
    desk.control.set(&mix);
    out.extend(desk.play(0.3, sine(110.0, 0.3)));
    mix.on = false;
    desk.control.set(&mix);
    out.extend(desk.play(0.3, sine(110.0, 0.3)));
    let jump = out.windows(2).map(|w| (w[1][0] - w[0][0]).abs()).fold(0.0, f32::max);
    assert!(jump < 0.03, "{jump}");
    assert!((size(&out[out.len() - 4800..], 0) - 0.2121).abs() < 0.002);
}

#[test]
fn routes_never_loop_and_broken_saves_are_repaired() {
    let mut mix = on();
    let (b, c) = (mix.add_bus().unwrap(), mix.add_bus().unwrap());
    mix.set_send(0, b, 1.0);
    mix.set_send(b, c, 0.5);
    mix.set_send(c, 0, 1.0);
    assert_eq!(mix.bus(c).unwrap().send(0), 0.0);
    assert!(!mix.can_send(c, 0) && mix.can_send(0, c) && !mix.can_send(b, b));
    assert_eq!(Mix::read(&serde_json::to_value(&mix).unwrap()), mix);
    mix.remove_bus(c);
    assert_eq!(mix.bus(b).unwrap().sends, vec![(MASTER, 1.0)]);
    let bad = json!({ "on": true, "buses": [
        { "id": 0, "gainDb": 90, "sends": [[1, 1.0], [40, 1.0], [0, 1.0]], "slots": [{ "uid": 5, "kind": "gone" }, { "uid": 7, "kind": "gate", "values": [900] }] },
        { "id": 1, "sends": [[0, 1.0]] }, { "id": 0 }, { "id": 99 }
    ]});
    let mix = Mix::read(&bad);
    assert_eq!((mix.buses.len(), mix.buses[0].gain_db, mix.buses[0].slots.len(), mix.next_uid), (2, 12.0, 1, 8));
    assert_eq!((mix.buses[0].slots[0].values.len(), mix.buses[0].slots[0].values[0]), (5, 0.0));
    assert!(mix.buses[0].send(1) == 0.0 || mix.buses[1].send(0) == 0.0);
    Desk::new(&mix).play(0.05, hiss);
    assert_eq!(Mix::read(&json!(null)), Mix::default());
    assert_eq!(Mix::default().master.id, Bus { ..Mix::default().master }.id);
}

#[test]
fn reverbs_fade_over_the_time_their_knob_says() {
    let space = Kind::find("space").unwrap();
    for seconds in [0.8, 2.2, 5.0] {
        let mut values = space.usual();
        values[space.knob("Decay").unwrap()] = seconds;
        let tail = tail::render(space, &values, tail::span(space, &values));
        let heard = tail.decays[0].unwrap();
        assert!((heard / seconds - 1.0).abs() < 0.25, "{seconds} s heard as {heard}");
        assert!(tail.decays[2].unwrap() < heard);
    }
    let hall = Kind::find("progenitor").unwrap();
    let decay = |seconds: f32| {
        let mut values = hall.usual();
        values[hall.knob("Decay").unwrap()] = seconds;
        tail::render(hall, &values, tail::span(hall, &values)).decays[0].unwrap()
    };
    let (short, long) = (decay(0.8), decay(4.0));
    println!("hall {short} {long}");
    assert!(short > 0.3 && short < 1.8 && long > 2.0 && long < 7.0, "{short} {long}");
}

#[test]
fn loudness_reads_what_the_standard_says() {
    let mut meter = LoudnessMeter::new(RATE as f32);
    let level = 10.0f32.powf(-23.0 / 20.0);
    let tone: Vec<f32> = (0..RATE as usize * 5).map(|i| sine(997.0, level)(i)[0]).collect();
    meter.hear(&tone, &tone);
    assert!(meter.reading[..3].iter().all(|v| (v + 23.0).abs() < 0.15), "{:?}", meter.reading);
    assert!(meter.reading[3].abs() < 0.2 && (meter.reading[4] + 23.0).abs() < 0.3, "{:?}", meter.reading);
}

#[test]
fn knobs_turn_and_read_well() {
    let hz = Knob { name: "", unit: "Hz", min: 20.0, max: 20_000.0, usual: 20.0, scale: Scale::Log };
    assert!((hz.at(0.5) - 632.4).abs() < 1.0 && (hz.share(632.4) - 0.5).abs() < 1e-3);
    assert_eq!((hz.words(12_000.0), hz.words(440.0)), ("12.0 kHz".to_string(), "440 Hz".to_string()));
    let db = Knob { name: "", unit: "dB", min: -18.0, max: 18.0, usual: 0.0, scale: Scale::Line };
    assert_eq!((db.words(-0.01), db.words(-3.0)), ("0.0 dB".to_string(), "-3.0 dB".to_string()));
}
