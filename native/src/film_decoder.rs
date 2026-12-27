use rust_h264::decoder::{ChromaFormat, Frame};
use std::mem::ManuallyDrop;
use std::sync::OnceLock;
use windows::core::{s, w, Interface, Result, HRESULT};
use windows::Win32::Foundation::{E_FAIL, E_INVALIDARG};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};

type Raw = *mut core::ffi::c_void;

struct Platform {
    sample: unsafe extern "system" fn(*mut Raw) -> HRESULT,
    memory: unsafe extern "system" fn(u32, *mut Raw) -> HRESULT,
    kind: unsafe extern "system" fn(*mut Raw) -> HRESULT,
}

fn platform() -> Option<&'static Platform> {
    static FOUND: OnceLock<Option<Platform>> = OnceLock::new();
    FOUND
        .get_or_init(|| unsafe {
            let library = LoadLibraryExW(w!("mfplat.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
            let start: unsafe extern "system" fn(u32, u32) -> HRESULT = std::mem::transmute(GetProcAddress(library, s!("MFStartup"))?);
            let found = Platform {
                sample: std::mem::transmute(GetProcAddress(library, s!("MFCreateSample"))?),
                memory: std::mem::transmute(GetProcAddress(library, s!("MFCreateMemoryBuffer"))?),
                kind: std::mem::transmute(GetProcAddress(library, s!("MFCreateMediaType"))?),
            };
            start(MF_VERSION, MFSTARTUP_LITE).is_ok().then_some(found)
        })
        .as_ref()
}

impl Platform {
    fn sample(&self, size: u32) -> Result<(IMFSample, IMFMediaBuffer)> {
        unsafe {
            let (mut sample, mut buffer) = (std::ptr::null_mut(), std::ptr::null_mut());
            (self.sample)(&mut sample).ok()?;
            let sample = IMFSample::from_raw(sample);
            (self.memory)(size, &mut buffer).ok()?;
            let buffer = IMFMediaBuffer::from_raw(buffer);
            sample.AddBuffer(&buffer)?;
            Ok((sample, buffer))
        }
    }

    fn kind(&self) -> Result<IMFMediaType> {
        unsafe {
            let mut kind = std::ptr::null_mut();
            (self.kind)(&mut kind).ok()?;
            Ok(IMFMediaType::from_raw(kind))
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Shape {
    width: usize,
    height: usize,
    stride: usize,
}

pub(crate) struct FastDecoder {
    engine: IMFTransform,
    platform: &'static Platform,
    headers: Vec<u8>,
    fresh: bool,
    ticks: i64,
    asked: (u32, u32),
    shape: Shape,
}

pub(crate) fn headers(avcc: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut at = 6;
    let mut take = |count: usize, at: &mut usize| -> Option<()> {
        for _ in 0..count {
            let size = u16::from_be_bytes([*avcc.get(*at)?, *avcc.get(*at + 1)?]) as usize;
            let body = avcc.get(*at + 2..*at + 2 + size)?;
            out.extend([0, 0, 0, 1]);
            out.extend(body);
            *at += 2 + size;
        }
        Some(())
    };
    take(usize::from(avcc.get(5)? & 0x1f), &mut at)?;
    let more = usize::from(*avcc.get(at)?);
    at += 1;
    take(more, &mut at)?;
    (!out.is_empty()).then_some(out)
}

pub(crate) fn with_marks(sample: &[u8], length_size: usize, out: &mut Vec<u8>) -> Option<()> {
    let mut at = 0;
    while at < sample.len() {
        let size = sample.get(at..at + length_size)?.iter().fold(0usize, |total, b| total << 8 | usize::from(*b));
        let body = sample.get(at + length_size..(at + length_size).checked_add(size)?)?;
        out.extend([0, 0, 0, 1]);
        out.extend(body);
        at += length_size + size;
    }
    Some(())
}

impl FastDecoder {
    pub fn new(avcc: &[u8], width: u32, height: u32) -> Result<Self> {
        let headers = headers(avcc).ok_or(E_INVALIDARG)?;
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let platform = platform().ok_or(E_FAIL)?;
            let engine: IMFTransform = CoCreateInstance(&CLSID_MSH264DecoderMFT, None, CLSCTX_INPROC_SERVER)?;
            let kind = platform.kind()?;
            kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            kind.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)?;
            kind.SetUINT64(&MF_MT_FRAME_SIZE, u64::from(width) << 32 | u64::from(height))?;
            engine.SetInputType(0, &kind, 0)?;
            let mut made = Self { engine, platform, headers, fresh: true, ticks: 0, asked: (width, height), shape: Shape::default() };
            made.settle()?;
            made.engine.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            made.engine.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
            Ok(made)
        }
    }

    pub fn restart(&mut self) {
        let _ = unsafe { self.engine.ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0) };
        self.fresh = true;
    }

    fn settle(&mut self) -> Result<()> {
        unsafe {
            for i in 0.. {
                let kind = self.engine.GetOutputAvailableType(0, i)?;
                if kind.GetGUID(&MF_MT_SUBTYPE)? != MFVideoFormat_NV12 {
                    continue;
                }
                self.engine.SetOutputType(0, &kind, 0)?;
                let size = kind.GetUINT64(&MF_MT_FRAME_SIZE)?;
                let (wide, tall) = ((size >> 32) as usize, (size & 0xffff_ffff) as usize);
                let stride = kind.GetUINT32(&MF_MT_DEFAULT_STRIDE).map_or(wide, |s| s as i32 as usize);
                let mut seen = [0u8; 16];
                let (mut width, mut height) = (wide, tall);
                if kind.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, &mut seen, None).is_ok() {
                    let side = |at: usize| i32::from_le_bytes([seen[at], seen[at + 1], seen[at + 2], seen[at + 3]]).max(0) as usize;
                    (width, height) = (side(8).min(wide), side(12).min(tall));
                } else if self.asked.0 as usize <= wide && self.asked.1 as usize <= tall {
                    (width, height) = (self.asked.0 as usize, self.asked.1 as usize);
                }
                self.shape = Shape { width, height, stride: stride.max(wide) };
                return Ok(());
            }
        }
        Err(E_FAIL.into())
    }

    pub fn feed(&mut self, sample: &[u8], length_size: usize) -> Result<Vec<Frame>> {
        let mut bytes = Vec::with_capacity(sample.len() + self.headers.len() + 64);
        if self.fresh {
            bytes.extend(&self.headers);
        }
        with_marks(sample, length_size, &mut bytes).ok_or(E_INVALIDARG)?;
        let (packet, buffer) = self.platform.sample(bytes.len() as u32)?;
        unsafe {
            let mut room = std::ptr::null_mut();
            buffer.Lock(&mut room, None, None)?;
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), room, bytes.len());
            buffer.Unlock()?;
            buffer.SetCurrentLength(bytes.len() as u32)?;
            packet.SetSampleTime(self.ticks)?;
            packet.SetSampleDuration(400_000)?;
        }
        self.ticks += 400_000;
        let mut frames = Vec::new();
        if let Err(why) = unsafe { self.engine.ProcessInput(0, &packet, 0) } {
            if why.code() != MF_E_NOTACCEPTING {
                return Err(why);
            }
            self.drain(&mut frames)?;
            unsafe { self.engine.ProcessInput(0, &packet, 0) }?;
        }
        self.fresh = false;
        self.drain(&mut frames)?;
        Ok(frames)
    }

    fn drain(&mut self, frames: &mut Vec<Frame>) -> Result<()> {
        for _ in 0..64 {
            let info = unsafe { self.engine.GetOutputStreamInfo(0) }?;
            let brings = info.dwFlags & MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 as u32 != 0;
            let room = if brings { None } else { Some(self.platform.sample(info.cbSize)?.0) };
            let mut out = [MFT_OUTPUT_DATA_BUFFER { dwStreamID: 0, pSample: ManuallyDrop::new(room), dwStatus: 0, pEvents: ManuallyDrop::new(None) }];
            let mut status = 0;
            let done = unsafe { self.engine.ProcessOutput(0, &mut out, &mut status) };
            let [out] = out;
            let picture = ManuallyDrop::into_inner(out.pSample);
            drop(ManuallyDrop::into_inner(out.pEvents));
            match done {
                Ok(()) => frames.extend(picture.map(|p| self.read(&p)).transpose()?.flatten()),
                Err(why) if why.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => return Ok(()),
                Err(why) if why.code() == MF_E_TRANSFORM_STREAM_CHANGE => self.settle()?,
                Err(why) => return Err(why),
            }
        }
        Ok(())
    }

    fn read(&self, picture: &IMFSample) -> Result<Option<Frame>> {
        let Shape { width, height, stride } = self.shape;
        unsafe {
            let buffer = picture.ConvertToContiguousBuffer()?;
            let (mut start, mut size) = (std::ptr::null_mut(), 0u32);
            buffer.Lock(&mut start, None, Some(&mut size))?;
            let bytes = std::slice::from_raw_parts(start, size as usize);
            let frame = split(bytes, width, height, stride);
            buffer.Unlock()?;
            Ok(frame)
        }
    }
}

