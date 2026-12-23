use super::stage::dsp::Fft;
use base64::Engine;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

pub const RATE: u32 = 16_000;
const LONGEST: f32 = 16.0;
const SIZE: usize = 2048;
const BINS: usize = SIZE / 2 + 1;
const HOP: usize = 128;
const FAINT: f64 = 1.0 / 64.0;
const NEAR: [isize; 8] = [-10, -7, -4, -3, 1, 2, 5, 8];
const AROUND: [isize; 14] = [-53, -45, -91, -84, -77, -70, -63, -56, -42, -35, -28, -21, -14, -7];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Source {
    #[default]
    Computer,
    Microphone,
}

#[derive(Default)]
pub struct Ear {
    run: AtomicU64,
    done: AtomicU64,
    level: AtomicU32,
    rate: AtomicU32,
    sound: Mutex<Vec<f32>>,
}

impl Ear {
    pub fn next(&self) -> u64 {
        self.level.store(0, Ordering::Relaxed);
        self.run.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub fn current(&self, run: u64) -> bool {
        self.run.load(Ordering::SeqCst) == run
    }

    pub fn finish(&self, run: u64) {
        self.done.fetch_max(run, Ordering::SeqCst);
        self.level.store(0, Ordering::Relaxed);
    }

    pub fn level(&self) -> f32 {
        f32::from_bits(self.level.load(Ordering::Relaxed))
    }

    pub fn clip(&self) -> Option<Vec<f32>> {
        let rate = self.rate.load(Ordering::Relaxed);
        let sound = {
            let all = self.sound.lock().ok()?;
            all[all.len().saturating_sub(rate as usize * 12)..].to_vec()
        };
        let top = sound.iter().fold(0.0f32, |a, x| a.max(x.abs()));
        if rate == 0 || sound.len() < rate as usize * 2 || top < 0.0015 {
            return None;
        }
        let gain = 0.6 / top;
        let mut clip = resample(&sound, rate);
        clip.iter_mut().for_each(|x| *x *= gain);
        Some(clip)
    }

    fn hear(&self, frames: impl Iterator<Item = f32>) {
        let Ok(mut sound) = self.sound.lock() else { return };
        let most = (self.rate.load(Ordering::Relaxed) as f32 * LONGEST) as usize;
        let (mut sum, mut count) = (0.0f32, 0usize);
        for x in frames {
            (sum, count) = (sum + x * x, count + 1);
            if sound.len() < most {
                sound.push(x);
            }
        }
        if count > 0 {
            self.level.store((sum / count as f32).sqrt().to_bits(), Ordering::Relaxed);
        }
    }

    pub fn start(self: &Arc<Self>, source: Source, run: u64) -> Result<(), String> {
        let (tell, told) = mpsc::channel();
        let ear = self.clone();
        std::thread::Builder::new()
            .name("vinyl-ear".into())
            .spawn(move || {
                let stream = match open(&ear, source) {
                    Ok(stream) => stream,
                    Err(why) => {
                        let _ = tell.send(Err(why));
                        return;
                    }
                };
                let _ = tell.send(Ok(()));
                let begun = Instant::now();
                while ear.current(run) && ear.done.load(Ordering::SeqCst) < run && begun.elapsed().as_secs_f32() < LONGEST {
                    std::thread::sleep(Duration::from_millis(40));
                }
                drop(stream);
            })
            .map_err(|e| e.to_string())?;
        told.recv_timeout(Duration::from_secs(8)).unwrap_or_else(|e| Err(e.to_string()))
    }
}

fn open(ear: &Arc<Ear>, source: Source) -> Result<cpal::Stream, String> {
    let host = cpal::default_host();
    let (device, config) = match source {
        Source::Computer => {
            let device = host.default_output_device().ok_or("no output")?;
            let config = device.default_output_config().map_err(|e| e.to_string())?;
            (device, config)
        }
        Source::Microphone => {
            let device = host.default_input_device().ok_or("no microphone")?;
            let config = device.default_input_config().map_err(|e| e.to_string())?;
            (device, config)
        }
    };
    if let Ok(mut sound) = ear.sound.lock() {
        sound.clear();
    }
    ear.rate.store(config.sample_rate(), Ordering::Relaxed);
    let stream = match config.sample_format() {
        SampleFormat::F32 => tune::<f32>(ear, &device, config.config()),
        SampleFormat::I16 => tune::<i16>(ear, &device, config.config()),
        SampleFormat::I32 => tune::<i32>(ear, &device, config.config()),
        SampleFormat::I24 => tune::<cpal::I24>(ear, &device, config.config()),
        SampleFormat::U8 => tune::<u8>(ear, &device, config.config()),
        other => Err(format!("{other} sound")),
    }?;
    stream.play().map_err(|e| e.to_string())?;
    Ok(stream)
}

fn tune<T: SizedSample>(ear: &Arc<Ear>, device: &cpal::Device, config: cpal::StreamConfig) -> Result<cpal::Stream, String>
where
    f32: FromSample<T>,
{
    let channels = config.channels.max(1) as usize;
    let ear = ear.clone();
    let heard = move |data: &[T], _: &cpal::InputCallbackInfo| {
        ear.hear(data.chunks_exact(channels).map(|frame| frame.iter().map(|x| f32::from_sample_(*x)).sum::<f32>() / channels as f32));
    };
    let broken = |e: cpal::Error| crate::diag::log(&format!("listening: {e}"));
    device.build_input_stream(config, heard, broken, None).map_err(|e| e.to_string())
}

fn resample(sound: &[f32], rate: u32) -> Vec<f32> {
    if rate == RATE {
        return sound.to_vec();
    }
    let gcd = |mut a: u32, mut b: u32| {
        while b != 0 {
            (a, b) = (b, a % b);
        }
        a
    };
    let shared = gcd(rate, RATE);
    let (phases, stride) = ((RATE / shared) as usize, (rate / shared) as usize);
    let squeeze = (rate as f32 / RATE as f32).max(1.0);
    let half = (16.0 * squeeze).ceil() as isize;
    let cut = 0.94 / squeeze;
    let table: Vec<Vec<f32>> = (0..phases)
        .map(|phase| {
            let part = phase as f32 / phases as f32;
            let mut taps: Vec<f32> = (-half + 1..=half)
                .map(|k| {
                    let x = (k as f32 - part) * std::f32::consts::PI;
                    let sinc = if x.abs() < 1e-5 { 1.0 } else { (x * cut).sin() / (x * cut) };
                    let window = 0.5 + 0.5 * (x / half as f32).clamp(-std::f32::consts::PI, std::f32::consts::PI).cos();
                    sinc * window
                })
                .collect();
            let sum: f32 = taps.iter().sum();
            taps.iter_mut().for_each(|t| *t /= sum);
            taps
        })
        .collect();
    let count = sound.len() * phases / stride;
    (0..count)
        .map(|i| {
            let at = i * stride;
            let base = (at / phases) as isize - half + 1;
            let taps = &table[at % phases];
            taps.iter().enumerate().filter_map(|(k, t)| usize::try_from(base + k as isize).ok().and_then(|at| sound.get(at)).map(|x| x * t)).sum()
        })
        .collect()
}

struct Peak {
    pass: u32,
    size: u16,
    bin: u16,
}

fn peaks(sound: &[f32]) -> [Vec<Peak>; 4] {
    let fft = Fft::new(SIZE);
    let window: Vec<f32> = (0..SIZE).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * (i + 1) as f32 / (SIZE + 1) as f32).cos()).collect();
    let mut padded = vec![0.0f32; SIZE - HOP];
    padded.extend_from_slice(&sound[..sound.len() / HOP * HOP]);
    let (mut re, mut im) = (vec![0.0f32; SIZE], vec![0.0f32; SIZE]);
    let (mut passes, mut spread): (Vec<Vec<f64>>, Vec<Vec<f64>>) = (Vec::new(), Vec::new());
    let mut bands: [Vec<Peak>; 4] = Default::default();
    for at in (0..=padded.len() - SIZE).step_by(HOP) {
        for (i, x) in re.iter_mut().enumerate() {
            *x = (padded[at + i] * 32768.0).round() * window[i];
        }
        im.fill(0.0);
        fft.run(&mut re, &mut im, false);
        let power = |i: usize| ((re[i] as f64).powi(2) + (im[i] as f64).powi(2)) / (1 << 17) as f64;
        let now: Vec<f64> = (0..BINS).map(|i| power(i).max(1e-10)).collect();
        let mut wide = now.clone();
        for i in 0..BINS - 2 {
            wide[i] = wide[i].max(wide[i + 1]).max(wide[i + 2]);
        }
        for i in 0..BINS {
            let mut top = wide[i];
            for back in [1, 3, 6] {
                if let Some(old) = spread.len().checked_sub(back).map(|k| &mut spread[k]) {
                    top = top.max(old[i]);
                    old[i] = top;
                }
            }
        }
        passes.push(now);
        spread.push(wide);
        if spread.len() >= 47 {
            pick(&passes, &spread, &mut bands);
        }
    }
    bands
}

