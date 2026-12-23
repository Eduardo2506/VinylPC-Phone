use super::dsp::{Biquad, Shape};
use super::kinds::Kind;
use std::f32::consts::FRAC_1_SQRT_2;

pub const POINTS: usize = 120;
const RATE: f32 = 24_000.0;

#[derive(Clone, Debug)]
pub struct Tail {
    pub seconds: f32,
    pub levels: Vec<[f32; 3]>,
    pub decays: [Option<f32>; 3],
}

fn decay(sound: &[f32]) -> Option<f32> {
    let total: f64 = sound.iter().map(|x| f64::from(x * x)).sum();
    if total <= 1e-20 {
        return None;
    }
    let mut left = total;
    let mut at = [None; 3];
    for (i, x) in sound.iter().enumerate() {
        let db = 10.0 * (left / total + 1e-30).log10();
        for (spot, wanted) in at.iter_mut().zip([-5.0, -15.0, -25.0]) {
            if spot.is_none() && db <= wanted {
                *spot = Some(i as f32 / RATE);
            }
        }
        if at[2].is_some() {
            break;
        }
        left -= f64::from(x * x);
    }
    match at {
        [Some(a), _, Some(c)] if c > a => Some((c - a) * 3.0),
        [Some(a), Some(b), _] if b > a => Some((b - a) * 6.0),
        _ => None,
    }
}

pub fn span(kind: &Kind, values: &[f32]) -> f32 {
    let seconds = |name: &str, scale: f32| kind.knob(name).map(|i| values[i] * scale);
    (seconds("Delay time", 0.008).or(seconds("Decay", 1.4)).unwrap_or(2.1) + 0.4).clamp(0.6, 24.0)
}

pub fn render(kind: &Kind, values: &[f32], seconds: f32) -> Tail {
    let mut values = values.to_vec();
    for (name, to_max) in [("Mix", true), ("Dry", false)] {
        if let Some(i) = kind.knob(name) {
            values[i] = if to_max { kind.knobs[i].max } else { kind.knobs[i].min };
        }
    }
    let total = (seconds * RATE) as usize;
    let mut plugin = kind.make(RATE);
    plugin.update(&values);
    plugin.clear();
    let (mut l, mut r) = (vec![0.0f32; 512], vec![0.0f32; 512]);
    plugin.run(&mut l, &mut r);
    plugin.clear();
    let mut whole = Vec::with_capacity(total + 512);
    while whole.len() < total {
        l.fill(0.0);
        r.fill(0.0);
        if whole.is_empty() {
            (l[0], r[0]) = (1.0, 1.0);
        }
        plugin.run(&mut l, &mut r);
        whole.extend(l.iter().zip(&r).map(|(l, r)| (l + r) * 0.5).map(|x| if x.is_finite() { x } else { 0.0 }));
    }
    whole.truncate(total);
    let filtered = |shape, hz| {
        let mut filter = Biquad::default();
        filter.tune(shape, RATE, hz, FRAC_1_SQRT_2, 0.0);
        whole.iter().map(|x| filter.run(0, *x)).collect::<Vec<f32>>()
    };
    let bands = [whole.clone(), filtered(Shape::Low, 250.0), filtered(Shape::High, 4000.0)];
    let window = (total / POINTS).max(1);
    let energy = |band: &[f32], p: usize| {
        let part = &band[(p * window).min(total)..((p + 1) * window).min(total)];
        part.iter().map(|x| x * x).sum::<f32>() / part.len().max(1) as f32
    };
    let loudest = (0..POINTS).map(|p| energy(&bands[0], p)).fold(1e-30, f32::max);
    let levels = (0..POINTS).map(|p| std::array::from_fn(|b| (10.0 * (energy(&bands[b], p) / loudest + 1e-30).log10()).max(-120.0))).collect();
    Tail { seconds, levels, decays: std::array::from_fn(|b| decay(&bands[b])) }
}
