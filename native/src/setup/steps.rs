use std::ffi::{c_void, OsString};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use windows::core::{Interface, GUID, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, PROPERTYKEY};
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
use windows::Win32::System::Registry::{RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegGetValueW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_SZ};
use windows::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_LocalAppData, FOLDERID_Programs, IShellLinkW, SHChangeNotify, SHGetKnownFolderPath, ShellLink, KF_FLAG_DEFAULT, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};

pub const VERSION: &str = crate::shell::update::VERSION;
const EXE: &str = "Vinyl.exe";
const LINK: &str = "Vinyl.lnk";
const SHELF: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall";
const FIRST_KEY: &str = "{7A0B6B2E-3C1D-4E57-9C0A-5D2F8E41B7C3}_is1";
const HOME: &str = "https://github.com/Eduardo2506/VinylPC-Phone";
const CLASSES: &str = "Software\\Classes";
const LIST_KIND: &str = "Vinyl.Lista";
const LEAVING: &str = "vinyl-adios-";
const QUIET: u32 = 0x0800_0000;
const NAMED: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3), pid: 5 };

#[derive(Clone, Debug)]
pub struct Places {
    pub folder: PathBuf,
    pub programs: PathBuf,
    pub desktop: PathBuf,
    pub shelf: String,
    pub classes: String,
    pub data: PathBuf,
    pub scraps: PathBuf,
}

fn known(which: &GUID) -> Option<PathBuf> {
    let found = unsafe { SHGetKnownFolderPath(which, KF_FLAG_DEFAULT, None) }.ok()?;
    let path = PathBuf::from(OsString::from_wide(unsafe { found.as_wide() }));
    unsafe { CoTaskMemFree(Some(found.0 as *const c_void)) };
    Some(path)
}

impl Places {
    pub fn find() -> Option<Self> {
        if let Some(root) = std::env::var_os("VINYL_SETUP_ROOT").map(PathBuf::from) {
            return Some(Self::under(&root, "Software\\VinylPrueba"));
        }
        let local = known(&FOLDERID_LocalAppData)?;
        Some(Self {
            folder: local.join("Programs").join("Vinyl"),
            programs: known(&FOLDERID_Programs)?,
            desktop: known(&FOLDERID_Desktop)?,
            shelf: SHELF.into(),
            classes: CLASSES.into(),
            data: vinyl_core::profiles::base_dir(),
            scraps: local.join("vinyl"),
        })
    }

    pub fn under(root: &Path, shelf: &str) -> Self {
        Self {
            folder: root.join("app"),
            programs: root.join("inicio"),
            desktop: root.join("escritorio"),
            shelf: shelf.into(),
            classes: format!("{shelf}\\Clases"),
            data: root.join("datos").join("Vinyl"),
            scraps: root.join("local").join("vinyl"),
        }
    }

    pub fn exe(&self) -> PathBuf {
        self.folder.join(EXE)
    }

    fn key(&self) -> String {
        format!("{}\\Vinyl", self.shelf)
    }

    fn first_key(&self) -> String {
        format!("{}\\{FIRST_KEY}", self.shelf)
    }

    pub fn present(&self) -> Option<String> {
        self.exe().is_file().then(|| [self.key(), self.first_key()].iter().find_map(|k| words(k, "DisplayVersion")).unwrap_or_default())
    }

    pub fn has_desktop_link(&self) -> bool {
        self.desktop.join(LINK).exists()
    }
}

fn words(key: &str, name: &str) -> Option<String> {
    let mut room = [0u16; 512];
    let mut size = std::mem::size_of_val(&room) as u32;
    let done = unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), RRF_RT_REG_SZ, None, Some(room.as_mut_ptr().cast()), Some(&mut size)) };
    (done == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&room[..(size as usize / 2).saturating_sub(1)]))
}

struct Key(HKEY);

impl Key {
    fn make(path: &str) -> Result<Self, String> {
        let mut key = HKEY::default();
        let done = unsafe { RegCreateKeyExW(HKEY_CURRENT_USER, &HSTRING::from(path), None, PCWSTR::null(), REG_OPTION_NON_VOLATILE, KEY_WRITE, None, &mut key, None) };
        if done == ERROR_SUCCESS { Ok(Self(key)) } else { Err(format!("registry {}", done.0)) }
    }

    fn words(&self, name: &str, value: &str) {
        let wide: Vec<u8> = value.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        let _ = unsafe { RegSetValueExW(self.0, &HSTRING::from(name), None, REG_SZ, Some(&wide)) };
    }

