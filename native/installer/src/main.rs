#![windows_subsystem = "windows"]

use std::ffi::OsStr;
use std::io::Read;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::process::Command;

const PACKED: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/vinyl.zst"));

#[link(name = "user32")]
extern "system" {
    fn MessageBoxW(window: *mut core::ffi::c_void, text: *const u16, title: *const u16, kind: u32) -> i32;
}

fn unpack(into: &Path) -> std::io::Result<()> {
    let wrong = |e: ruzstd::decoding::errors::FrameDecoderError| std::io::Error::other(e.to_string());
    let mut reader = ruzstd::decoding::StreamingDecoder::new(PACKED).map_err(wrong)?;
    let mut whole = Vec::with_capacity(96 << 20);
    reader.read_to_end(&mut whole)?;
    std::fs::write(into, whole)
}

fn work(folder: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    let program = folder.join("Vinyl.exe");
    unpack(&program)?;
    Command::new(program).arg("--setup").current_dir(folder).status().map(|_| ())
}

fn main() {
    let folder = std::env::temp_dir().join(format!("vinyl-setup-{}", std::process::id()));
    let ended = work(&folder);
    for _ in 0..20 {
        if std::fs::remove_dir_all(&folder).is_ok() || !folder.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
    }
    if let Err(why) = ended {
        let wide = |s: &str| OsStr::new(s).encode_wide().chain([0]).collect::<Vec<u16>>();
        let (text, title) = (wide(&format!("No se pudo abrir el instalador.\n\n{why}")), wide("Vinyl"));
        unsafe { MessageBoxW(core::ptr::null_mut(), text.as_ptr(), title.as_ptr(), 0x10) };
    }
}
