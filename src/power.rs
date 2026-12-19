use crate::model::Shared;
use std::time::{Duration, Instant};
use tao::window::Window;
use wry::WebView;

pub fn handle(
    shared: &Shared,
    visible: &mut bool,
    window: &Window,
    view: &WebView,
    input: &str,
) -> bool {
    let mut m = shared.lock().unwrap();
    if let Some((restart, received, mut start)) = m.warning {
        let live = m
            .lesson_seen
            .is_some_and(|t| t.elapsed() < Duration::from_secs(5))
            && m.selected
                .as_ref()
                .is_some_and(|id| m.profile.trusted.contains_key(id));
        if !live
            || matches!(input, "power:cancel" | "win:close" | "tray:hide")
            || received.elapsed() > Duration::from_secs(45)
        {
            m.warning = None;
        } else {
            if !*visible {
                crate::preferences::lock(&mut m);
                window.set_minimized(false);
                window.set_visible(true);
                window.set_focus();
                *visible = true;
                let _ = view.evaluate_script(&format!("window.powerWarning({restart})"));
            }
            if input == "power:shown" && start.is_none() {
                start = Some(Instant::now());
                m.warning = Some((restart, received, start));
            }
            if let Some(t) = start {
                let remaining = 30u64.saturating_sub(t.elapsed().as_secs());
                if remaining > 0 {
                    if input == "poll" || input == "tray:tick" {
                        let _ = view.evaluate_script(&format!("window.powerTime({remaining})"));
                    }
                    return true;
                }
                m.warning = None;
                if execute(restart).is_err() {
                    m.notice = "Windows не приняла команду питания".into();
                }
            } else {
                return true;
            }
        }
    }
    if *visible {
        *visible = false;
        let _ = view.evaluate_script("window.powerDone()");
        return true;
    }
    false
}
fn execute(restart: bool) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;
    let mut dir = [0u16; 512];
    let n =
        unsafe { windows::Win32::System::SystemInformation::GetSystemDirectoryW(Some(&mut dir)) }
            as usize;
    if n == 0 || n >= dir.len() {
        return Err(std::io::Error::last_os_error());
    }
    let exe = std::path::PathBuf::from(String::from_utf16_lossy(&dir[..n])).join("shutdown.exe");
    let result = std::process::Command::new(exe)
        .args([if restart { "/r" } else { "/s" }, "/t", "0"])
        .creation_flags(0x08000000)
        .status()?;
    if !result.success() {
        return Err(std::io::Error::other("shutdown"));
    }
    Ok(())
}
