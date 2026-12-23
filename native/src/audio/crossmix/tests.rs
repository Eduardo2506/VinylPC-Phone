use super::mix::Mix;
use super::plan::{plan, Plan, Song};
use super::rhythm::{key_distance, Listener, Rhythm, RATE};
use super::stretch::Stretch;
use super::style::{Style, STYLES};
use super::Taste;
use std::f32::consts::TAU;

pub fn drums(rate: u32, bpm: f64, seconds: f64, offset: f64, root: f32) -> Vec<f32> {
    let beat = 60.0 / bpm;
    let mut seed = 7u32;
    let mut out = Vec::new();
    for i in 0..(seconds * f64::from(rate)) as usize {
        let t = i as f64 / f64::from(rate) - offset;
        let mut x = 0.0f32;
        if t >= 0.0 {
            let n = (t / beat) as usize;
            let into = (t - n as f64 * beat) as f32;
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let hiss = (seed >> 16) as f32 / 32768.0 - 1.0;
            if n.is_multiple_of(2) {
                x += (TAU * 60.0 * into).sin() * (-into * 18.0).exp() * if n.is_multiple_of(4) { 0.7 } else { 0.5 };
            } else {
                x += hiss * (-into * 30.0).exp() * 0.35;
            }
            let chord = [1.0, 0.75, 0.89, 0.67][n / 4 % 4];
            let loud = if n / 32 % 2 == 0 { 0.06 } else { 0.12 };
            for k in [1.0, 1.26, 1.5] {
                x += (TAU * ((t * f64::from(root * chord * k)).fract() as f32)).sin() * loud;
            }
        }
        out.extend([x, x]);
    }
    out
}

fn hear(bpm: f64, seconds: f64, offset: f64) -> Rhythm {
    let mut listener = Listener::default();
    drums(RATE, bpm, seconds, offset, 220.0).chunks(2000).for_each(|c| listener.feed(c));
    listener.finish().unwrap()
}

#[test]
fn hears_the_tempo_and_where_beats_and_bars_fall() {
    for bpm in [92.0, 120.0, 127.5] {
        let r = hear(bpm, 90.0, 0.4);
        assert!((r.bpm.unwrap() - bpm as f32).abs() < 0.6, "{bpm} heard as {:?}", r.bpm);
        assert!(r.steady());
        let beat = 60_000.0 / bpm;
        let inside: Vec<f64> = r.beats.iter().copied().filter(|b| *b > 5_000.0 && *b < 85_000.0).collect();
        let off = |ms: f64, every: f64| { let x = (ms - 400.0).rem_euclid(every); x.min(every - x) };
        let worst = inside.iter().map(|b| off(*b, beat)).fold(0.0, f64::max);
        assert!(worst < 25.0, "{bpm}: a beat was {worst} ms off");
        let bars: Vec<f64> = r.bar_starts().into_iter().filter(|b| *b > 5_000.0 && *b < 85_000.0).collect();
        let right = bars.iter().filter(|b| off(**b, beat * 4.0) < 40.0).count();
        assert!(right * 10 >= bars.len() * 9, "{bpm}: {right} of {} bars", bars.len());
    }
    assert_eq!(key_distance(Some((0, false)), Some((9, true))), Some(1));
    assert_eq!(key_distance(Some((0, false)), Some((7, false))), Some(1));
    assert_eq!(key_distance(Some((0, false)), Some((6, false))), Some(6));
}

#[test]
fn one_loud_hit_or_a_quiet_ending_does_not_hide_the_beat() {
    let mut song = drums(RATE, 96.0, 90.0, 0.4, 220.0);
    song.iter_mut().for_each(|x| *x *= 0.02);
    let hit = RATE as usize * 2 * 40 + 3000;
    song[hit..hit + 400].iter_mut().enumerate().for_each(|(i, x)| *x = if i / 6 % 2 == 0 { 1.0 } else { -1.0 });
    song.extend(vec![0.0; RATE as usize * 2 * 6]);
    let mut listener = Listener::default();
    listener.feed(&song);
    let r = listener.finish().unwrap();
    assert!(r.beats.len() > 130 && (r.bpm.unwrap() - 96.0).abs() < 0.6, "{:?} {}", r.bpm, r.beats.len());
}