fn pick(passes: &[Vec<f64>], spread: &[Vec<f64>], bands: &mut [Vec<Peak>; 4]) {
    let count = passes.len() as isize;
    let old = |back: isize| usize::try_from(count + back).ok().and_then(|k| spread.get(k));
    let now = &passes[passes.len() - 46];
    let behind = |bin: usize| old(-49).map_or(0.0, |s| s[bin]);
    let loud = |x: f64| x.max(FAINT).ln() * 1477.3 + 6144.0;
    for bin in 10..BINS - 8 {
        let here = now[bin];
        if here < FAINT || here < behind(bin) {
            continue;
        }
        let beside = NEAR.iter().map(|k| behind((bin as isize + k) as usize)).fold(0.0, f64::max);
        if here <= beside || AROUND.iter().filter_map(|k| old(*k)).any(|s| here <= s[bin - 1]) {
            continue;
        }
        let (size, before, after) = (loud(here), loud(now[bin - 1]), loud(now[bin + 1]));
        let fixed = bin as f64 * 64.0 + (after - before) * 32.0 / (size * 2.0 - before - after);
        let hz = fixed * (RATE as f64 / 2.0 / 1024.0 / 64.0);
        let band = match hz {
            h if h < 250.0 => continue,
            h if h < 520.0 => 0,
            h if h < 1450.0 => 1,
            h if h < 3500.0 => 2,
            h if h <= 5500.0 => 3,
            _ => continue,
        };
        bands[band].push(Peak { pass: (passes.len() - 46) as u32, size: size as i64 as u16, bin: fixed as i64 as u16 });
    }
}

