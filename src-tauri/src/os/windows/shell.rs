//! The Win32 half of `packaged.rs`: the AppsFolder, AppUserModelIDs and what is inside a frame
//! window. It decides nothing about what the values mean.

#![cfg(target_os = "windows")]

use super::packaged::{self, AppName, Frame, HostedApp, ShellApp, Win};
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::core::{BOOL, BSTR, HSTRING, PWSTR};
use windows::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, HWND, LPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::{
    CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, SHCreateItemFromParsingName,
    SHGetKnownFolderItem, KF_FLAG_DONT_VERIFY, SIGDN, SIGDN_NORMALDISPLAY,
    SIGDN_PARENTRELATIVEPARSING,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, GetClassNameW, GetWindowTextW, GetWindowThreadProcessId,
};

/// Answers from the shell, which does not rename an installed app while Orbiter runs. A miss is
/// not kept: an app can be installed in the meantime.
static NAMES: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());

/// COM on this thread until dropped. Drive reuses its worker threads, so every initialisation that
/// succeeded is undone, `S_FALSE` for an apartment the thread already had included; one refused for
/// the other apartment kind took nothing, and the shell works from either. Made before the
/// interfaces it serves, so it is dropped after them.
pub struct Com(bool);

impl Com {
    pub fn new() -> Self {
        Self(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

fn text(item: &IShellItem, form: SIGDN) -> Option<String> {
    unsafe {
        let raw = item.GetDisplayName(form).ok()?;
        let text = raw.to_string().ok();
        CoTaskMemFree(Some(raw.0 as *const c_void));
        text.filter(|text| !text.is_empty())
    }
}

/// Everything in `shell:AppsFolder`, with the ids it can be started by. The flag says whether the
/// folder was read to its end within `limit`.
pub fn apps_folder(limit: Duration) -> windows::core::Result<(Vec<ShellApp>, bool)> {
    let start = Instant::now();
    let _com = Com::new();
    let mut found = Vec::new();
    unsafe {
        let folder: IShellItem =
            SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DONT_VERIFY, None)?;
        let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        loop {
            let mut batch = [const { None::<IShellItem> }; 32];
            let mut got = 0u32;
            items.Next(&mut batch, Some(&mut got))?;
            for item in batch.into_iter().take(got as usize).flatten() {
                // Relative to this folder, an item's parsing name is its AppUserModelID.
                if let (Some(name), Some(app_user_model_id)) = (
                    text(&item, SIGDN_NORMALDISPLAY),
                    text(&item, SIGDN_PARENTRELATIVEPARSING),
                ) {
                    found.push(ShellApp {
                        name,
                        app_user_model_id,
                    });
                }
            }
            if got == 0 {
                return Ok((found, true));
            }
            if start.elapsed() >= limit {
                return Ok((found, false));
            }
        }
    }
}

/// The name the Start menu shows for an AppUserModelID, which is the name the launcher lists.
pub fn shown_name(app_user_model_id: &str) -> Option<String> {
    let known = NAMES
        .lock()
        .ok()
        .and_then(|names| names.get(app_user_model_id).cloned());
    if known.is_some() {
        return known;
    }
    let _com = Com::new();
    let path = HSTRING::from(packaged::launch_target(app_user_model_id));
    let item: IShellItem = unsafe { SHCreateItemFromParsingName(&path, None) }.ok()?;
    let name = text(&item, SIGDN_NORMALDISPLAY)?;
    if let Ok(mut names) = NAMES.lock() {
        names.insert(app_user_model_id.into(), name.clone());
    }
    Some(name)
}

/// `None` for a process that is not packaged, or would not say.
pub fn process_app_id(pid: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut id = [0u16; 260];
        let mut len = id.len() as u32;
        let status = GetApplicationUserModelId(process, &mut len, Some(PWSTR(id.as_mut_ptr())));
        let _ = CloseHandle(process);
        (status == ERROR_SUCCESS).then(|| until_nul(&id))
    }
    .filter(|id| !id.is_empty())
}

fn window_app_id(hwnd: HWND) -> Option<String> {
    let _com = Com::new();
    unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(hwnd).ok()?;
        let value = store.GetValue(&PKEY_AppUserModel_ID).ok()?;
        BSTR::try_from(&value).ok()
    }
    .map(|id| id.to_string())
    .filter(|id| !id.is_empty())
}

fn until_nul(wide: &[u16]) -> String {
    let len = wide.iter().position(|c| *c == 0).unwrap_or(wide.len());
    String::from_utf16_lossy(&wide[..len])
}

pub fn win(hwnd: HWND) -> Win {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    Win {
        window: hwnd.0 as u64,
        pid,
    }
}

pub fn class(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..len.max(0) as usize])
}

