use std::cell::RefCell;
use std::ffi::c_void;
use windows::core::{factory, Result, HSTRING};
use windows::ApplicationModel::DataTransfer::{DataRequestedEventArgs, DataTransferManager};
use windows::Foundation::TypedEventHandler;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::IDataTransferManagerInterop;

thread_local! {
    static ASKED: RefCell<Option<(DataTransferManager, i64)>> = const { RefCell::new(None) };
}

pub fn show(hwnd: *mut c_void, title: &str, words: &str) -> Result<()> {
    let hwnd = HWND(hwnd);
    let windows: IDataTransferManagerInterop = factory::<DataTransferManager, IDataTransferManagerInterop>()?;
    let manager: DataTransferManager = unsafe { windows.GetForWindow(hwnd) }?;
    let (title, words) = (HSTRING::from(title), HSTRING::from(words));
    let asked = manager.DataRequested(&TypedEventHandler::<DataTransferManager, DataRequestedEventArgs>::new(move |_, args| {
        let Some(args) = args.as_ref() else { return Ok(()) };
        let data = args.Request()?.Data()?;
        data.Properties()?.SetTitle(&title)?;
        data.SetText(&words)
    }))?;
    if let Some((before, token)) = ASKED.with(|kept| kept.borrow_mut().replace((manager, asked))) {
        let _ = before.RemoveDataRequested(token);
    }
    unsafe { windows.ShowShareUIForWindow(hwnd) }
}