    fn number(&self, name: &str, value: u32) {
        let _ = unsafe { RegSetValueExW(self.0, &HSTRING::from(name), None, REG_DWORD, Some(&value.to_le_bytes())) };
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

fn list(places: &Places) -> Result<(), String> {
    let exe = places.exe();
    let key = Key::make(&places.key())?;
    key.words("DisplayName", "Vinyl");
    key.words("DisplayVersion", VERSION);
    key.words("Publisher", "Eduardo2506");
    key.words("DisplayIcon", &exe.display().to_string());
    key.words("InstallLocation", &places.folder.display().to_string());
    key.words("UninstallString", &format!("\"{}\" {}", exe.display(), super::REMOVE));
    key.words("URLInfoAbout", HOME);
    key.number("EstimatedSize", std::fs::metadata(&exe).map_or(0, |m| (m.len() / 1024) as u32));
    key.number("NoModify", 1);
    key.number("NoRepair", 1);
    Ok(())
}

fn opener(places: &Places) -> String {
    format!("\"{}\" \"%1\"", places.exe().display())
}

fn answers(places: &Places) -> bool {
    let ours = opener(places);
    let at = |kind: &str| words(&format!("{}\\{kind}\\shell\\open\\command", places.classes), "").is_some_and(|c| c == ours);
    at("vinyl") && at(LIST_KIND) && words(&format!("{}\\.vinyl", places.classes), "").is_some_and(|k| k == LIST_KIND)
}

fn answer_links(places: &Places) -> Result<(), String> {
    let make = |path: &str| Key::make(&format!("{}\\{path}", places.classes));
    let icon = format!("\"{}\",0", places.exe().display());
    let link = make("vinyl")?;
    link.words("", "URL:Vinyl");
    link.words("URL Protocol", "");
    make(LIST_KIND)?.words("", "Vinyl");
    for kind in ["vinyl", LIST_KIND] {
        make(&format!("{kind}\\DefaultIcon"))?.words("", &icon);
        make(&format!("{kind}\\shell\\open\\command"))?.words("", &opener(places));
    }
    make(".vinyl")?.words("", LIST_KIND);
    Ok(())
}

pub fn answer_discord(app: &str) -> bool {
    let (Some(places), Ok(exe)) = (Places::find(), std::env::current_exe()) else { return false };
    answer_sign_in(&places, app, &exe).is_ok()
}

fn sign_in_key(places: &Places, app: &str) -> String {
    format!("{}\\{}", places.classes, vinyl_core::integrations::discord_live::scheme(app))
}

fn answer_sign_in(places: &Places, app: &str, exe: &Path) -> Result<(), String> {
    let path = sign_in_key(places, app);
    let link = Key::make(&path)?;
    link.words("", "URL:Vinyl");
    link.words("URL Protocol", "");
    Key::make(&format!("{path}\\shell\\open\\command"))?.words("", &format!("\"{}\" \"%1\"", exe.display()));
    Ok(())
}

fn stop_answering(places: &Places) {
    let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(sign_in_key(places, crate::shell::DISCORD_APP))) };
    if !answers(places) {
        return;
    }
    for kind in ["vinyl", LIST_KIND, ".vinyl"] {
        let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(format!("{}\\{kind}", places.classes))) };
    }
}

fn drop_first_installer(places: &Places) {
    let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(places.first_key())) };
    for name in ["unins000.exe", "unins000.dat", "unins000.msg"] {
        let _ = std::fs::remove_file(places.folder.join(name));
    }
}

pub fn keep_listed() {
    let Some(places) = Places::find() else { return };
    let here = std::env::current_exe().is_ok_and(|exe| same(&exe, &places.exe()));
    let first = words(&places.first_key(), "DisplayName").is_some();
    let listed = words(&places.key(), "DisplayVersion");
    if here && (first || listed.is_some_and(|v| v != VERSION)) && list(&places).is_ok() && first {
        drop_first_installer(&places);
    }
    if here && !answers(&places) && answer_links(&places).is_ok() {
        refresh();
    }
}

fn same(a: &Path, b: &Path) -> bool {
    let plain = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf()).display().to_string().to_lowercase();
    plain(a) == plain(b)
}

fn close_running(exe: &Path) {
    let Ok(all) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else { return };
    let mut entry = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
    let mut more = unsafe { Process32FirstW(all, &mut entry) }.is_ok();
    while more {
        if entry.th32ProcessID != std::process::id() {
            close_if(entry.th32ProcessID, exe);
        }
        more = unsafe { Process32NextW(all, &mut entry) }.is_ok();
    }
    let _ = unsafe { CloseHandle(all) };
}

