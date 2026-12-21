use super::*;
use anyhow::ensure;
use std::{fs, path::Path};
use tao::{event_loop::EventLoopProxy, window::Window};

impl Role {
    pub fn key(self) -> &'static str {
        match self {
            Self::Teacher => "teacher",
            Self::Student => "student",
        }
    }
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "teacher" => Some(Self::Teacher),
            "student" => Some(Self::Student),
            _ => None,
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Self::Teacher => "Дирижёр · Педагог",
            Self::Student => "Дирижёр · Ученик",
        }
    }
}
pub fn remembered(base: &Path) -> Result<Option<Role>> {
    let path = base.join("role.txt");
    if let Some(role) = Role::parse(fs::read_to_string(&path).unwrap_or_default().trim()) {
        return Ok(Some(role));
    }
    let exe = std::env::current_exe()?;
    let name = exe
        .file_stem()
        .and_then(|v| v.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if let Some(role) = Role::parse(&name)
        && (base.join(&name).join("profile-v1.dat").is_file()
            || std::env::args_os().nth(1).is_some_and(|s| s == "--updated"))
    {
        fs::write(path, role.key())?;
        return Ok(Some(role));
    }
    Ok(None)
}

pub struct Session {
    pub shared: model::Shared,
    pub tray: Option<tray::StudentTray>,
    _guard: fs::File,
}
impl Drop for Session {
    fn drop(&mut self) {
        if let Ok(mut model) = self.shared.lock() {
            model.retired = true;
            model.selected = None;
        }
    }
}
impl Session {
    pub fn open(
        base: &Path,
        role: Role,
        proxy: EventLoopProxy<String>,
        updated: bool,
    ) -> Result<Self> {
        let dir = base.join(role.key());
        fs::create_dir_all(&dir)?;
        let guard = fs::File::create(dir.join("app.lock"))?;
        let mut retries = if updated { 40 } else { 0 };
        while let Err(e) = guard.try_lock() {
            if retries == 0 {
                return Err(e).context("Это приложение уже открыто");
            }
            retries -= 1;
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let name = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Windows".into());
        let shared = Model::new(dir, role, name)?;
        let tray = if role == Role::Student {
            Some(tray::StudentTray::new(proxy)?)
        } else {
            None
        };
        let result = Self {
            shared,
            tray,
            _guard: guard,
        };
        {
            let mut m = result.shared.lock().unwrap();
            if m.profile.startup.is_some() {
                let enabled = preferences::enabled(role);
                if enabled
                    && m.profile.startup == Some(true)
                    && !std::env::args_os().any(|a| a == "--startup")
                {
                    let path = preferences::link_path(role)?;
                    if let Err(err) =
                        preferences::change_shortcut(&path, &std::env::current_exe()?, true)
                    {
                        eprintln!("Автозагрузка: {err}");
                    }
                }
                m.profile.startup = Some(enabled);
            }
        }
        net::start(result.shared.clone(), net::Network::default())?;
        if role == Role::Student {
            crate::lesson::start(result.shared.clone());
        }
        Ok(result)
    }
    pub fn begin(&self) {
        if self.tray.is_none() {
            updates::request(&self.shared, updates::Job::Startup);
        }
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Switch {
    role: String,
    startup: Option<bool>,
    #[serde(default)]
    current: String,
}
pub fn activate(
    base: &Path,
    active: &mut Option<Session>,
    proxy: EventLoopProxy<String>,
    request: Switch,
) -> Result<Role> {
    let role = Role::parse(&request.role).context("Выбери роль")?;
    let mut previous = active
        .as_ref()
        .map(|session| session.shared.lock().unwrap());
    if let Some(m) = previous.as_mut() {
        ensure!(m.role != role, "Роль уже выбрана");
        ensure!(
            !m.updates.changing && (m.role != Role::Student || m.updates.info.is_empty()),
            "Дождись завершения обновления"
        );
        if m.role == Role::Teacher {
            preferences::check(m, &request.current)?;
        } else {
            preferences::authorized(m)?;
        }
    }
    let next = Session::open(base, role, proxy, false)?;
    let path = base.join("role.txt");
    let temp = base.join("role.tmp");
    fs::write(&temp, role.key())?;
    if let Some(m) = previous.as_ref() {
        let exe = std::env::current_exe()?;
        let old_link = preferences::link_path(m.role)?;
        let new_link = preferences::link_path(role)?;
        let was_old = old_link.is_file();
        let was_new = new_link.is_file();
        let enabled = request.startup.unwrap_or(was_old);
        let change = (|| -> Result<()> {
            preferences::change_shortcut(&new_link, &exe, enabled)?;
            preferences::change_shortcut(&old_link, &exe, false)?;
            let mut n = next.shared.lock().unwrap();
            if n.profile.startup.is_some() || role == Role::Student {
                n.profile.startup = Some(enabled);
                n.profile.save(&n.dir)?;
            }
            fs::rename(&temp, &path)?;
            Ok(())
        })();
        if let Err(e) = change {
            let _ = preferences::change_shortcut(&old_link, &exe, was_old);
            let _ = preferences::change_shortcut(&new_link, &exe, was_new);
            return Err(e);
        }
    } else {
        fs::rename(&temp, &path)?;
    }
    if let Some(m) = previous.as_mut() {
        m.retired = true;
        m.selected = None;
    }
    drop(previous);
    *active = Some(next);
    active.as_ref().unwrap().begin();
    Ok(role)
}

pub fn fit(window: &Window, role: Role) {
    window.set_title(role.title());
}
