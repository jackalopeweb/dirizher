use crate::model::Model;
use anyhow::Result;
use std::sync::Arc;
use tao::event_loop::EventLoopProxy;
use tray_icon::{
    Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem},
};

pub struct StudentTray {
    tray: TrayIcon,
    status: MenuItem,
    previous: String,
}
impl StudentTray {
    pub fn new(proxy: EventLoopProxy<String>) -> Result<Self> {
        let status = MenuItem::new("Дирижёр · Ученик", false, None);
        let show = MenuItem::with_id("show", "Открыть Дирижёр", true, None);
        let settings = MenuItem::with_id("preferences", "Настройки…", true, None);
        let exit = MenuItem::with_id("exit", "Выйти…", true, None);
        let menu = Menu::with_items(&[
            &status,
            &PredefinedMenuItem::separator(),
            &show,
            &settings,
            &exit,
        ])?;
        let tray = TrayIconBuilder::new()
            .with_tooltip("Дирижёр · Ученик")
            .with_icon(Icon::from_resource(1, Some((32, 32)))?)
            .with_menu_on_left_click(false)
            .with_menu(Box::new(menu))
            .build()?;
        let click = proxy.clone();
        TrayIconEvent::set_event_handler(Some(move |event| {
            if matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) {
                let _ = click.send_event("tray:show".into());
            }
        }));
        MenuEvent::set_event_handler(Some(Arc::new(move |event| {
            let _ = proxy.send_event(format!("tray:{}", event.id.0));
        })));
        Ok(Self {
            tray,
            status,
            previous: String::new(),
        })
    }
    pub fn refresh(&mut self, model: &Model) {
        let text = match model.selected.as_ref() {
            Some(id) => {
                let p = model.peers.get(id);
                let name = p
                    .map(|p| p.name.as_str())
                    .or_else(|| model.profile.trusted.get(id).map(|s| s.as_str()))
                    .unwrap_or("Педагог");
                let state = if p.is_some_and(|p| p.online) {
                    "В сети"
                } else {
                    "Подключение"
                };
                format!("{state} · {name}")
            }
            None => "Педагог не выбран".into(),
        };
        if self.previous != text {
            self.status.set_text(&text);
            let _ = self
                .tray
                .set_tooltip(Some(format!("Дирижёр · Ученик\n{text}")));
            self.previous = text;
        }
    }
}