fn split(bytes: &[u8], width: usize, height: usize, stride: usize) -> Option<Frame> {
    if width == 0 || height == 0 || stride < width {
        return None;
    }
    let rows = bytes.len() * 2 / 3 / stride;
    let (half_w, half_h) = (width.div_ceil(2), height.div_ceil(2));
    if rows < height || bytes.len() < rows * stride + (half_h - 1) * stride + half_w * 2 {
        return None;
    }
    let mut y = Vec::with_capacity(width * height);
    for row in bytes.chunks_exact(stride).take(height) {
        y.extend_from_slice(&row[..width]);
    }
    let (mut u, mut v) = (Vec::with_capacity(half_w * half_h), Vec::with_capacity(half_w * half_h));
    for row in 0..half_h {
        let from = (rows + row) * stride;
        let pairs = &bytes[from..from + half_w * 2];
        u.extend(pairs.iter().step_by(2));
        v.extend(pairs.iter().skip(1).step_by(2));
    }
    Some(Frame { width: width as u32, height: height as u32, y, u, v, pic_order_cnt: 0, chroma_format: ChromaFormat::Yuv420, bit_depth: 8 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stream_is_marked_for_windows() {
        let avcc = [1, 0x64, 0, 0x1f, 0xff, 0xe1, 0, 3, 0x67, 1, 2, 1, 0, 2, 0x68, 9];
        assert_eq!(headers(&avcc).unwrap(), [0, 0, 0, 1, 0x67, 1, 2, 0, 0, 0, 1, 0x68, 9]);
        assert!(headers(&avcc[..12]).is_none());
        let mut out = Vec::new();
        with_marks(&[0, 0, 0, 2, 0x65, 7, 0, 0, 0, 1, 0x41], 4, &mut out).unwrap();
        assert_eq!(out, [0, 0, 0, 1, 0x65, 7, 0, 0, 0, 1, 0x41]);
        assert!(with_marks(&[0, 0, 0, 9, 1], 4, &mut Vec::new()).is_none());
    }

    #[test]
    fn a_padded_picture_is_read_without_its_padding() {
        let (stride, rows) = (6, 4);
        let mut bytes = vec![0u8; stride * rows * 3 / 2];
        for y in 0..2 {
            for x in 0..4 {
                bytes[y * stride + x] = (10 * y + x) as u8;
            }
        }
        bytes[rows * stride..rows * stride + 4].copy_from_slice(&[50, 60, 51, 61]);
        let frame = split(&bytes, 4, 2, stride).unwrap();
        assert_eq!(frame.y, [0, 1, 2, 3, 10, 11, 12, 13]);
        assert_eq!((frame.u, frame.v), (vec![50, 51], vec![60, 61]));
        assert!(split(&bytes[..10], 4, 2, stride).is_none());
    }
}