#[test]
fn silence_or_a_short_clip_has_no_rhythm() {
    let mut listener = Listener::default();
    listener.feed(&vec![0.0; RATE as usize * 2 * 3]);
    assert!(listener.finish().is_none());
    let mut listener = Listener::default();
    listener.feed(&vec![0.0; RATE as usize * 2 * 20]);
    assert!(!listener.finish().unwrap().steady());
}

fn check(p: &Plan, out: Song, inc: Song, earliest: f64) {
    assert!(p.out_start >= earliest.max(out.ms - super::plan::LEAD) - 1.0, "{p:?}");
    assert!(p.out_at(f64::from(p.length)) <= out.ms + 1.0, "{p:?}");
    assert!(p.in_at(f64::from(p.heard_from())) >= -1.5, "{p:?}");
    assert!(p.in_cue < inc.ms / 2.0, "{p:?}");
}

#[test]
fn plans_stay_inside_both_songs_and_lock_their_beats() {
    let (a, b, slow) = (hear(120.0, 120.0, 0.4), hear(123.0, 120.0, 0.2), hear(92.0, 120.0, 0.2));
    let song = |r| Song { ms: 120_000.0, rhythm: Some(r) };
    let started = std::time::Instant::now();
    let p = plan(song(&a), song(&b), &Taste::default(), 0.0).unwrap();
    println!("{p:?} in {:?}", started.elapsed());
    check(&p, song(&a), song(&b), 0.0);
    assert!(p.matched && p.style.blends());
    assert!((p.in_beat - 60_000.0 / 123.0).abs() < 2.0 && (p.out_speed - 1.025).abs() < 0.006, "{p:?}");
    let back = plan(song(&b), song(&a), &Taste::default(), 0.0).unwrap();
    assert!((back.in_speed() - 1.025).abs() < 0.006 && back.out_speed == 1.0, "{back:?}");
    let far = plan(song(&a), song(&slow), &Taste::default(), 95_000.0).unwrap();
    check(&far, song(&a), song(&slow), 95_000.0);
    assert!(!far.matched && far.in_speed() == 1.0);
    let blind = Song { ms: 120_000.0, rhythm: None };
    check(&plan(blind, blind, &Taste::default(), 0.0).unwrap(), blind, blind, 0.0);
    assert!(plan(blind, blind, &Taste::default(), 119_000.0).is_none());
    for (style, ..) in STYLES {
        for scale in [0.6, 1.0, 1.5] {
            let taste = Taste { style: Some(style), scale, ..Taste::default() };
            let p = plan(song(&a), song(&b), &taste, 0.0).unwrap();
            check(&p, song(&a), song(&b), 0.0);
        }
    }
}

#[test]
fn stretching_keeps_the_pitch_and_untouched_speed_is_exact() {
    let rate = 48_000;
    let tone = |i: usize| (TAU * 440.0 * i as f32 / rate as f32).sin() * 0.5;
    for speed in [1.0, 1.04] {
        let mut made = 0;
        let mut pull = || {
            let s: Vec<f32> = (made..made + 1000).flat_map(|i| [tone(i), tone(i)]).collect();
            made += 1000;
            Some(s)
        };
        let mut stretch = Stretch::new(rate);
        let mut out = Vec::new();
        while out.len() < rate as usize * 2 * 4 {
            stretch.next(speed, &mut pull, &mut out);
        }
        let left: Vec<f32> = out.chunks(2).map(|f| f[0]).collect();
        if speed == 1.0 {
            assert!(left.iter().enumerate().all(|(i, x)| *x == tone(i)));
        }
        let crossings = left.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count() as f64;
        assert!((crossings * f64::from(rate) / left.len() as f64 - 440.0).abs() < 3.0);
        assert!((stretch.taken() as f64 / left.len() as f64 - speed).abs() < 0.004);
        let jump = left.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
        assert!(jump < 0.04, "a click of {jump}");
    }
}

