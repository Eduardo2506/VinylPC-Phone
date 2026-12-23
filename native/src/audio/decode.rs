// one long-lived thread that turns the current song into samples at the speaker's rate, fades into the next one, and keeps the ring topped up

use super::crossmix::mix::{Mix, RUN_UP};
use super::crossmix::plan::Plan;
use super::crossmix::{Desk, Taste};
use super::stream::{Reader, StreamBuffer};
use super::Shared;
use rtrb::Producer;
use rubato::audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Fft, FixedSync, Resampler};
use std::f32::consts::FRAC_PI_2;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::common::Tier;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::{MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::Time;

// the resampler takes the song this many frames at a time
const CHUNK: usize = 1024;

// the next song only opens once this much of it has arrived, so opening it never stalls the one still playing
const NEXT_READY_BYTES: usize = 192 * 1024;

pub(crate) enum Command {
    Load { buffer: Arc<StreamBuffer>, gain: f32, duration: f64, position: f64, generation: u64 },
    // the song to fade into (or follow with no gap) once this one nears its end
    Queue { buffer: Arc<StreamBuffer>, gain: f32, duration: f64 },
    Unqueue,
    Seek(f64, Option<Sender<bool>>),
    Stop,
}

// the song being decoded, its demuxer, its decoder and the resampler between its rate and the speaker's
struct Session {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track: u32,
    meta: super::DecodedMeta,
    resampler: Option<Fft<f32>>,
    // decoded stereo waiting to fill a resampler chunk
    pending: Vec<f32>,
    // frames to throw away after a seek, which lands a little before where it was asked to
    skip: u64,
    scratch: Vec<f32>,
}

// a song with what it needs around its session, its bytes, its loudness evening, its length and how far it has been decoded
struct Track {
    session: Session,
    buffer: Arc<StreamBuffer>,
    gain: f32,
    duration: f64,
    // output frames made from it so far, which says where in the song the decoder is
    frames: u64,
}

// a song waiting its turn, not opened yet
struct Queued {
    buffer: Arc<StreamBuffer>,
    gain: f32,
    duration: f64,
}

// two songs overlapping, the outgoing one fading down while the next one comes up
struct Fade {
    next: Track,
    done: u64,
    total: u64,
    out: Vec<f32>,
    inc: Vec<f32>,
    out_ended: bool,
}

struct Blend {
    mix: Mix,
    next: Track,
    lead: Vec<f32>,
}

const LAST_CALL: f64 = 10_500.0;
const LATE_BEATS: f64 = 0.5;

struct Decoder {
    shared: Arc<Shared>,
    rate: u32,
    channels: usize,
    current: Option<Track>,
    queued: Option<Queued>,
    fade: Option<Fade>,
    blend: Option<Blend>,
    desk: Desk,
    // samples ready for the ring, and the frames written into it so far
    ready: Vec<f32>,
    written: u64,
}

pub(crate) fn run(commands: Receiver<Command>, mut ring: Producer<f32>, shared: Arc<Shared>, out_rate: u32, out_channels: usize) {
    let mut d = Decoder { shared, rate: out_rate, channels: out_channels, current: None, queued: None, fade: None, blend: None, desk: Desk::default(), ready: Vec::new(), written: 0 };
    loop {
        // when idle it sleeps until told to do something, and when busy it only glances at the mailbox between chunks
        let command = if d.current.is_none() && d.ready.is_empty() {
            match commands.recv() {
                Ok(c) => Some(c),
                Err(_) => return,
            }
        } else {
            match commands.recv_timeout(Duration::ZERO) {
                Ok(c) => Some(c),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        };
        if let Some(command) = command {
            d.obey(command);
            continue;
        }

        // samples go into the ring in whole frames, as many as fit, and the rest waits for the speaker to make room
        if !d.ready.is_empty() {
            let fits = (ring.slots() / d.channels) * d.channels;
            let n = fits.min(d.ready.len());
            if n == 0 {
                std::thread::sleep(Duration::from_millis(5));
                continue;
            }
            if let Ok(chunk) = ring.write_chunk_uninit(n) {
                chunk.fill_from_iter(d.ready.drain(..n));
                d.written += (n / d.channels) as u64;
            }
            continue;
        }
        d.produce();
    }
}

impl Decoder {
    fn obey(&mut self, command: Command) {
        match command {
            Command::Load { buffer, gain, duration, position, generation } => {
                self.ready.clear();
                self.fade = None;
                self.blend = None;
                self.desk.forget();
                self.queued = None;
                self.current = None;
                self.flush(0.0);
                self.shared.decoded_all.store(false, Ordering::Release);
                self.shared.ended.store(false, Ordering::Release);
                self.current = match open(buffer.clone(), self.rate) {
                    Ok(mut session) => {
                        if position > 0.0 && !session.seek(position) {
                            if !buffer.dropped() {
                                self.shared.fail("Couldn't start this song at the requested position.".into());
                            }
                            return;
                        }
                        if position > 0.0 {
                            self.flush(position);
                        }
                        if let Ok(mut slot) = self.shared.decoded.lock() {
                            *slot = session.meta.clone();
                        }
                        self.shared.loaded_generation.store(generation, Ordering::Release);
                        Some(Track { session, buffer, gain, duration, frames: (position * self.rate as f64) as u64 })
                    }
                    // a song skipped while it was still opening goes quietly, or its error would land on the next one
                    Err(e) => {
                        if !buffer.dropped() {
                            self.shared.fail(e);
                        }
                        None
                    }
                };
            }
            Command::Queue { buffer, gain, duration } => {
                self.call_off();
                self.desk.forget();
                self.queued = Some(Queued { buffer, gain, duration });
            }
            Command::Unqueue => {
                self.call_off();
                self.desk.forget();
                self.queued = None;
            }
            Command::Seek(seconds, result) => {
                // a switch the speaker hasn't reached yet happens now, so the ui and the sound agree on which song this seek is in
                if self.shared.switch_at.swap(u64::MAX, Ordering::AcqRel) != u64::MAX && self.shared.switch_song.load(Ordering::Acquire) {
                    self.shared.switched.store(true, Ordering::Release);
                }
                if let Some(fade) = self.fade.take() {
                    self.current = Some(fade.next);
                }
                if let Some(blend) = self.blend.take() {
                    if blend.mix.swapped {
                        self.current = Some(blend.next);
                    } else {
                        self.queued = Some(Queued { buffer: blend.next.buffer, gain: blend.next.gain, duration: blend.next.duration });
                    }
                }
                self.desk.forget();
                let mut positioned = false;
                if let Some(track) = &mut self.current {
                    self.ready.clear();
                    if track.session.seek(seconds) {
                        track.frames = (seconds * self.rate as f64) as u64;
                        self.flush(seconds);
                        self.shared.decoded_all.store(false, Ordering::Release);
                        self.shared.ended.store(false, Ordering::Release);
                        positioned = !self.shared.flush.load(Ordering::Acquire);
                    }
                }
                if let Some(result) = result {
                    let _ = result.send(positioned);
                }
            }
            Command::Stop => {
                self.current = None;
                self.queued = None;
                self.fade = None;
                self.blend = None;
                self.desk.forget();
                self.ready.clear();
                self.flush(0.0);
            }
        }
    }

    // empties what's queued for the speaker and starts counting the position again from seconds
    fn flush(&self, seconds: f64) {
        self.shared.switch_at.store(u64::MAX, Ordering::Release);
        self.shared.base_ms.store((seconds * 1000.0) as u64, Ordering::Release);
        self.shared.flush.store(true, Ordering::Release);
        // the speaker drops what's queued on its next pass, which is a few milliseconds away
        for _ in 0..100 {
            if !self.shared.flush.load(Ordering::Acquire) {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    // where in the output the next sample to be made will land
    fn produced(&self) -> u64 {
        self.written + (self.ready.len() / self.channels) as u64
    }

    fn fade_secs(&self) -> f64 {
        self.shared.crossfade_ms.load(Ordering::Acquire) as f64 / 1000.0
    }

    fn produce(&mut self) {
        if self.fade.is_some() {
            self.produce_fade();
            return;
        }
        if self.blend.is_some() {
            self.produce_blend();
            return;
        }
        if self.start_blend() {
            return;
        }
        let Some(track) = &self.current else { return };
        // close enough to the end with the next song in hand, so start fading
        let fade = self.fade_secs();
        let at = track.frames as f64 / self.rate as f64;
        let due = fade > 0.05 && track.duration > fade * 2.0 && at >= track.duration - fade;
        if due && self.queued.as_ref().is_some_and(|q| q.buffer.has_enough(NEXT_READY_BYTES)) {
            if let Some(next) = self.open_queued() {
                let total = (fade * self.rate as f64) as u64;
                self.mark_switch();
                self.fade = Some(Fade { next, done: 0, total: total.max(1), out: Vec::new(), inc: Vec::new(), out_ended: false });
                return;
            }
        }
        let Some(track) = &mut self.current else { return };
        match track.session.next_stereo() {
            Some(mut stereo) => {
                scale(&mut stereo, track.gain);
                track.frames += (stereo.len() / 2) as u64;
                spread(&stereo, self.channels, &mut self.ready);
            }
            None => self.finish_current(),
        }
    }

    // the song ran out, a failed download says so unless the song was skipped, a queued song follows with no gap, otherwise the speaker plays out what's left
    fn finish_current(&mut self) {
        if let Some(track) = self.current.as_ref().filter(|t| t.buffer.failed()) {
            let skipped = track.buffer.dropped();
            self.current = None;
            if !skipped {
                self.shared.fail("The connection dropped partway through this song.".into());
            }
            return;
        }
        if self.queued.is_some() {
            if let Some(next) = self.open_queued() {
                if let Ok(mut slot) = self.shared.decoded.lock() {
                    *slot = next.session.meta.clone();
                }
                self.mark_switch();
                self.current = Some(next);
                return;
            }
        }
        self.current = None;
        self.shared.decoded_all.store(true, Ordering::Release);
    }

    fn open_queued(&mut self) -> Option<Track> {
        let q = self.queued.take()?;
        match open(q.buffer.clone(), self.rate) {
            Ok(session) => Some(Track { session, buffer: q.buffer, gain: q.gain, duration: q.duration, frames: 0 }),
            Err(_) => None,
        }
    }

    // the speaker counts the next song from here on
    fn mark_switch(&self) {
        self.mark(self.produced(), 0.0, true);
    }

    fn mark(&self, at: u64, position_ms: f64, song: bool) {
        self.shared.switch_base.store(position_ms.max(0.0) as u64, Ordering::Release);
        self.shared.switch_song.store(song, Ordering::Release);
        self.shared.switch_at.store(at, Ordering::Release);
    }

    fn call_off(&mut self) {
        let Some(blend) = self.blend.take_if(|b| !b.mix.swapped) else { return };
        let rest = blend.mix.into_current();
        spread(&rest, self.channels, &mut self.ready);
    }

    fn plan(&mut self) -> Option<Plan> {
        let taste: Taste = self.shared.crossmix.lock().ok().and_then(|t| *t)?;
        let (track, queued) = (self.current.as_ref()?, self.queued.as_ref()?);
        if track.duration <= 0.0 {
            return None;
        }
        let now = track.media_ms(self.rate);
        let (out, inc) = ((&track.buffer, track.duration * 1000.0), (&queued.buffer, queued.duration * 1000.0));
        let hurry = now >= track.duration * 1000.0 - LAST_CALL;
        let plan = self.desk.plan(out, inc, taste, now, hurry)?;
        let beat = (now - plan.out_start) / plan.out_beat;
        if beat > LATE_BEATS {
            self.desk.again();
            return None;
        }
        let run_up = if plan.out_speed > 1.0 { RUN_UP } else { 0.25 };
        (beat >= -run_up - 60.0 / plan.out_beat).then_some(plan)
    }

    fn start_blend(&mut self) -> bool {
        let Some(plan) = self.plan() else { return false };
        let Some(now) = self.current.as_ref().map(|t| t.media_ms(self.rate)) else { return false };
        let Some(queued) = &self.queued else { return false };
        let (buffer, gain, duration) = (queued.buffer.clone(), queued.gain, queued.duration);
        let mix = Mix::new(plan, self.rate, now);
        let entry = mix.entry_ms();
        let opened = open(buffer.clone(), self.rate).ok().and_then(|mut session| {
            (entry <= 0.0 || session.seek(entry / 1000.0)).then(|| {
                let late = session.delay() * 2;
                let mut lead = Vec::new();
                while lead.len() < late {
                    let Some(more) = session.next_stereo() else { break };
                    lead.extend_from_slice(&more);
                }
                lead.drain(..late.min(lead.len()));
                scale(&mut lead, gain);
                (session, lead)
            })
        });
        let Some((session, lead)) = opened else {
            self.desk.give_up();
            return false;
        };
        #[cfg(not(test))]
        crate::diag::log(&format!(
            "crossmix: {:?}, {} beats, swap at {:.1} s, next from {:.1} s, matched {}, speeds {:.3} and {:.3}",
            plan.style,
            plan.length,
            plan.out_at(f64::from(plan.swap)) / 1000.0,
            entry / 1000.0,
            plan.matched,
            plan.out_speed,
            plan.in_speed()
        ));
        self.queued = None;
        self.desk.forget();
        self.blend = Some(Blend { mix, next: Track { session, buffer, gain, duration, frames: 0 }, lead });
        true
    }

    fn produce_blend(&mut self) {
        let before = self.produced();
        let Some(blend) = &mut self.blend else { return };
        let Blend { mix, next, lead } = blend;
        let mut current = self.current.as_mut();
        let mut pull_out = || {
            let track = current.as_mut()?;
            let mut s = track.session.next_stereo()?;
            scale(&mut s, track.gain);
            track.frames += (s.len() / 2) as u64;
            Some(s)
        };
        let mut pull_inc = || {
            if !lead.is_empty() {
                return Some(std::mem::take(lead));
            }
            let mut s = next.session.next_stereo()?;
            scale(&mut s, next.gain);
            Some(s)
        };
        let mut mixed = Vec::new();
        let swap = mix.render(&mut pull_out, &mut pull_inc, &mut mixed);
        let (over, cue) = (mix.over() || mix.inc_ended(), mix.plan.in_cue);
        spread(&mixed, self.channels, &mut self.ready);
        if let Some(at) = swap {
            self.mark(before + at as u64, cue, true);
        }
        if !over {
            return;
        }
        let Some(blend) = self.blend.take() else { return };
        let position = blend.mix.entry_ms() + blend.mix.taken() as f64 * 1000.0 / f64::from(self.rate);
        if !blend.mix.swapped {
            self.mark(self.produced(), position, true);
        } else if self.shared.switch_at.load(Ordering::Acquire) == u64::MAX && blend.mix.plan.in_speed() != 1.0 {
            self.mark(self.produced(), position, false);
        }
        let mut next = blend.next;
        let mut rest = blend.mix.into_next();
        rest.extend_from_slice(&blend.lead);
        next.frames = ((position / 1000.0 + next.session.delay_secs(self.rate)) * f64::from(self.rate)) as u64 + (rest.len() / 2) as u64;
        spread(&rest, self.channels, &mut self.ready);
        if let Ok(mut slot) = self.shared.decoded.lock() {
            *slot = next.session.meta.clone();
        }
        self.current = Some(next);
    }

    // both songs, mixed on equal-power curves, one chunk at a time
    fn produce_fade(&mut self) {
        let Some(fade) = &mut self.fade else { return };
        let Some(cur) = &mut self.current else {
            // nothing to fade from any more, the next song simply carries on
            if let Some(f) = self.fade.take() {
                self.current = Some(f.next);
            }
            return;
        };
        let want = CHUNK * 2;
        while fade.out.len() < want && !fade.out_ended {
            match cur.session.next_stereo() {
                Some(mut s) => {
                    scale(&mut s, cur.gain);
                    fade.out.extend_from_slice(&s);
                }
                None => fade.out_ended = true,
            }
        }
        let mut next_ended = false;
        while fade.inc.len() < want {
            match fade.next.session.next_stereo() {
                Some(mut s) => {
                    scale(&mut s, fade.next.gain);
                    fade.inc.extend_from_slice(&s);
                }
                None => {
                    next_ended = true;
                    break;
                }
            }
        }
        let frames = if fade.out_ended { fade.inc.len() / 2 } else { (fade.out.len() / 2).min(fade.inc.len() / 2) };
        let mut mixed = Vec::with_capacity(frames * 2);
        for k in 0..frames {
            let t = ((fade.done + k as u64) as f32 / fade.total as f32).min(1.0);
            let (down, up) = ((t * FRAC_PI_2).cos(), (t * FRAC_PI_2).sin());
            let a = |i: usize| fade.out.get(i).copied().unwrap_or(0.0);
            mixed.push(a(k * 2) * down + fade.inc[k * 2] * up);
            mixed.push(a(k * 2 + 1) * down + fade.inc[k * 2 + 1] * up);
        }
        fade.out.drain(..(frames * 2).min(fade.out.len()));
        fade.inc.drain(..frames * 2);
        fade.done += frames as u64;
        fade.next.frames += frames as u64;
        cur.frames += frames as u64;
        spread(&mixed, self.channels, &mut self.ready);
        let over = fade.done >= fade.total || (fade.out_ended && fade.out.is_empty()) || next_ended;
        if over {
            if let Some(f) = self.fade.take() {
                let mut rest = f.inc;
                if !rest.is_empty() {
                    spread(&std::mem::take(&mut rest), self.channels, &mut self.ready);
                }
                if let Ok(mut slot) = self.shared.decoded.lock() {
                    *slot = f.next.session.meta.clone();
                }
                self.current = Some(f.next);
            }
        }
    }
}

impl Track {
    fn media_ms(&self, rate: u32) -> f64 {
        (self.frames as f64 / f64::from(rate) - self.session.delay_secs(rate)) * 1000.0
    }
}

pub(super) fn listen(buffer: &Arc<StreamBuffer>) -> Option<super::crossmix::rhythm::Rhythm> {
    use super::crossmix::rhythm::{Listener, RATE};
    let mut session = open(buffer.clone(), RATE).ok()?;
    let mut listener = Listener::default();
    let mut late = session.delay() * 2;
    while let Some(stereo) = session.next_stereo() {
        let from = late.min(stereo.len());
        late -= from;
        listener.feed(&stereo[from..]);
    }
    if buffer.failed() { None } else { listener.finish() }
}

fn scale(stereo: &mut [f32], gain: f32) {
    if (gain - 1.0).abs() > 1e-4 {
        stereo.iter_mut().for_each(|s| *s *= gain);
    }
}

// symphonia's own decoders plus opus, built once, so a phone's opus files and webm downloads play like any other song
fn codecs() -> &'static CodecRegistry {
    static CODECS: OnceLock<CodecRegistry> = OnceLock::new();
    CODECS.get_or_init(|| {
        let mut registry = CodecRegistry::new();
        symphonia::default::register_enabled_codecs(&mut registry);
        registry.register_audio_decoder_at_tier::<symphonia_opus::OpusDecoder>(Tier::Fallback);
        registry
    })
}

pub(super) fn verify(buffer: Arc<StreamBuffer>) -> Result<(), String> {
    let mut decoder = open(buffer, 48_000)?;
    decoder.next_stereo().filter(|samples| !samples.is_empty())
        .map(|_| ()).ok_or_else(|| "The downloaded file has no playable audio.".into())
}

#[cfg(test)]
pub(super) fn mono(raw: &[u8]) -> Vec<f32> {
    let buffer = StreamBuffer::new();
    buffer.set_total(raw.len() as u64);
    buffer.push(raw);
    buffer.finish(true);
    let mut session = open(buffer, 48_000).unwrap();
    std::iter::from_fn(|| session.next_stereo()).flat_map(|s| s.chunks_exact(2).map(|f| (f[0] + f[1]) * 0.5).collect::<Vec<_>>()).collect()
}

fn open(buffer: Arc<StreamBuffer>, out_rate: u32) -> Result<Session, String> {
    let failed = buffer.clone();
    let source = MediaSourceStream::new(Box::new(Reader::new(buffer)), MediaSourceStreamOptions::default());
    let mut hint = Hint::new();
    hint.with_extension("m4a");
    let format = symphonia::default::get_probe().probe(&hint, source, FormatOptions::default(), MetadataOptions::default()).map_err(|_| {
        if failed.failed() {
            "Couldn't download this song. Check your connection and try again.".to_string()
        } else {
            "This song's file looks damaged, so it can't play.".to_string()
        }
    })?;
    let track = format.default_track(TrackType::Audio).ok_or("This song has no sound in it.")?;
    let track_id = track.id;
    let params = track.codec_params.as_ref().and_then(|p| p.audio()).ok_or("This song has no sound in it.")?.clone();
    let decoder = codecs()
        .make_audio_decoder(&params, &AudioDecoderOptions::default())
        .map_err(|_| "This song comes in a format the app can't play yet.".to_string())?;
    let in_rate = params.sample_rate.unwrap_or(44_100);
    let channels = params.channels.as_ref().map(|c| c.count()).filter(|&n| n > 0);
    let meta = super::DecodedMeta {
        codec: Some(decoder.codec_info().short_name.to_uppercase()),
        sample_rate: params.sample_rate,
        channels,
        bit_depth: params.bits_per_sample,
        resampled_from: (in_rate != out_rate).then_some(in_rate),
        resampled_to: (in_rate != out_rate).then_some(out_rate),
    };
    let resampler = if in_rate == out_rate {
        None
    } else {
        Some(Fft::<f32>::new(in_rate as usize, out_rate as usize, CHUNK, 2, FixedSync::Input).map_err(|_| "Couldn't match the speaker's sample rate.".to_string())?)
    };
    Ok(Session { format, decoder, track: track_id, meta, resampler, pending: Vec::new(), skip: 0, scratch: Vec::new() })
}

impl Session {
    fn delay(&self) -> usize {
        self.resampler.as_ref().map_or(0, |r| r.output_delay())
    }

    fn delay_secs(&self, rate: u32) -> f64 {
        self.delay() as f64 / f64::from(rate)
    }

    fn seek(&mut self, seconds: f64) -> bool {
        let Some(time) = Time::try_from_secs_f64(seconds.max(0.0)) else { return false };
        let Ok(seeked) = self.format.seek(SeekMode::Accurate, SeekTo::Time { time, track_id: Some(self.track) }) else { return false };
        self.skip = seeked.required_ts.get().saturating_sub(seeked.actual_ts.get()) as u64;
        self.decoder.reset();
        self.pending.clear();
        if let Some(r) = &mut self.resampler {
            r.reset();
        }
        true
    }

    // the next stretch of the song as interleaved stereo at the speaker's rate, or none at the end
    fn next_stereo(&mut self) -> Option<Vec<f32>> {
        loop {
            let packet = match self.format.next_packet() {
                Ok(Some(p)) => p,
                Ok(None) | Err(_) => return self.drain(),
            };
            if packet.track_id != self.track {
                continue;
            }
            // a damaged packet is skipped rather than ending the song
            let Ok(decoded) = self.decoder.decode(&packet) else { continue };
            let channels = decoded.spec().channels().count().max(1);
            self.scratch.clear();
            decoded.copy_to_vec_interleaved::<f32>(&mut self.scratch);
            let mut stereo = to_stereo(&self.scratch, channels);
            if self.skip > 0 {
                let drop = (self.skip as usize).min(stereo.len() / 2);
                stereo.drain(..drop * 2);
                self.skip -= drop as u64;
            }
            let out = self.resample(stereo, false);
            if !out.is_empty() {
                return Some(out);
            }
        }
    }

    // whatever the resampler is still holding once the song has run out
    fn drain(&mut self) -> Option<Vec<f32>> {
        if self.resampler.is_none() || self.pending.is_empty() {
            return None;
        }
        let out = self.resample(Vec::new(), true);
        (!out.is_empty()).then_some(out)
    }

    fn resample(&mut self, stereo: Vec<f32>, last: bool) -> Vec<f32> {
        let Some(resampler) = &mut self.resampler else { return stereo };
        self.pending.extend_from_slice(&stereo);
        let mut out = Vec::new();
        let mut chunk_out = vec![0.0f32; resampler.output_frames_max() * 2];
        while self.pending.len() >= CHUNK * 2 || (last && !self.pending.is_empty()) {
            let frames = (self.pending.len() / 2).min(CHUNK);
            let mut input = self.pending[..frames * 2].to_vec();
            // the final short chunk is padded with silence because the resampler only takes whole chunks
            input.resize(CHUNK * 2, 0.0);
            let Ok(input_adapter) = InterleavedSlice::new(&input, 2, CHUNK) else { break };
            let out_frames = resampler.output_frames_max();
            let Ok(mut output_adapter) = InterleavedSlice::new_mut(&mut chunk_out, 2, out_frames) else { break };
            let Ok((_, produced)) = resampler.process_into_buffer(&input_adapter, &mut output_adapter, None) else { break };
            out.extend_from_slice(&chunk_out[..produced * 2]);
            self.pending.drain(..frames * 2);
        }
        out
    }
}

fn to_stereo(samples: &[f32], channels: usize) -> Vec<f32> {
    match channels {
        2 => samples.to_vec(),
        1 => samples.iter().flat_map(|s| [*s, *s]).collect(),
        n => samples.chunks(n).flat_map(|f| [f[0], f[1]]).collect(),
    }
}

// stereo laid out for however many channels the speaker has, left and right first and any others silent
fn spread(stereo: &[f32], channels: usize, out: &mut Vec<f32>) {
    if channels == 2 {
        out.extend_from_slice(stereo);
        return;
    }
    for frame in stereo.chunks(2) {
        match channels {
            1 => out.push((frame[0] + frame[1]) * 0.5),
            _ => {
                out.push(frame[0]);
                out.push(frame[1]);
                out.extend(std::iter::repeat_n(0.0, channels - 2));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(name: &str, rate: u32, samples: &[f32]) -> (std::path::PathBuf, Arc<StreamBuffer>) {
        let path = std::env::temp_dir().join(format!("vinyl-mix-{name}-{}.wav", std::process::id()));
        let size = samples.len() as u32 * 2;
        let mut bytes = b"RIFF".to_vec();
        bytes.extend((36 + size).to_le_bytes());
        bytes.extend(b"WAVEfmt ");
        bytes.extend(16u32.to_le_bytes());
        for v in [1u16, 2] {
            bytes.extend(v.to_le_bytes());
        }
        bytes.extend(rate.to_le_bytes());
        bytes.extend((rate * 4).to_le_bytes());
        bytes.extend(4u16.to_le_bytes());
        bytes.extend(16u16.to_le_bytes());
        bytes.extend(b"data");
        bytes.extend(size.to_le_bytes());
        samples.iter().for_each(|s| bytes.extend(((s * 32767.0) as i16).to_le_bytes()));
        std::fs::write(&path, bytes).unwrap();
        let buffer = StreamBuffer::from_file(path.clone()).unwrap();
        (path, buffer)
    }

    fn decoder(taste: Option<Taste>) -> Decoder {
        let shared = Arc::new(Shared::default());
        *shared.crossmix.lock().unwrap() = taste;
        Decoder { shared, rate: 48_000, channels: 2, current: None, queued: None, fade: None, blend: None, desk: Desk::default(), ready: Vec::new(), written: 0 }
    }

    type Files = [std::path::PathBuf; 2];

    fn pair(d: &mut Decoder, name: &str, tempos: [f64; 2]) -> (Files, Vec<f32>) {
        use crate::audio::crossmix::tests::drums;
        let second = drums(48_000, tempos[1], 80.0, 0.2, 220.0);
        let (a, first) = wav(&format!("{name}-a"), 44_100, &drums(44_100, tempos[0], 70.0, 0.4, 220.0));
        let (b, queued) = wav(&format!("{name}-b"), 48_000, &second);
        d.obey(Command::Load { buffer: first, gain: 1.0, duration: 70.0, position: 0.0, generation: 1 });
        d.obey(Command::Queue { buffer: queued, gain: 1.0, duration: 80.0 });
        ([a, b], second)
    }

    fn until(d: &mut Decoder, done: impl Fn(&Decoder) -> bool) {
        while !done(d) {
            while d.desk.waiting() && matches!(&d.current, Some(t) if t.frames > 48_000 * 20) && !d.settled() {
                std::thread::sleep(Duration::from_millis(8));
            }
            d.produce();
            d.written += (d.ready.len() / 2) as u64;
            d.ready.clear();
            assert!(d.written < 48_000 * 200);
        }
    }

    impl Decoder {
        fn settled(&mut self) -> bool {
            self.plan();
            !self.desk.waiting()
        }
    }

    fn tidy(files: Files) {
        files.iter().for_each(|p| drop(std::fs::remove_file(p)));
    }

    #[test]
    fn crossmix_carries_into_the_next_song_and_keeps_its_position() {
        for (name, tempos) in [("up", [120.0, 123.0]), ("down", [123.0, 120.0])] {
            let mut d = decoder(Some(Taste::default()));
            let (files, second) = pair(&mut d, name, tempos);
            until(&mut d, |d| d.blend.is_some());
            let plan = d.blend.as_ref().unwrap().mix.plan;
            println!("{plan:?}");
            assert!(plan.matched);
            until(&mut d, |d| d.shared.switch_at.load(Ordering::Acquire) != u64::MAX);
            let base = d.shared.switch_base.load(Ordering::Acquire) as f64;
            assert!((base - plan.in_cue).abs() < 2.0 && d.shared.switch_song.load(Ordering::Acquire));
            d.shared.switch_at.store(u64::MAX, Ordering::Release);
            until(&mut d, |d| d.blend.is_none());
            let next = d.current.as_ref().unwrap();
            assert!((next.duration - 80.0).abs() < 0.1);
            let at = next.frames as usize;
            assert_eq!(d.shared.switch_at.load(Ordering::Acquire) != u64::MAX, plan.in_speed() != 1.0);
            assert!(!d.shared.switch_song.load(Ordering::Acquire) || plan.in_speed() == 1.0);
            d.ready.clear();
            d.produce();
            let off = |shift: i64| -> f32 { d.ready.iter().take(800).enumerate().map(|(i, x)| (x - second[(at as i64 + shift) as usize * 2 + i]).abs()).sum::<f32>() / 800.0 };
            let best = (-60..=60).min_by(|a, b| off(*a).total_cmp(&off(*b))).unwrap();
            assert!(best.abs() <= 48 && off(best) < 0.01, "{name}: {best} frames away, {}", off(best));
            tidy(files);
        }
    }

    #[test]
    fn seeking_or_changing_the_queue_calls_the_mix_off() {
        let mut d = decoder(Some(Taste::default()));
        let (files, _) = pair(&mut d, "seek", [120.0, 123.0]);
        until(&mut d, |d| d.blend.is_some());
        d.obey(Command::Seek(5.0, None));
        assert!(d.blend.is_none() && d.queued.is_some());
        assert!((d.current.as_ref().unwrap().duration - 70.0).abs() < 0.1);
        until(&mut d, |d| d.blend.is_some());
        d.obey(Command::Unqueue);
        assert!(d.blend.is_none() && d.queued.is_none());
        until(&mut d, |d| d.current.is_none());
        assert!(d.shared.decoded_all.load(Ordering::Acquire));
        d.obey(Command::Stop);
        tidy(files);
        let (files, _) = pair(&mut d, "after", [120.0, 123.0]);
        until(&mut d, |d| d.blend.as_ref().is_some_and(|b| b.mix.swapped));
        d.obey(Command::Seek(30.0, None));
        assert!(d.blend.is_none());
        assert!((d.current.as_ref().unwrap().duration - 80.0).abs() < 0.1);
        assert!(d.shared.switched.load(Ordering::Acquire));
        tidy(files);
    }

    #[test]
    fn songs_still_follow_with_no_gap_when_crossmix_is_off() {
        let mut d = decoder(None);
        let (files, _) = pair(&mut d, "plain", [120.0, 123.0]);
        until(&mut d, |d| d.queued.is_none());
        assert!(d.blend.is_none() && d.written > 48_000 * 69);
        assert_eq!(d.shared.switch_base.load(Ordering::Acquire), 0);
        tidy(files);
    }
}