fn close_if(process: u32, exe: &Path) {
    let rights = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE | PROCESS_SYNCHRONIZE;
    let Ok(handle) = (unsafe { OpenProcess(rights, false, process) }) else { return };
    let mut room = [0u16; 1024];
    let mut size = room.len() as u32;
    let named = unsafe { QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(room.as_mut_ptr()), &mut size) }.is_ok();
    if named && same(&PathBuf::from(OsString::from_wide(&room[..size as usize])), exe) {
        let _ = unsafe { TerminateProcess(handle, 0) };
        unsafe { WaitForSingleObject(handle, 5000) };
    }
    let _ = unsafe { CloseHandle(handle) };
}

fn patiently(mut job: impl FnMut() -> std::io::Result<()>) -> std::io::Result<()> {
    let mut last = job();
    for _ in 0..20 {
        if last.is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(150));
        last = job();
    }
    last
}

fn gone(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Err(why) if why.kind() != std::io::ErrorKind::NotFound => Err(why),
        _ => Ok(()),
    }
}

fn put(source: &Path, places: &Places) -> std::io::Result<()> {
    std::fs::create_dir_all(&places.folder)?;
    let (target, next, old) = (places.exe(), places.folder.join("Vinyl.new.exe"), places.folder.join("Vinyl.old.exe"));
    std::fs::copy(source, &next)?;
    let _ = patiently(|| gone(&old));
    if target.exists() {
        patiently(|| std::fs::rename(&target, &old))?;
    }
    if let Err(why) = patiently(|| std::fs::rename(&next, &target)) {
        let _ = std::fs::rename(&old, &target);
        let _ = std::fs::remove_file(&next);
        return Err(why);
    }
    let _ = std::fs::remove_file(&old);
    Ok(())
}

fn link(at: &Path, exe: &Path) -> windows::core::Result<()> {
    let link: IShellLinkW = unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER) }?;
    unsafe {
        link.SetPath(&HSTRING::from(exe.as_os_str()))?;
        if let Some(folder) = exe.parent() {
            link.SetWorkingDirectory(&HSTRING::from(folder.as_os_str()))?;
        }
        link.SetDescription(&HSTRING::from("Vinyl"))?;
        let store: IPropertyStore = link.cast()?;
        store.SetValue(&NAMED, &PROPVARIANT::from("Eduardo2506.Vinyl"))?;
        store.Commit()?;
        link.cast::<IPersistFile>()?.Save(&HSTRING::from(at.as_os_str()), true)
    }
}

fn refresh() {
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
}

pub fn install(places: &Places, source: &Path, desktop: bool, step: impl Fn(f32)) -> Result<(), String> {
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    step(0.1);
    close_running(&places.exe());
    step(0.25);
    put(source, places).map_err(|e| e.to_string())?;
    step(0.7);
    for folder in [&places.programs, &places.desktop] {
        let _ = std::fs::create_dir_all(folder);
    }
    link(&places.programs.join(LINK), &places.exe()).map_err(|e| e.message().to_string())?;
    let shown = places.desktop.join(LINK);
    if desktop {
        link(&shown, &places.exe()).map_err(|e| e.message().to_string())?;
    } else {
        let _ = gone(&shown);
    }
    step(0.85);
    list(places)?;
    answer_links(places)?;
    drop_first_installer(places);
    refresh();
    step(1.0);
    Ok(())
}

pub fn remove(places: &Places, erase: bool, step: impl Fn(f32)) -> Result<(), String> {
    step(0.1);
    close_running(&places.exe());
    step(0.3);
    patiently(|| gone(&places.exe())).map_err(|e| e.to_string())?;
    for name in ["Vinyl.old.exe", "Vinyl.new.exe"] {
        let _ = gone(&places.folder.join(name));
    }
    step(0.55);
    for folder in [&places.programs, &places.desktop] {
        let _ = gone(&folder.join(LINK));
    }
    let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(places.key())) };
    stop_answering(places);
    drop_first_installer(places);
    let _ = std::fs::remove_dir(&places.folder);
    refresh();
    step(0.8);
    if erase {
        erase_data(places)?;
    }
    step(1.0);
    Ok(())
}

