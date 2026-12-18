use super::*;
use std::time::Instant;
use tao::{
    event_loop::{EventLoopProxy, EventLoopWindowTarget},
    window::{Fullscreen, Window},
};
use wry::WebView;

pub struct Screen {
    view: WebView,
    _window: Window,
}
pub fn refresh(
    screens: &mut Vec<Screen>,
    shared: &model::Shared,
    target: &EventLoopWindowTarget<String>,
    proxy: &EventLoopProxy<String>,
    context: &mut WebContext,
    input: &str,
) {
    let mut m = shared.lock().unwrap();
    if let Some(pin) = input.strip_prefix("release:")
        && !screens.is_empty()
    {
        match preferences::check(&mut m, pin) {
            Ok(()) => m.attention = None,
            Err(e) => {
                for screen in screens.iter() {
                    let _ = screen.view.evaluate_script(&format!(
                        "window.failed({})",
                        serde_json::json!(e.to_string())
                    ));
                }
            }
        }
    }
    if !m.attention.is_some_and(|t| t > Instant::now()) || m.profile.trusted.is_empty() {
        m.attention = None;
        m.displaying = false;
        drop(m);
        screens.clear();
        return;
    }
    drop(m);
    let monitors: Vec<_> = target.available_monitors().collect();
    if screens.len() == monitors.len() {
        return;
    }
    screens.clear();
    for monitor in monitors {
        let result = (|| -> Result<Screen> {
            let window = WindowBuilder::new()
                .with_title("Дирижёр · Внимание на экран")
                .with_decorations(false)
                .with_fullscreen(Some(Fullscreen::Borderless(Some(monitor))))
                .with_always_on_top(true)
                .build(target)?;
            let send = proxy.clone();
            let first = std::cell::Cell::new(true);
            let view = WebViewBuilder::new_with_web_context(context)
                .with_html(
                    include_str!("../ui/attention.html")
                        .replace("/*glow*/", include_str!("../ui/glow.js")),
                )
                .with_devtools(false)
                .with_navigation_handler(move |_| first.replace(false))
                .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
                .with_ipc_handler(move |req| {
                    if req.body().len() <= 10 {
                        let _ = send.send_event(format!("release:{}", req.body()));
                    }
                })
                .build(&window)?;
            Ok(Screen {
                view,
                _window: window,
            })
        })();
        match result {
            Ok(screen) => screens.push(screen),
            Err(_) => {
                screens.clear();
                let mut m = shared.lock().unwrap();
                m.attention = None;
                m.displaying = false;
                m.notice = "Не удалось показать заставку".into();
                return;
            }
        }
    }
    shared.lock().unwrap().displaying = !screens.is_empty();
}
