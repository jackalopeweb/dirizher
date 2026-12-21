use crate::{Role, model::Model};
use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use subtle::ConstantTimeEq;
use windows::{
    Win32::{
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
            CoUninitialize, IPersistFile, STGM_READ,
        },
        UI::Shell::{IShellLinkW, ShellLink},
    },
    core::{HSTRING, Interface},
};

#[derive(Default)]
pub struct Attempts {
    errors: u8,
    unlocked_until: Option<Instant>,
    blocked_until: Option<Instant>,
}

fn valid_pin(pin: &str) -> bool {
    (6..=10).contains(&pin.len()) && pin.bytes().all(|n| n.is_ascii_digit())
}
fn derive(pin: &str, salt: &[u8]) -> Result<[u8; 32]> {
    let mut hash = [0; 32];
    argon2::Argon2::default()
        .hash_password_into(pin.as_bytes(), salt, &mut hash)
        .map_err(|_| anyhow::anyhow!("Не получилось проверить PIN"))?;
    Ok(hash)
}
fn verifier(pin: &str) -> Result<String> {
    ensure!(valid_pin(pin), "Нужно от 6 до 10 цифр");
    let mut salt = [0u8; 16];
    getrandom::fill(&mut salt)
        .map_err(|_| anyhow::anyhow!("Недоступен генератор случайных чисел"))?;
    let hash = derive(pin, &salt)?;
    Ok(hex::encode([salt.as_slice(), &hash].concat()))
}
fn decode(value: &str) -> Result<[u8; 48]> {
    let mut bytes = [0u8; 48];
    hex::decode_to_slice(value, &mut bytes).context("Неверный формат проверки PIN")?;
    Ok(bytes)
}
pub fn sync_pin(model: &mut Model, value: &str) -> Result<()> {
    ensure!(
        model.role == Role::Student && !model.profile.trusted.is_empty(),
        "Нет привязки"
    );
    if model.profile.pin_verifier.as_deref() == Some(value) {
        return Ok(());
    }
    decode(value)?;
    let mut next = model.profile.clone();
    next.pin_verifier = Some(value.into());
    next.save(&model.dir)?;
    model.profile = next;
    lock(model);
    model.attempts = Attempts::default();
    Ok(())
}
pub fn check(model: &mut Model, pin: &str) -> Result<()> {
    let Some(value) = model.pin() else {
        bail!("PIN ещё не задан");
    };
    let bytes = decode(value)?;
    let attempts = &mut model.attempts;
    if let Some(deadline) = attempts.blocked_until
        && deadline > Instant::now()
    {
        bail!(
            "Попробуй через {} с",
            (deadline - Instant::now()).as_secs() + 1
        );
    }
    if valid_pin(pin) && bool::from(derive(pin, &bytes[..16])?.ct_eq(&bytes[16..])) {
        *attempts = Attempts::default();
        return Ok(());
    }
    attempts.errors += 1;
    if attempts.errors >= 5 {
        attempts.errors = 0;
        attempts.blocked_until = Some(Instant::now() + Duration::from_secs(30));
        bail!("Пять ошибок. Следующая попытка через 30 с");
    }
    bail!("Неверный PIN")
}

pub fn link_path(role: Role) -> Result<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("APPDATA").context("Не найдена папка пользователя")?)
        .join(r"Microsoft\Windows\Start Menu\Programs\Startup");
    let file = if role == Role::Teacher {
        "Дирижёр — Педагог.lnk"
    } else {
        "Дирижёр — Ученик.lnk"
    };
    Ok(dir.join(file))
}
pub fn enabled(role: Role) -> bool {
    link_path(role).is_ok_and(|path| path.is_file())
}