fn crc(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0u32, |crc, byte| (0..8).fold(crc ^ *byte as u32, |c, _| if c & 1 == 1 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 }))
}

pub fn print(sound: &[f32]) -> Option<String> {
    let bands = peaks(sound);
    if sound.len() < SIZE || bands.iter().map(Vec::len).sum::<usize>() < 8 {
        return None;
    }
    let mut body = Vec::new();
    for (band, peaks) in bands.iter().enumerate().filter(|(_, p)| !p.is_empty()) {
        let mut line = Vec::new();
        let mut last = 0u32;
        for peak in peaks {
            if peak.pass - last >= 255 {
                line.push(0xFF);
                line.extend(peak.pass.to_le_bytes());
                last = peak.pass;
            }
            line.push((peak.pass - last) as u8);
            line.extend(peak.size.to_le_bytes());
            line.extend(peak.bin.to_le_bytes());
            last = peak.pass;
        }
        body.extend((0x6003_0040u32 + band as u32).to_le_bytes());
        body.extend((line.len() as u32).to_le_bytes());
        line.resize(line.len().div_ceil(4) * 4, 0);
        body.extend(line);
    }
    let samples = (sound.len() / HOP * HOP) as u32 + (RATE as f32 * 0.24) as u32;
    let size = body.len() as u32 + 8;
    let head = [0xcafe_2580u32, 0, size, 0x9411_9c00, 0, 0, 0, 3 << 27, 0, 0, samples, (15 << 19) + 0x40000, 0x4000_0000, size];
    let mut whole: Vec<u8> = head.iter().flat_map(|w| w.to_le_bytes()).collect();
    whole.extend(body);
    let sum = crc(&whole[8..]);
    whole[4..8].copy_from_slice(&sum.to_le_bytes());
    Some(format!("data:audio/vnd.shazam.sig;base64,{}", base64::engine::general_purpose::STANDARD.encode(whole)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: u32, hz: f32, seconds: f32) -> Vec<f32> {
        (0..(rate as f32 * seconds) as usize).map(|i| (std::f32::consts::TAU * hz * i as f32 / rate as f32).sin() * 0.5).collect()
    }

    #[test]
    fn resampling_keeps_low_notes_and_drops_what_cannot_fit() {
        for rate in [44_100, 48_000, 96_000] {
            let kept = resample(&tone(rate, 1000.0, 1.0), rate);
            let lost = resample(&tone(rate, 12_000.0, 1.0), rate);
            assert!((kept.len() as i64 - 16_000).abs() < 3, "{}", kept.len());
            let want = tone(RATE, 1000.0, 1.0);
            let off = (200..15_800).map(|i| (kept[i] - want[i]).abs()).fold(0.0, f32::max);
            let left = lost[200..15_800].iter().fold(0.0f32, |a, x| a.max(x.abs()));
            assert!(off < 0.01 && left < 0.01, "{rate} {off} {left}");
        }
    }

    #[test]
    fn the_checksum_matches_the_known_one() {
        assert_eq!(crc(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn a_burst_lands_in_its_band() {
        let mut sound = vec![0.0f32; RATE as usize * 3];
        for (i, x) in tone(RATE, 2000.0, 0.2).into_iter().enumerate() {
            sound[RATE as usize + i] = x;
        }
        let bands = peaks(&sound);
        let top = bands[2].iter().max_by_key(|p| p.size).unwrap();
        assert!((top.bin as f32 * RATE as f32 / 2.0 / 65536.0 - 2000.0).abs() < 12.0, "{}", top.bin);
    }

    #[test]
    fn silence_has_no_print() {
        assert!(print(&vec![0.0; RATE as usize * 4]).is_none());
    }

    #[test]
    #[ignore]
    fn a_real_song_is_named() {
        let raw = std::fs::read(std::env::var("VINYL_CLIP").unwrap()).unwrap();
        let sound = resample(&super::super::decode::mono(&raw), 48_000);
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let http = reqwest::Client::new();
        for (from, seconds) in [(0, 4), (3, 4), (3, 6), (8, 4), (8, 6), (13, 4), (13, 6), (18, 4), (18, 6)] {
            let clip = &sound[RATE as usize * from..(RATE as usize * (from + seconds)).min(sound.len())];
            let found = runtime.block_on(vinyl_core::recognize::name(&http, &print(clip).unwrap(), seconds as u64 * 1000));
            println!("{from}+{seconds}s {:?}", found.map(|f| f.map(|f| (f.title, f.album))));
        }
    }
}
