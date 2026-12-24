use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use windows::core::{IInspectable, Result, HSTRING};
use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::TypedEventHandler;
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};

const NAMED: &str = "Eduardo2506.Vinyl";
const TAG: &str = "update";

static SHOWN: Mutex<Option<ToastNotification>> = Mutex::new(None);
static CLICKED: AtomicBool = AtomicBool::new(false);

fn plain(words: &str) -> String {
    words.chars().filter(|c| !c.is_control()).collect::<String>().replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn post(title: &str, message: &str, clicked: impl Fn() + Send + 'static) -> Result<()> {
    let page = XmlDocument::new()?;
    page.LoadXml(&HSTRING::from(format!(
        "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual></toast>",
        plain(title),
        plain(message)
    )))?;
    let toast = ToastNotification::CreateToastNotification(&page)?;
    toast.SetTag(&HSTRING::from(TAG))?;
    toast.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(move |_, _| {
        CLICKED.store(true, Ordering::SeqCst);
        clicked();
        Ok(())
    }))?;
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(NAMED))?.Show(&toast)?;
    if let Ok(mut shown) = SHOWN.lock() {
        *shown = Some(toast);
    }
    Ok(())
}

pub fn show(title: String, message: String, clicked: impl Fn() + Send + 'static) {
    std::thread::spawn(move || {
        if let Err(why) = post(&title, &message, clicked) {
            crate::diag::log(&format!("[notice] {why}"));
        }
    });
}

pub fn was_clicked() -> bool {
    CLICKED.swap(false, Ordering::SeqCst)
}

pub fn looking_elsewhere() -> bool {
    let mut owner = 0;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut owner)) };
    owner != std::process::id()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn odd_words_keep_the_page_valid() {
        let page = XmlDocument::new().unwrap();
        let words = plain("a < b & \"c\" > d\u{1}\n");
        assert_eq!(words, "a &lt; b &amp; \"c\" &gt; d");
        page.LoadXml(&HSTRING::from(format!("<text>{words}</text>"))).unwrap();
    }

    #[test]
    #[ignore]
    fn windows_takes_the_notice() {
        post("Prueba de Vinyl", "Este aviso se quita solo.", || {}).unwrap();
        std::thread::sleep(std::time::Duration::from_secs(4));
        let named = HSTRING::from(NAMED);
        let history = ToastNotificationManager::History().unwrap();
        let kept = history.GetHistoryWithId(&named).unwrap().Size().unwrap();
        let setting = ToastNotificationManager::CreateToastNotifierWithId(&named).unwrap().Setting().unwrap();
        println!("avisos guardados: {kept}, permiso: {}", setting.0);
        history.ClearWithId(&named).unwrap();
        assert!(kept >= 1);
    }
}
