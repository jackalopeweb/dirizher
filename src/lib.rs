mod choose;
mod dpapi;
#[cfg(target_env = "gnu")]
mod loader;
mod model;
mod net;
mod preferences;
mod spec;
mod store;
mod tasks;
#[cfg(test)]
mod tests;
mod tray;
mod updates;
mod wire;

use anyhow::{Context, Result};
use model::{Action, Model};
use serde::Serialize;
use std::path::PathBuf;
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::WindowBuilder,
};
use tao::{
    platform::windows::{IconExtWindows, WindowBuilderExtWindows},
    window::Icon,
};
use wry::{NewWindowResponse, WebContext, WebViewBuilder};

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Teacher,
    Student,
}

pub fn launch() {
    if let Err(e) = choose::choose().and_then(run) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
        let msg: Vec<u16> = format!("{e:#}\0").encode_utf16().collect();
        let title: Vec<u16> = "Дирижёр\0".encode_utf16().collect();
        // Both strings have a trailing NUL and remain alive for the dialog.
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                msg.as_ptr(),
                title.as_ptr(),
                MB_OK | MB_ICONERROR,
            );
        }
    }
}

fn run(role: Role) -> Result<()> {
    let updated = std::env::args_os().nth(1).is_some_and(|s| s == "--updated");
    if updated {
        std::thread::sleep(std::time::Duration::from_millis(650));
    }
    let (subdir, title, w, h) = match role {
        Role::Teacher => ("teacher", "Дирижёр · Педагог", 1030., 700.),
        Role::Student => ("student", "Дирижёр · Ученик", 560., 660.),
    };
    let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA").context("Нет папки LocalAppData")?)
        .join("Dirizher")
        .join(subdir);
    std::fs::create_dir_all(&dir)?;
    let guard = std::fs::File::create(dir.join("app.lock"))?;
    let mut retries = if updated { 40 } else { 0 };
    while let Err(e) = guard.try_lock() {
        if retries == 0 {
            return Err(e).context("Это приложение уже открыто");
        }
        retries -= 1;
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let name = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Windows".into());
    #[cfg(target_env = "gnu")]
    loader::prepare(&dir)?;
    let shared = Model::new(dir.clone(), role, name)?;
    let configured = {
        let mut m = shared.lock().unwrap();
        if m.profile.startup.is_some() {
            m.profile.startup = Some(preferences::enabled(role));
            true
        } else {
            false
        }
    };
    let startup = std::env::args_os().nth(1).is_some_and(|s| s == "--startup");
    let in_tray = role == Role::Student && configured && (startup || updated);
    net::start(shared.clone(), net::Network::default())?;
    if role == Role::Teacher {
        updates::request(&shared, updates::Job::Startup);
    }

    let events = EventLoopBuilder::<String>::with_user_event().build();
    let window = WindowBuilder::new()
        .with_title(title)
        .with_decorations(false)
        .with_undecorated_shadow(true)
        .with_visible(!in_tray)
        .with_window_icon(Icon::from_resource(1, None).ok())
        .with_taskbar_icon(Icon::from_resource(1, None).ok())
        .with_min_inner_size(LogicalSize::new(410., 470.))
        .with_inner_size(LogicalSize::new(w, h))
        .build(&events)?;
    let html = include_str!("../ui/index.html")
        .replace("/*theme*/", include_str!("../ui/style.css"))
        .replace("/*app*/", include_str!("../ui/app.js"));
    let proxy = events.create_proxy();
    let mut tray = if role == Role::Student {
        let icon =
            tray::StudentTray::new(proxy.clone()).context("Не удалось создать значок в трее")?;
        let timer = proxy.clone();
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(std::time::Duration::from_secs(2));
                if timer.send_event("tray:tick".into()).is_err() {
                    break;
                }
            }
        });
        Some(icon)
    } else {
        None
    };
    let mut context = WebContext::new(Some(dir.join("view")));
    let first_page = std::cell::Cell::new(true);
    let view = WebViewBuilder::new_with_web_context(&mut context)
        .with_html(html)
        .with_devtools(false)
        // NavigateToString reports the initial inline document as a data URL.
        // No subsequent navigation, dropped document or external page is allowed.
        .with_navigation_handler(move |_| first_page.replace(false))
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_ipc_handler(move |req| {
            if req.body().len() < 1024 {
                let _ = proxy.send_event(req.into_body());
            }
        })
        .build(&window)
        .context(
            "Не удалось открыть интерфейс. Проверь наличие Microsoft Edge WebView2 Runtime.",
        )?;
    let mut last = String::new();
    events.run(move |event, _, control| {
        let _keep_alive = (&window, &guard, &context);
        *control = ControlFlow::Wait;
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                if tray.is_some() {
                    window.set_visible(false);
                    let _ = view.evaluate_script("window.clearPrivateFields?.()");
                } else {
                    *control = ControlFlow::Exit;
                }
            }
            Event::UserEvent(input) => {
                match input.as_str() {
                    "win:drag" => {
                        let _ = window.drag_window();
                        return;
                    }
                    "win:max" => {
                        window.set_maximized(!window.is_maximized());
                        return;
                    }
                    "win:min" => {
                        window.set_minimized(true);
                        return;
                    }
                    "win:close" => {
                        if tray.is_some() {
                            window.set_visible(false);
                            let _ = view.evaluate_script("window.clearPrivateFields?.()");
                        } else {
                            *control = ControlFlow::Exit;
                        }
                        return;
                    }
                    _ => {}
                }
                if let Some(tray) = tray.as_mut() {
                    tray.refresh(&shared.lock().unwrap());
                    if input == "tray:tick" {
                        return;
                    }
                    if matches!(
                        input.as_str(),
                        "tray:show" | "tray:preferences" | "tray:exit"
                    ) {
                        window.set_minimized(false);
                        window.set_visible(true);
                        window.set_focus();
                        last.clear();
                    }
                    if input == "tray:hide" {
                        window.set_visible(false);
                        let _ = view.evaluate_script("window.clearPrivateFields?.()");
                        return;
                    }
                }
                match input.as_str() {
                    "updates:check" => updates::request(&shared, updates::Job::Check),
                    "updates:teacher" => updates::request(&shared, updates::Job::Teacher),
                    "updates:class" => updates::request(&shared, updates::Job::Class),
                    "updates:stop" => updates::request(&shared, updates::Job::Stop),
                    _ => {}
                }
                let mut m = shared.lock().unwrap();
                let mut response = None;
                if let Some(raw) = input.strip_prefix("prefs:") {
                    let result = serde_json::from_str::<preferences::Request>(raw)
                        .context("Неверные настройки")
                        .and_then(|req| preferences::apply(&mut m, req));
                    match result {
                        Ok(preferences::Outcome::Exit) => {
                            *control = ControlFlow::Exit;
                            return;
                        }
                        Ok(_) => response = Some(String::new()),
                        Err(e) => response = Some(e.to_string()),
                    }
                }
                if input == "ready" {
                    last.clear();
                } else if input != "poll"
                    && let Ok(action) = serde_json::from_str::<Action>(&input)
                    && let Err(e) = m.apply(action)
                {
                    m.notice = e.to_string();
                }
                let data = m.snapshot();
                drop(m);
                if last != data {
                    let _ = view.evaluate_script(&format!("window.paint({data})"));
                    last = data;
                }
                if let Some(error) = response {
                    let _ = view.evaluate_script(&format!(
                        "window.preferenceResult({})",
                        serde_json::json!(error)
                    ));
                }
                if matches!(input.as_str(), "tray:preferences" | "tray:exit") {
                    let _ = view.evaluate_script(&format!(
                        "window.menuAction({})",
                        serde_json::json!(&input[5..])
                    ));
                }
            }
            _ => {}
        }
    })
}