pub fn change_shortcut(link: &Path, target: &Path, on: bool) -> Result<()> {
    // All Shell objects are confined to the COM apartment of this call.
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe {
                CoUninitialize();
            }
        }
    }
    if !on && !link.try_exists()? {
        return Ok(());
    }
    let description = "Dirizher · Windows startup";
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let _apartment = Apartment;
        let shortcut: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let file: IPersistFile = shortcut.cast()?;
        let filename = HSTRING::from(link.as_os_str());
        if link.try_exists()? {
            file.Load(&filename, STGM_READ)?;
            let mut buf = [0u16; 128];
            shortcut.GetDescription(&mut buf)?;
            let n = buf.iter().position(|v| *v == 0).unwrap_or(buf.len());
            ensure!(
                String::from_utf16_lossy(&buf[..n]) == description,
                "В автозагрузке уже есть чужой ярлык с этим именем"
            );
        }
        if on {
            fs::create_dir_all(link.parent().context("Нет папки автозагрузки")?)?;
            shortcut.SetDescription(&HSTRING::from(description))?;
            shortcut.SetPath(&HSTRING::from(target.as_os_str()))?;
            shortcut.SetWorkingDirectory(&HSTRING::from(
                target.parent().context("Папка приложения")?.as_os_str(),
            ))?;
            shortcut.SetArguments(&HSTRING::from("--startup"))?;
            file.Save(&filename, true)?;
        } else {
            fs::remove_file(link)?;
        }
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    Unlock {
        current: String,
    },
    Save {
        startup: bool,
        new_pin: String,
        #[serde(default)]
        current: String,
    },
    Exit,
    Disconnect {
        id: String,
    },
}
pub enum Outcome {
    Saved,
    Exit,
    Disconnected,
}

