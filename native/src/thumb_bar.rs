use crate::backend::Wake;
use crate::ui::icon_mask;
use std::ffi::c_void;
use std::sync::mpsc::{self, Receiver, Sender};
use windows::core::{w, GUID};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, PROPERTYKEY, WPARAM};
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::Shell::{
    DefSubclassProc, ITaskbarList3, SHChangeNotify, SetWindowSubclass, SHCNE_UPDATEITEM, SHCNF_PATHW, TaskbarList, THBF_DISABLED, THBF_ENABLED, THB_FLAGS, THB_ICON, THB_TOOLTIP, THUMBBUTTON,
};
use windows::Win32::UI::WindowsAndMessaging::{CreateIcon, GetSystemMetrics, RegisterWindowMessageW, HICON, SM_CXSMICON, WM_COMMAND};

const CLICKED: usize = 0x1800;
const FIRST: u32 = 0xA10;
const FACE: u32 = 21;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Like,
    Previous,
    Play,
    Next,
}

const ORDER: [Press; 4] = [Press::Like, Press::Previous, Press::Play, Press::Next];

enum News {
    Ready,
    Pressed(Press),
}

struct Hook {
    ready: u32,
    news: Sender<News>,
    wake: Wake,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Look {
    pub song: bool,
    pub playing: bool,
    pub liked: bool,
}

pub struct ThumbBar {
    hwnd: HWND,
    list: ITaskbarList3,
    news: Receiver<News>,
    icons: [HICON; 6],
    added: bool,
    shown: Option<Look>,
}

fn pressed(word: usize) -> Option<Press> {
    if word >> 16 & 0xFFFF != CLICKED {
        return None;
    }
    ORDER.get(((word & 0xFFFF) as u32).checked_sub(FIRST)? as usize).copied()
}

unsafe extern "system" fn hook(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM, _: usize, data: usize) -> LRESULT {
    let hook = unsafe { &*(data as *const Hook) };
    let news = if message == hook.ready {
        Some(News::Ready)
    } else if message == WM_COMMAND {
        pressed(w.0).map(News::Pressed)
    } else {
        None
    };
    if let Some(news) = news {
        let handled = matches!(news, News::Pressed(_));
        if hook.news.send(news).is_ok() {
            (hook.wake)();
        }
        if handled {
            return LRESULT(0);
        }
    }
    unsafe { DefSubclassProc(hwnd, message, w, l) }
}

fn picture(name: &str) -> Option<HICON> {
    let size = unsafe { GetSystemMetrics(SM_CXSMICON) }.clamp(16, 64) as usize;
    let inner = size * 4 / 5;
    let mask = icon_mask(name, inner as u32, inner as u32);
    let edge = (size - inner) / 2;
    let mut colors = vec![0u8; size * size * 4];
    for (y, line) in mask.chunks(inner).enumerate() {
        for (x, alpha) in line.iter().enumerate() {
            let at = ((y + edge) * size + x + edge) * 4;
            colors[at..at + 4].copy_from_slice(&[255, 255, 255, *alpha]);
        }
    }
    let clear = vec![0u8; size.div_ceil(16) * 2 * size];
    unsafe { CreateIcon(None, size as i32, size as i32, 1, 32, clear.as_ptr(), colors.as_ptr()) }.ok()
}

const IDENTITY: GUID = GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3);

pub fn introduce(hwnd: *mut c_void) {
    introduce_as(hwnd, "", "Vinyl", "Eduardo2506.Vinyl");
}

pub fn introduce_as(hwnd: *mut c_void, with: &str, name: &str, identity: &str) {
    let Ok(program) = std::env::current_exe() else { return };
    let program = program.display().to_string();
    let told = || -> windows::core::Result<()> {
        let store: IPropertyStore = unsafe { SHGetPropertyStoreForWindow(HWND(hwnd)) }?;
        let words = [(2, format!("\"{program}\" {with}").trim().to_string()), (3, format!("{program},-{FACE}")), (4, name.to_string()), (5, identity.to_string())];
        for (pid, value) in words {
            unsafe { store.SetValue(&PROPERTYKEY { fmtid: IDENTITY, pid }, &PROPVARIANT::from(value.as_str())) }?;
        }
        unsafe { store.Commit() }
    };
    if let Err(why) = told() {
        crate::diag::log(&format!("taskbar identity: {why}"));
    }
    let path = windows::core::HSTRING::from(program.as_str());
    unsafe { SHChangeNotify(SHCNE_UPDATEITEM, SHCNF_PATHW, Some(path.as_ptr().cast()), None) };
}