pub fn cloaked(hwnd: HWND) -> bool {
    let mut cloaked = 0u32;
    let read = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut c_void,
            size_of::<u32>() as u32,
        )
    };
    read.is_ok() && cloaked != 0
}

/// The app windows inside `frame`, which a frame host owns.
pub fn hosted(frame: Win) -> Vec<Win> {
    let mut children: Vec<HWND> = Vec::new();
    // Returns FALSE for "no children" too, so its result says nothing.
    let _ = unsafe {
        EnumChildWindows(
            Some(HWND(frame.window as *mut _)),
            Some(collect),
            LPARAM(&mut children as *mut Vec<HWND> as isize),
        )
    };
    packaged::hosted(frame, children.into_iter().map(|h| (win(h), class(h))))
}

/// For `EnumWindows` and `EnumChildWindows`, with `lparam` a `&mut Vec<HWND>` that outlives them.
pub unsafe extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> BOOL {
    (*(lparam.0 as *mut Vec<HWND>)).push(hwnd);
    BOOL(1)
}

pub fn frame(win: Win, image: &dyn Fn(u32) -> Option<String>) -> Frame {
    let hwnd = HWND(win.window as *mut _);
    let mut title = [0u16; 512];
    let len = unsafe { GetWindowTextW(hwnd, &mut title) };
    Frame {
        title: String::from_utf16_lossy(&title[..len.max(0) as usize]),
        app_user_model_id: window_app_id(hwnd),
        hosted: hosted(win)
            .into_iter()
            .map(|app| HostedApp {
                pid: app.pid,
                image: image(app.pid),
                app_user_model_id: process_app_id(app.pid),
            })
            .collect(),
    }
}

pub fn app_in(frame: &Frame) -> Option<AppName> {
    frame.app(&shown_name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::w;
    use windows::Win32::Foundation::S_OK;
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    use windows::Win32::System::Com::COINIT_MULTITHREADED;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, WS_EX_NOACTIVATE, WS_POPUP,
    };

    /// The real folder: every item can be asked for again by the id it was listed under.
    #[test]
    fn the_apps_folder_lists_names_and_ids_the_shell_takes_back() {
        let (apps, _) = apps_folder(Duration::from_secs(30)).unwrap();
        assert!(!apps.is_empty(), "the AppsFolder came back empty");
        let round_trip = apps
            .iter()
            .filter(|app| shown_name(&app.app_user_model_id).as_ref() == Some(&app.name))
            .count();
        assert_eq!(round_trip, apps.len(), "{apps:?}");
        assert!(shown_name("Orbiter.NoSuchApp_0000000000000!App").is_none());
    }

    /// Drive reuses its worker threads. A thread that only looked something up is left in no
    /// apartment, so the other kind can still be had on it; one the caller had stays the caller's.
    #[test]
    fn a_lookup_leaves_com_on_the_thread_as_it_found_it() {
        let look = || {
            let _ = apps_folder(Duration::from_secs(30));
            assert!(shown_name("Orbiter.NoSuchApp_0000000000000!App").is_none());
            assert_eq!(window_app_id(HWND(std::ptr::null_mut())), None);
        };
        std::thread::spawn(move || {
            look();
            assert_eq!(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }, S_OK);
            unsafe { CoUninitialize() };
            let caller = Com::new();
            assert!(caller.0);
            look();
            drop(caller);
            assert_eq!(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }, S_OK);
            unsafe { CoUninitialize() };
        })
        .join()
        .unwrap();
    }

    #[test]
    fn an_app_id_is_read_back_from_the_window_it_was_put_on() {
        let _com = Com::new();
        let hwnd = unsafe {
            CreateWindowExW(
                // `quiet`'s test is watching the foreground window at the same time.
                WS_EX_NOACTIVATE,
                w!("STATIC"),
                w!("orbiter app id test"),
                WS_POPUP,
                0,
                0,
                10,
                10,
                None,
                None,
                None,
                None,
            )
        }
        .expect("this check needs a desktop to put a window on");
        assert_eq!(window_app_id(hwnd), None);
        let store: IPropertyStore = unsafe { SHGetPropertyStoreForWindow(hwnd) }.unwrap();
        for id in ["Contoso.Calc_1!App", "Fabrikam.Notes_2!App"] {
            unsafe { store.SetValue(&PKEY_AppUserModel_ID, &PROPVARIANT::from(id)) }.unwrap();
            assert_eq!(window_app_id(hwnd).as_deref(), Some(id));
        }
        unsafe { store.SetValue(&PKEY_AppUserModel_ID, &PROPVARIANT::default()) }.unwrap();
        assert!(hosted(win(hwnd)).is_empty());
        assert_eq!(class(hwnd), "Static");
        // This test process has no package.
        assert_eq!(process_app_id(std::process::id()), None);
        let _ = unsafe { DestroyWindow(hwnd) };
    }
}