pub fn lock(model: &mut Model) {
    model.attempts.unlocked_until = None;
}
pub fn unlink_student(model: &mut Model) -> Result<()> {
    ensure!(model.role == Role::Student, "Только для ученика");
    let mut next = model.profile.clone();
    next.trusted.clear();
    next.last_teacher = None;
    // Keep the last verifier for offline settings until the next enrollment.
    next.save(&model.dir)?;
    model.profile = next;
    lock(model);
    model.selected = None;
    model.manual = None;
    model.peers.clear();
    model.error.clear();
    model.notice.clear();
    Ok(())
}
pub fn authorized(model: &Model) -> Result<()> {
    if model.role == Role::Student && model.profile.trusted.is_empty() && model.pin().is_none() {
        return Ok(());
    }
    ensure!(
        model.pin().is_some()
            && model
                .attempts
                .unlocked_until
                .is_some_and(|t| t > Instant::now()),
        "Открой настройки заново и введи PIN"
    );
    Ok(())
}
pub fn apply(model: &mut Model, request: Request) -> Result<Outcome> {
    match request {
        Request::Unlock { current } => {
            lock(model);
            check(model, &current)?;
            model.attempts.unlocked_until = Some(Instant::now() + Duration::from_secs(90));
            Ok(Outcome::Saved)
        }
        Request::Save {
            startup,
            new_pin,
            current,
        } => {
            if model.role == Role::Student
                && (model.pin().is_some() || model.profile.startup.is_some())
            {
                authorized(model)?;
            }
            if model.role == Role::Teacher && model.pin().is_some() && !new_pin.is_empty() {
                check(model, &current)?;
            }
            let mut next = model.profile.clone();
            if model.role == Role::Teacher && (!new_pin.is_empty() || next.pin_verifier.is_none()) {
                next.pin_verifier = Some(verifier(&new_pin)?);
            }
            next.startup = Some(startup);
            let link = link_path(model.role)?;
            let path = std::env::current_exe()?;
            let was = link.is_file();
            change_shortcut(&link, &path, startup)
                .context("Не удалось изменить ярлык автозагрузки")?;
            if let Err(e) = next.save(&model.dir) {
                if was != startup {
                    let _ = change_shortcut(&link, &path, was);
                }
                return Err(e);
            }
            model.profile = next;
            lock(model);
            model.notice.clear();
            Ok(Outcome::Saved)
        }
        Request::Exit => {
            authorized(model)?;
            Ok(Outcome::Exit)
        }
        Request::Disconnect { id } => {
            ensure!(
                model.role == Role::Student && model.profile.trusted.contains_key(&id),
                "Нет привязки"
            );
            authorized(model)?;
            unlink_student(model)?;
            Ok(Outcome::Disconnected)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pins_are_persisted_without_exposing_verifier() {
        let dir = tempfile::tempdir().unwrap();
        let shared = Model::new(dir.path().into(), Role::Student, "Class".into()).unwrap();
        let mut m = shared.lock().unwrap();
        m.trust(&hex::encode([2u8; 32]), "Teacher").unwrap();
        let hash = verifier("321912").unwrap();
        assert_ne!(hash, verifier("321912").unwrap());
        sync_pin(&mut m, &hash).unwrap();
        assert!(!m.snapshot().contains(&hash));
        assert!(check(&mut m, "654321").is_err());
        assert!(check(&mut m, "321912").is_ok());
        assert!(apply(&mut m, Request::Exit).is_err());
        apply(
            &mut m,
            Request::Unlock {
                current: "321912".into(),
            },
        )
        .unwrap();
        assert!(authorized(&m).is_ok());
        lock(&mut m);
        assert!(authorized(&m).is_err());
        apply(
            &mut m,
            Request::Unlock {
                current: "321912".into(),
            },
        )
        .unwrap();
        let hash2 = verifier("821509").unwrap();
        sync_pin(&mut m, &hash2).unwrap();
        assert!(authorized(&m).is_err());
        let restored = Model::new(dir.path().into(), Role::Student, "Class".into()).unwrap();
        let mut m = restored.lock().unwrap();
        assert!(check(&mut m, "321912").is_err());
        assert!(check(&mut m, "821509").is_ok());
        for _ in 0..5 {
            assert!(check(&mut m, "111111").is_err());
        }
        assert!(check(&mut m, "821509").is_err());
    }
    #[test]
    fn local_pin_only_before_pairing() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("teacher");
        let mut teacher = crate::store::Profile::open(&dir).unwrap();
        teacher.pin_verifier = Some(verifier("321912").unwrap());
        teacher.save(&dir).unwrap();
        let s = Model::new(root.path().join("student"), Role::Student, "PC".into()).unwrap();
        let mut m = s.lock().unwrap();
        apply(
            &mut m,
            Request::Unlock {
                current: "321912".into(),
            },
        )
        .unwrap();
        let id = hex::encode([1; 32]);
        m.trust(&id, "A").unwrap();
        assert!(m.trust(&hex::encode([2; 32]), "B").is_err());
        sync_pin(&mut m, &verifier("654321").unwrap()).unwrap();
        assert!(check(&mut m, "321912").is_err());
        apply(
            &mut m,
            Request::Unlock {
                current: "654321".into(),
            },
        )
        .unwrap();
        apply(&mut m, Request::Disconnect { id }).unwrap();
        check(&mut m, "321912").unwrap();
    }
    #[test]
    fn unpaired_settings_after_restart() {
        let temp = tempfile::tempdir().unwrap();
        let restart =
            || Model::new(temp.path().join("student"), Role::Student, "PC".into()).unwrap();
        let student = restart();
        let mut m = student.lock().unwrap();
        m.profile.startup = Some(true);
        m.profile.save(&m.dir).unwrap();
        authorized(&m).unwrap();
        let id = hex::encode([3; 32]);
        m.trust(&id, "Teacher").unwrap();
        assert!(authorized(&m).is_err());
        sync_pin(&mut m, &verifier("654321").unwrap()).unwrap();
        unlink_student(&mut m).unwrap();
        drop(m);
        let student = restart();
        let mut m = student.lock().unwrap();
        assert!(m.selected.is_none());
        assert!(authorized(&m).is_err());
        check(&mut m, "654321").unwrap();
    }
    #[test]
    fn shortcut_is_local_and_reversible() {
        let dir = tempfile::tempdir().unwrap();
        let link = dir.path().join("Ученик.lnk");
        let target = std::env::current_exe().unwrap();
        change_shortcut(&link, &target, true).unwrap();
        assert!(link.is_file());
        change_shortcut(&link, &target, false).unwrap();
        assert!(!link.exists());
        fs::write(&link, b"something else").unwrap();
        assert!(change_shortcut(&link, &target, false).is_err());
        assert_eq!(fs::read(&link).unwrap(), b"something else");
    }
}
