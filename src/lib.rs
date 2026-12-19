mod attention;
mod choose;
mod dpapi;
mod lesson;
#[cfg(target_env = "gnu")]
mod loader;
mod model;
mod net;
mod power;
mod preferences;
mod rules;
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
    if let Err(e) = run() {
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

fn run() -> Result<()> {
    let updated = std::env::args_os().nth(1).is_some_and(|s| s == "--updated");
    if updated {
        std::thread::sleep(std::time::Duration::from_millis(650));
    }
    let base = PathBuf::from(std::env::var_os("LOCALAPPDATA").context("Нет LocalAppData")?)
        .join("Dirizher");
    std::fs::create_dir_all(&base)?;
    #[cfg(target_env = "gnu")]
    loader::prepare(&base)?;
    let role = choose::remembered(&base)?;
    let events = EventLoopBuilder::<String>::with_user_event().build();
    let sender = events.create_proxy();
    let mut active = role
        .map(|r| choose::Session::open(&base, r, sender.clone(), updated))
        .transpose()?;
    if let Some(session) = &active {
        session.begin();
    }
    let configured = active
        .as_ref()
        .is_some_and(|s| s.shared.lock().unwrap().profile.startup.is_some());
    let in_tray = role == Some(Role::Student)
        && configured
        && (updated || std::env::args_os().nth(1).is_some_and(|s| s == "--startup"));
    let title = role.map_or("Дирижёр", Role::title);
    let (w, h) = match role {
        Some(Role::Teacher) => (1030., 700.),
        Some(Role::Student) => (560., 660.),
        None => (900., 610.),
    };
    let window = WindowBuilder::new()
        .with_title(title)
        .with_decorations(false)
        .with_transparent(true)
        .with_undecorated_shadow(false)
        .with_visible(!in_tray)
        .with_window_icon(Icon::from_resource(1, None).ok())
        .with_taskbar_icon(Icon::from_resource(1, None).ok())
        .with_min_inner_size(LogicalSize::new(410., 470.))
        .with_inner_size(LogicalSize::new(w, h))
        .build(&events)?;
    let html = include_str!("../ui/index.html")
        .replace("/*theme*/", include_str!("../ui/style.css"))
        .replace(
            "/*app*/",
            concat!(
                include_str!("../ui/glow.js"),
                "\n",
                include_str!("../ui/app.js")
            ),
        );
    let proxy = events.create_proxy();
    choose::corners(&window);
    let mut bounds = (
        window.outer_size(),
        window.is_maximized(),
        window.scale_factor(),
    );
    let timer = proxy.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(std::time::Duration::from_secs(2));
            if timer.send_event("tray:tick".into()).is_err() {
                break;
            }
        }
    });
    let mut context = WebContext::new(Some(base.join("ui-v41")));
    let first_page = std::cell::Cell::new(true);
    let view = WebViewBuilder::new_with_web_context(&mut context)
        .with_transparent(true)
        .with_html(html)
        .with_devtools(false)
        // NavigateToString reports the initial inline document as a data URL.
        // No subsequent navigation, dropped document or external page is allowed.
        .with_navigation_handler(move |_| first_page.replace(false))
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_ipc_handler(move |req| {
            if req.body().len() < 16384 {
                let _ = proxy.send_event(req.into_body());
            }
        })
        .build(&window)
        .context(
            "Не удалось открыть интерфейс. Проверь наличие Microsoft Edge WebView2 Runtime.",
        )?;
    let mut warning_visible = false;
    let mut last = String::new();
    let mut screens = Vec::new();
    events.run(move |event, target, control| {
        let _keep_alive = (&window, &context);
        *control = ControlFlow::Wait;
        match event {
            Event::WindowEvent { window_id, .. } if window_id != window.id() => {}
            Event::WindowEvent {
                event: WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. },
                ..
            } => {
                let now = (
                    window.outer_size(),
                    window.is_maximized(),
                    window.scale_factor(),
                );
                if now != bounds {
                    if bounds.1 != now.1 {
                        let _ = view.evaluate_script(&format!(
                            "document.documentElement.classList.toggle('maximized',{})",
                            now.1
                        ));
                    }
                    bounds = now;
                    choose::corners(&window);
                }
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                if warning_visible {
                    if let Some(s) = &active {
                        s.shared.lock().unwrap().warning = None;
                    }
                } else if active.as_ref().is_some_and(|s| s.tray.is_some()) {
                    window.set_visible(false);
                    let _ = view.evaluate_script("window.lockSettings?.()");
                } else {
                    *control = ControlFlow::Exit;
                }
            }
            Event::UserEvent(input) => {
                if let Some(session) = active.as_ref().filter(|s| s.tray.is_some()) {
                    if power::handle(
                        &session.shared,
                        &mut warning_visible,
                        &window,
                        &view,
                        &input,
                    ) {
                        return;
                    }
                    let was = !screens.is_empty();
                    if input == "poll" || input == "tray:tick" || input.starts_with("release:") {
                        attention::refresh(
                            &mut screens,
                            &session.shared,
                            target,
                            &sender,
                            &mut context,
                            &input,
                        );
                        if !was && !screens.is_empty() {
                            preferences::lock(&mut session.shared.lock().unwrap());
                            let _ = view.evaluate_script("window.lockSettings()");
                        }
                    }
                    if !screens.is_empty() || input.starts_with("release:") {
                        return;
                    }
                }
                if let Some(edge) = input.strip_prefix("resize:") {
                    use tao::window::ResizeDirection::*;
                    let dir = match edge {
                        "n" => North,
                        "s" => South,
                        "e" => East,
                        "w" => West,
                        "ne" => NorthEast,
                        "nw" => NorthWest,
                        "se" => SouthEast,
                        "sw" => SouthWest,
                        _ => return,
                    };
                    if !window.is_maximized() {
                        let _ = window.drag_resize_window(dir);
                    }
                    return;
                }
                match input.as_str() {
                    "credit" => {
                        unsafe {
                            windows::Win32::UI::Shell::ShellExecuteW(
                                None,
                                windows::core::w!("open"),
                                windows::core::w!("https://jackalope-design.ru/"),
                                None,
                                None,
                                windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
                            );
                        }
                        return;
                    }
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
                        if active.as_ref().is_some_and(|s| s.tray.is_some()) {
                            window.set_visible(false);
                            let _ = view.evaluate_script("window.lockSettings?.()");
                        } else {
                            *control = ControlFlow::Exit;
                        }
                        return;
                    }
                    _ => {}
                }
                if let Some(raw) = input.strip_prefix("choose:") {
                    match serde_json::from_str(raw)
                        .context("Неверная роль")
                        .and_then(|req| choose::activate(&base, &mut active, sender.clone(), req))
                    {
                        Ok(_) => {
                            last = active.as_ref().unwrap().shared.lock().unwrap().snapshot();
                            let _ = view.evaluate_script(&format!("window.roleReady({last})"));
                        }
                        Err(e) => {
                            let _ = view.evaluate_script(&format!(
                                "window.roleError({})",
                                serde_json::json!(e.to_string())
                            ));
                        }
                    }
                    return;
                }
                let Some(session) = active.as_mut() else {
                    if input == "ready" {
                        let _ = view.evaluate_script("window.showPicker()");
                    }
                    return;
                };
                let shared = &session.shared;
                if input == "role:fit" {
                    choose::fit(&window, shared.lock().unwrap().role);
                    return;
                }
                if let Some(tray) = session.tray.as_mut() {
                    tray.refresh(&shared.lock().unwrap());
                    if input == "tray:tick" {
                        return;
                    }
                    if matches!(input.as_str(), "tray:show" | "tray:preferences") {
                        window.set_minimized(false);
                        window.set_visible(true);
                        window.set_focus();
                        last.clear();
                    }
                    if input == "tray:hide" {
                        window.set_visible(false);
                        let _ = view.evaluate_script("window.lockSettings?.()");
                        return;
                    }
                }
                match input.as_str() {
                    "updates:check" => updates::request(shared, updates::Job::Check),
                    "updates:teacher" => updates::request(shared, updates::Job::Teacher),
                    "updates:class" => updates::request(shared, updates::Job::Class),
                    "updates:stop" => updates::request(shared, updates::Job::Stop),
                    _ => {}
                }
                let mut m = shared.lock().unwrap();
                if input == "lock" {
                    preferences::lock(&mut m);
                    return;
                }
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
                if matches!(input.as_str(), "tray:preferences") {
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
