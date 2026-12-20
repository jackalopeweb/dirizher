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
            && GetWindowTextLengthW(hwnd) > 0
            && GetWindow(hwnd, GW_OWNER).is_null()
            && GetWindowLongW(hwnd, GWL_EXSTYLE) & WS_EX_TOOLWINDOW as i32 == 0
        {
            (*(ptr as *mut Vec<HWND>)).push(hwnd)
        }
    }
    1
}
pub fn visible() -> Vec<(HWND, u32, String)> {
    let mut handles: Vec<HWND> = vec![];
    unsafe {
        EnumWindows(Some(collect), &mut handles as *mut _ as isize);
    }
    handles
        .into_iter()
        .filter_map(|h| image(h).map(|(pid, path)| (h, pid, path)))
        .collect()
}
type View = (usize, i32, Instant);
type Current = std::sync::Arc<std::sync::Mutex<Option<View>>>;
fn cover_loop(shared: Shared, current: Current) {
    unsafe {
        let label: Vec<u16> = "Сайт недоступен на уроке\0".encode_utf16().collect();
        let panel = CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            windows_sys::w!("STATIC"),
            label.as_ptr(),
            WS_POPUP | 0x201,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null(),
        );
        if panel.is_null() {
            return;
        }
        let mut last = None;
        loop {
            let mut msg = std::mem::zeroed();
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&msg);
            }
            let view = *current.lock().unwrap();
            let m = shared.lock().unwrap();
            if m.retired {
                break;
            }
            let needed = active(&m) && m.site.as_ref().is_some_and(|host| m.lesson.covers(host));
            drop(m);
            let hwnd = GetForegroundWindow();
            let mut rect = std::mem::zeroed();
            let mut point = std::mem::zeroed();
            let area = view.and_then(|(id, offset, t)| {
                if !needed
                    || id != hwnd as usize
                    || t.elapsed() > Duration::from_secs(2)
                    || GetClientRect(hwnd, &mut rect) == 0
                    || windows_sys::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut point) == 0
                    || rect.bottom <= offset
                    || IsIconic(hwnd) != 0
                {
                    return None;
                }
                Some((point.x, point.y + offset, rect.right, rect.bottom - offset))
            });
            if last != area {
                if let Some((x, y, w, h)) = area {
                    SetWindowPos(
                        panel,
                        HWND_TOPMOST,
                        x,
                        y,
                        w,
                        h,
                        SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                } else {
                    ShowWindow(panel, SW_HIDE);
                }
                last = area;
            }
            thread::sleep(Duration::from_millis(50));
        }
        DestroyWindow(panel);
    }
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
            if !active(&m)
                || (m.lesson.apps.is_empty() && !m.lesson.policies.iter().any(|p| p.only_apps))
            {
                sent.clear();
                m.remaining.clear();
                continue;
            }
            m.lesson.clone()
        };
        let mut present = BTreeSet::new();
        let mut remaining = BTreeSet::new();
        for (hwnd, pid, path) in visible() {
            let Some(name) = path.rsplit('\\').next() else {
                continue;
            };
            if path.starts_with(&system)
                || (!crate::rules::app(name) && !crate::rules::browser(name))
            {
                continue;
            }
            if !targets.apps.contains(name) {
                if targets.minimize(name)
                    && unsafe {
                        IsIconic(hwnd) == 0
                            && GetWindowLongW(hwnd, GWL_STYLE) & WS_MINIMIZEBOX as i32 != 0
                    }
                {
                    let m = shared.lock().unwrap();
                    if active(&m)
                        && m.lesson.minimize(name)
                        && image(hwnd).is_some_and(|v| v.0 == pid)
                    {
                        unsafe {
                            ShowWindowAsync(hwnd, SW_SHOWMINNOACTIVE);
                        }
                    }
                }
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
fn inspect(ui: &IUIAutomation) -> Option<(String, View)> {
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
        let address_bar = bar.is_some();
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
        let bounds = doc.CurrentBoundingRectangle().ok()?;
        let mut origin = std::mem::zeroed();
        if windows_sys::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut origin) == 0 {
            return None;
        }
        let offset = (if address_bar {
            bounds.bottom
        } else {
            bounds.top
        } - origin.y)
            .max(0);
        let host = if address.contains("://") {
            site(&address)
        } else {
            site(&format!("https://{address}"))
        }?;
        Some((host, (hwnd as usize, offset, Instant::now())))
    }
}
pub fn start(shared: Shared) {
    let current = Current::default();
    let (c, m) = (current.clone(), shared.clone());
    thread::spawn(move || cover_loop(m, c));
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
                thread::sleep(Duration::from_millis(480));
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
                    m.site = host.as_ref().map(|x| x.0.clone());
                    *current.lock().unwrap() = host.map(|x| x.1);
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
