use crate::model::{Model, Shared};
use std::{
    collections::{BTreeMap, BTreeSet},
    thread,
    time::{Duration, Instant},
};
use windows::Win32::{System::Com::*, UI::Accessibility::*};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HWND},
    System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    },
    UI::WindowsAndMessaging::*,
};

fn active(m: &Model) -> bool {
    !m.retired
        && m.selected.as_ref().is_some_and(|id| {
            m.profile.trusted.contains_key(id) && m.peers.get(id).is_some_and(|p| p.online)
        })
        && m.lesson_seen
            .is_some_and(|t| t.elapsed() < Duration::from_secs(6))
}
fn image(hwnd: HWND) -> Option<(u32, String)> {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == std::process::id() || pid == 0 {
            return None;
        }
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut buf = [0u16; 2048];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(handle);
        (ok != 0).then(|| {
            (
                pid,
                String::from_utf16_lossy(&buf[..len as usize]).to_lowercase(),
            )
        })
    }
}
unsafe extern "system" fn collect(hwnd: HWND, ptr: isize) -> i32 {
    unsafe {
        if IsWindowVisible(hwnd) != 0
            && GetWindow(hwnd, GW_OWNER).is_null()
            && GetWindowLongW(hwnd, GWL_EXSTYLE) & WS_EX_TOOLWINDOW as i32 == 0
        {
            (*(ptr as *mut Vec<HWND>)).push(hwnd)
        }
    }
    1
}
fn windows_loop(shared: Shared) {
    let system = std::env::var("WINDIR")
        .unwrap_or_else(|_| "C:\\Windows".into())
        .to_lowercase()
        + "\\";
    let mut sent = BTreeMap::new();
    loop {
        thread::sleep(Duration::from_millis(450));
        let targets = {
            let mut m = shared.lock().unwrap();
            if m.retired {
                return;
            }
            if !active(&m) || m.lesson.apps.is_empty() {
                sent.clear();
                m.remaining.clear();
                continue;
            }
            m.lesson.apps.clone()
        };
        let mut handles: Vec<HWND> = vec![];
        unsafe {
            EnumWindows(Some(collect), &mut handles as *mut _ as isize);
        }
        let mut present = BTreeSet::new();
        let mut remaining = BTreeSet::new();
        for hwnd in handles {
            let Some((pid, path)) = image(hwnd) else {
                continue;
            };
            let Some(name) = path.rsplit('\\').next() else {
                continue;
            };
            if !targets.contains(name) || path.starts_with(&system) || !crate::rules::app(name) {
                continue;
            }
            let key = (pid, hwnd as usize, name.to_owned());
            present.insert(key.clone());
            let first = sent.entry(key).or_insert_with(|| {
                let m = shared.lock().unwrap();
                if active(&m)
                    && m.lesson.apps.contains(name)
                    && image(hwnd).is_some_and(|v| v.0 == pid)
                {
                    // Only request a normal close once per window. Never dismiss a save prompt.
                    unsafe {
                        PostMessageW(hwnd, WM_CLOSE, 0, 0);
                    }
                }
                Instant::now()
            });
            if first.elapsed() > Duration::from_secs(2) {
                remaining.insert(name.to_owned());
            }
        }
        sent.retain(|key, _| present.contains(key));
        shared.lock().unwrap().remaining = remaining.into_iter().collect();
    }
}
fn site(raw: &str) -> Option<String> {
    let url = url::Url::parse(raw).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let host = url
        .domain()?
        .trim_end_matches('.')
        .trim_start_matches("www.");
    if (matches!(
        host,
        "yandex.ru" | "yandex.com" | "ya.ru" | "yandex.kz" | "yandex.by"
    ) && (url.path() == "/games" || url.path().starts_with("/games/")))
        || matches!(
            host,
            "games.yandex.ru" | "yandexgames.com" | "games.yandex.com"
        )
    {
        return Some("yandex.ru/games".into());
    }
    crate::rules::domain(host).then(|| host.into())
}
fn inspect(ui: &IUIAutomation) -> Option<String> {
    unsafe {
        let hwnd = GetForegroundWindow();
        let (_, path) = image(hwnd)?;
        if !matches!(
            path.rsplit('\\').next()?,
            "chrome.exe"
                | "msedge.exe"
                | "browser.exe"
                | "firefox.exe"
                | "brave.exe"
                | "opera.exe"
                | "vivaldi.exe"
        ) {
            return None;
        }
        let root = ui
            .ElementFromHandle(windows::Win32::Foundation::HWND(hwnd))
            .ok()?;
        // Chromium may omit the document provider. Read only the unfocused
        // browser address bar, never user input fields embedded in a page.
        let condition = ui
            .CreatePropertyCondition(
                UIA_ClassNamePropertyId,
                &windows::core::BSTR::from("OmniboxViewViews").into(),
            )
            .ok()?;
        let bar = root.FindFirst(TreeScope_Descendants, &condition).ok();
        let doc = if let Some(bar) = bar {
            if bar.CurrentHasKeyboardFocus().ok()?.as_bool()
                || bar.CurrentControlType().ok()? != UIA_EditControlTypeId
            {
                return None;
            }
            bar
        } else {
            let filter = ui
                .CreatePropertyCondition(
                    UIA_ControlTypePropertyId,
                    &UIA_DocumentControlTypeId.0.into(),
                )
                .ok()?;
            root.FindFirst(TreeScope_Descendants, &filter).ok()?
        };
        if doc.CurrentIsOffscreen().ok()?.as_bool() {
            return None;
        }
        let value: IUIAutomationValuePattern = doc.GetCurrentPatternAs(UIA_ValuePatternId).ok()?;
        let address = value.CurrentValue().ok()?.to_string();
        if hwnd != GetForegroundWindow() || address.contains(char::is_whitespace) {
            return None;
        }
        if address.contains("://") {
            site(&address)
        } else {
            site(&format!("https://{address}"))
        }
    }
}
pub fn start(shared: Shared) {
    let app = shared.clone();
    thread::spawn(move || windows_loop(app));
    thread::spawn(move || unsafe {
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
            return;
        }
        if let Ok(ui) =
            CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
        {
            loop {
                thread::sleep(Duration::from_millis(950));
                {
                    let mut m = shared.lock().unwrap();
                    if m.retired {
                        break;
                    }
                    if !active(&m) {
                        m.site = None;
                        continue;
                    }
                }
                let host = inspect(&ui);
                let mut m = shared.lock().unwrap();
                if active(&m) {
                    m.site = host
                }
            }
        }
        CoUninitialize();
    });
}
#[test]
fn sites_only() {
    assert_eq!(
        site("https://yandex.ru/games/app/123?name=private").as_deref(),
        Some("yandex.ru/games")
    );
    assert_eq!(
        site("https://www.yandex.ru/search/?text=private").as_deref(),
        Some("yandex.ru")
    );
    assert!(site("file:///C:/test").is_none());
    assert!(site("https://127.0.0.1/").is_none());
}