impl ThumbBar {
    pub fn start(hwnd: *mut c_void, wake: Wake) -> Option<Self> {
        let hwnd = HWND(hwnd);
        let names = ["heart", "heartFilled", "skipTriangleBack", "play", "pause", "skipTriangle"];
        let icons: Vec<HICON> = names.iter().filter_map(|name| picture(name)).collect();
        let icons = icons.try_into().ok()?;
        let list: ITaskbarList3 = unsafe { CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER) }.ok()?;
        unsafe { list.HrInit() }.ok()?;
        let (send, news) = mpsc::channel();
        let ready = unsafe { RegisterWindowMessageW(w!("TaskbarButtonCreated")) };
        let data = Box::into_raw(Box::new(Hook { ready, news: send, wake }));
        if !unsafe { SetWindowSubclass(hwnd, Some(hook), FIRST as usize, data as usize) }.as_bool() {
            drop(unsafe { Box::from_raw(data) });
            return None;
        }
        Some(Self { hwnd, list, news, icons, added: false, shown: None })
    }

    pub fn presses(&mut self) -> Vec<Press> {
        let mut out = Vec::new();
        while let Ok(news) = self.news.try_recv() {
            match news {
                News::Ready => (self.added, self.shown) = (false, None),
                News::Pressed(press) => out.push(press),
            }
        }
        out
    }

    fn buttons(&self, look: Look) -> [THUMBBUTTON; 4] {
        ORDER.map(|press| {
            let (icon, tip) = match press {
                Press::Like if look.liked => (1, "Remove like"),
                Press::Like => (0, "Like this song"),
                Press::Previous => (2, "Previous"),
                Press::Play if look.playing => (4, "Pause"),
                Press::Play => (3, "Play"),
                Press::Next => (5, "Next"),
            };
            let mut button = THUMBBUTTON {
                dwMask: THB_ICON | THB_TOOLTIP | THB_FLAGS,
                iId: FIRST + press as u32,
                hIcon: self.icons[icon],
                dwFlags: if look.song { THBF_ENABLED } else { THBF_DISABLED },
                ..THUMBBUTTON::default()
            };
            let tip = crate::i18n::tr_str(tip).encode_utf16().take(button.szTip.len() - 1);
            button.szTip.iter_mut().zip(tip).for_each(|(to, from)| *to = from);
            button
        })
    }

    pub fn show(&mut self, look: Look) {
        if self.shown == Some(look) {
            return;
        }
        let buttons = self.buttons(look);
        let done = unsafe { if self.added { self.list.ThumbBarUpdateButtons(self.hwnd, &buttons) } else { self.list.ThumbBarAddButtons(self.hwnd, &buttons) } };
        self.shown = Some(look);
        match done {
            Ok(()) => self.added = true,
            Err(why) => crate::diag::log(&format!("taskbar buttons: {why}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_clicks_on_our_buttons_count() {
        let click = |id: u32| CLICKED << 16 | id as usize;
        assert_eq!(pressed(click(FIRST)), Some(Press::Like));
        assert_eq!(pressed(click(FIRST + 3)), Some(Press::Next));
        assert_eq!((pressed(click(FIRST + 4)), pressed(click(3)), pressed(FIRST as usize)), (None, None, None));
    }

    #[test]
    fn every_button_has_a_picture() {
        for name in ["heart", "heartFilled", "skipTriangleBack", "play", "pause", "skipTriangle"] {
            assert!(icon_mask(name, 13, 13).iter().any(|a| *a > 200), "{name}");
        }
    }
}