#[test]
fn every_style_hands_over_without_clicks_or_clipping() {
    let rate = 48_000u32;
    for (style, ..) in STYLES {
        for (out_speed, in_beat) in [(1.0f32, 500.0f64), (1.0, 515.0), (1.03, 485.0)] {
            let length = style.lengths()[0];
            let swap = style.swap_at(length) as f32;
            let p = Plan { style, quick: true, length: length as f32, swap, out_start: 10_000.0, out_beat: 500.0, in_cue: 20_000.0, in_beat, out_speed, matched: true, yields: 0.5 };
            let mut mix = Mix::new(p, rate, 9_900.0);
            let source = |hz: f32| {
                let mut at = 0usize;
                move || {
                    let s: Vec<f32> = (at..at + 1024).flat_map(|i| { let x = (TAU * hz * i as f32 / rate as f32).sin() * 0.8; [x, x] }).collect();
                    at += 1024;
                    Some(s)
                }
            };
            let (mut a, mut b) = (source(200.0), source(300.0));
            let mut out = Vec::new();
            let mut swapped = None;
            while !mix.over() {
                let before = out.len() / 2;
                if let Some(at) = mix.render(&mut a, &mut b, &mut out) {
                    swapped = Some(before + at);
                }
                assert!(out.len() < rate as usize * 2 * 90, "{style:?} never ends");
            }
            let speed = f64::from(out_speed);
            let expected = (10_000.0 + f64::from(swap) * 500.0 - 9_900.0) / 1000.0 * f64::from(rate);
            let swapped = swapped.unwrap() as f64;
            assert!(swapped <= expected + 2.0 && swapped >= expected / speed - 2.0, "{style:?} {swapped} {expected}");
            assert!(out.iter().all(|x| x.is_finite() && x.abs() <= 1.0), "{style:?} clips");
            let jump = out.chunks(2).collect::<Vec<_>>().windows(2).map(|w| (w[1][0] - w[0][0]).abs()).fold(0.0, f32::max);
            if !matches!(style, Style::Riser | Style::Downlifter) {
                assert!(jump < 0.14, "{style:?} clicks {jump}");
            }
            let rest = mix.into_next();
            let end = [out[out.len() - 2], rest[0]];
            assert!((end[0] - end[1]).abs() < 0.08, "{style:?} jumps at the end {end:?}");
        }
    }
}

#[test]
fn beats_of_both_songs_land_together() {
    let rate = 48_000u32;
    let click = |every: f64| {
        let mut at = 0usize;
        move || {
            let s: Vec<f32> = (at..at + 1024)
                .flat_map(|i| {
                    let into = (i as f64 / f64::from(rate)).rem_euclid(every) as f32;
                    let x = (TAU * 700.0 * into).sin() * (-into * 90.0).exp() * 0.8;
                    [x, x]
                })
                .collect();
            at += 1024;
            Some(s)
        }
    };
    let p = Plan { style: Style::Silk, quick: false, length: 16.0, swap: 8.0, out_start: 0.0, out_beat: 500.0, in_cue: 8.0 * 515.0, in_beat: 515.0, out_speed: 1.0, matched: true, yields: 0.0 };
    let mut mix = Mix::new(p, rate, 0.0);
    let (mut a, mut b) = (|| Some(vec![0.0; 2048]), click(0.515));
    let mut out = Vec::new();
    while out.len() < rate as usize * 2 * 8 {
        mix.render(&mut a, &mut b, &mut out);
    }
    for beat in 8..15 {
        let center = beat * rate as usize / 2;
        let from = center - 4000;
        let peak = (from..center + 4000).max_by(|x, y| out[*x * 2].abs().total_cmp(&out[*y * 2].abs())).unwrap();
        let off = (peak as f64 - center as f64) / 48.0;
        assert!(off.abs() < 12.0, "beat {beat} landed {off} ms away");
    }
}