fn erase_data(places: &Places) -> Result<(), String> {
    let ours = places.data.file_name().is_some_and(|n| n == "Vinyl");
    if ours && places.data.is_dir() {
        patiently(|| std::fs::remove_dir_all(&places.data)).map_err(|e| e.to_string())?;
    }
    let _ = gone(&places.scraps.join("mcp-endpoint.json"));
    let _ = std::fs::remove_dir(&places.scraps);
    Ok(())
}

pub fn step_aside(quiet: bool) -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    if leaving_folder(&exe).is_some() {
        return false;
    }
    let folder = std::env::temp_dir().join(format!("{LEAVING}{}", std::process::id()));
    let copy = folder.join(EXE);
    std::fs::create_dir_all(&folder).and_then(|_| std::fs::copy(&exe, &copy)).and_then(|_| Command::new(&copy).arg(super::REMOVE).args(quiet.then_some(super::QUIET)).current_dir(std::env::temp_dir()).spawn()).is_ok()
}

fn leaving_folder(exe: &Path) -> Option<PathBuf> {
    let folder = exe.parent()?;
    let named = folder.file_name()?.to_str()?.starts_with(LEAVING);
    let temp = folder.parent().is_some_and(|p| same(p, &std::env::temp_dir()));
    (named && temp).then(|| folder.to_path_buf())
}

pub fn sweep_up() {
    let Some(folder) = std::env::current_exe().ok().and_then(|exe| leaving_folder(&exe)) else { return };
    if folder.as_os_str().encode_wide().any(|c| c == '"' as u16 || c == '%' as u16) {
        return;
    }
    let words = format!("/D /C \"ping -n 4 127.0.0.1 >nul & rmdir /S /Q \"{}\"\"", folder.display());
    let _ = Command::new("cmd").raw_arg(words).current_dir(std::env::temp_dir()).creation_flags(QUIET).spawn();
}

#[cfg(test)]
pub fn forget_shelf(places: &Places) {
    let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(places.shelf.as_str())) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installs_updates_and_leaves_nothing_behind() {
        let root = std::env::temp_dir().join(format!("vinyl-setup-test-{}", std::process::id()));
        let shelf = format!("Software\\VinylPrueba{}", std::process::id());
        let places = Places::under(&root, &shelf);
        std::fs::create_dir_all(&places.data).unwrap();
        std::fs::write(places.data.join("Library.json"), "{}").unwrap();
        let source = root.join("nuevo.exe");
        std::fs::write(&source, b"uno").unwrap();
        assert_eq!(places.present(), None);

        install(&places, &source, true, |_| {}).unwrap();
        assert_eq!(std::fs::read(places.exe()).unwrap(), b"uno");
        assert_eq!(places.present().as_deref(), Some(VERSION));
        assert!(places.has_desktop_link() && places.programs.join(LINK).exists());
        assert!(words(&places.key(), "UninstallString").unwrap().ends_with("Vinyl.exe\" --uninstall"));

        assert!(answers(&places));
        assert!(words(&format!("{}\\vinyl", places.classes), "URL Protocol").is_some());

        Key::make(&places.first_key()).unwrap().words("DisplayName", "Vinyl");
        std::fs::write(places.folder.join("unins000.exe"), b"x").unwrap();
        std::fs::write(&source, b"dos").unwrap();
        install(&places, &source, false, |_| {}).unwrap();
        assert_eq!(std::fs::read(places.exe()).unwrap(), b"dos");
        assert!(!places.has_desktop_link() && !places.folder.join("unins000.exe").exists());
        assert!(words(&places.first_key(), "DisplayName").is_none());

        remove(&places, false, |_| {}).unwrap();
        assert!(!places.folder.exists() && !places.programs.join(LINK).exists());
        assert!(places.present().is_none() && words(&places.key(), "DisplayName").is_none());
        assert!(places.data.join("Library.json").exists());
        assert!(!answers(&places) && words(&format!("{}\\vinyl", places.classes), "").is_none());

        install(&places, &source, true, |_| {}).unwrap();
        std::fs::write(places.folder.join("mia.txt"), b"x").unwrap();
        remove(&places, true, |_| {}).unwrap();
        assert!(places.folder.join("mia.txt").exists() && !places.exe().exists());
        assert!(!places.data.exists());
        forget_shelf(&places);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn only_our_own_temporary_folder_is_swept() {
        let temp = std::env::temp_dir();
        assert!(leaving_folder(&temp.join("vinyl-adios-7").join(EXE)).is_some());
        assert!(leaving_folder(&temp.join("otra").join(EXE)).is_none());
        assert!(leaving_folder(&temp.join("mas").join("vinyl-adios-7").join(EXE)).is_none());
    }
}
