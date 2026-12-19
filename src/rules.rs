use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Default, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Rules {
    pub apps: BTreeSet<String>,
}

pub fn domain(host: &str) -> bool {
    if host == "yandex.ru/games" {
        return true;
    }
    host.len() <= 120
        && host.contains('.')
        && host.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        })
        && host
            .rsplit('.')
            .next()
            .is_some_and(|s| s.bytes().any(|c| c.is_ascii_lowercase()))
}
pub fn app(exe: &str) -> bool {
    crate::tasks::valid(exe)
        && exe.len() <= 96
        && exe == exe.to_lowercase()
        && !matches!(
            exe,
            "chrome.exe"
                | "msedge.exe"
                | "browser.exe"
                | "firefox.exe"
                | "opera.exe"
                | "brave.exe"
                | "vivaldi.exe"
                | "dirizher.exe"
                | "teacher.exe"
                | "student.exe"
                | "msedgewebview2.exe"
                | "taskmgr.exe"
                | "explorer.exe"
                | "powershell.exe"
                | "pwsh.exe"
                | "cmd.exe"
                | "regedit.exe"
                | "mmc.exe"
                | "control.exe"
                | "systemsettings.exe"
                | "securityhealthsystray.exe"
                | "conhost.exe"
                | "winlogon.exe"
                | "services.exe"
                | "svchost.exe"
                | "msmpeng.exe"
                | "windowssecurity.exe"
                | "userinit.exe"
                | "smartscreen.exe"
                | "consent.exe"
                | "dwm.exe"
                | "lsass.exe"
                | "rundll32.exe"
        )
}
impl Rules {
    pub fn collect(p: &crate::store::Profile, id: &str) -> Self {
        let mut result = Self::default();
        for key in ["class", id] {
            result.apps.extend(
                p.enforced
                    .get(key)
                    .into_iter()
                    .flatten()
                    .filter(|x| app(x))
                    .take(48)
                    .cloned(),
            );
        }
        result
    }
    pub fn valid(&self) -> bool {
        self.apps.len() <= 96 && self.apps.iter().all(|v| app(v))
    }
}
#[test]
fn validate() {
    assert!(domain("a.b-example.org"));
    assert!(!domain("*.net"));
    assert!(!domain("https://a.com"));
    assert!(!domain("127.0.0.1"));
    assert!(app("game.exe"));
    assert!(!app("taskmgr.exe"));
    assert!(!app("a/b.exe"));
}
#[test]
fn merge_rules_without_enabling_legacy_entries() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = crate::store::Profile::open(dir.path()).unwrap();
    let id = hex::encode([1; 32]);
    p.restrictions
        .entry(id.clone())
        .or_default()
        .insert("old.exe".into());
    p.enforced
        .entry(id.clone())
        .or_default()
        .insert("demo.exe".into());
    p.enforced
        .entry("class".into())
        .or_default()
        .insert("game.exe".into());
    p.save(dir.path()).unwrap();
    let p = crate::store::Profile::open(dir.path()).unwrap();
    assert_eq!(
        Rules::collect(&p, &id).apps,
        BTreeSet::from(["demo.exe".into(), "game.exe".into()])
    );
    assert_eq!(
        Rules::collect(&p, "other").apps,
        BTreeSet::from(["game.exe".into()])
    );
    assert!(!app("chrome.exe"));
}
