use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Default, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Rules {
    pub apps: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub policies: Vec<Policy>,
}

#[derive(Default, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Policy {
    pub denied: BTreeSet<String>,
    pub programs: BTreeSet<String>,
    pub domains: BTreeSet<String>,
    pub only_apps: bool,
    pub only_sites: bool,
}
fn matches(host: &str, domain: &str) -> bool {
    host == domain
        || host.strip_suffix(domain).is_some_and(|p| p.ends_with('.'))
        || (domain == "yandex.ru" && host == "yandex.ru/games")
}
impl Policy {
    pub fn valid(&self) -> bool {
        self.denied.len() <= 48
            && self.denied.iter().all(|d| domain(d))
            && self.programs.len() <= 12
            && self.programs.iter().all(|a| app(a) || browser(a))
            && self.domains.len() <= 12
            && self.domains.iter().all(|d| domain(d))
            && (!self.only_apps || !self.programs.is_empty())
            && (!self.only_sites || !self.domains.is_empty())
    }
}
pub fn browser(name: &str) -> bool {
    matches!(
        name,
        "chrome.exe"
            | "msedge.exe"
            | "browser.exe"
            | "firefox.exe"
            | "opera.exe"
            | "brave.exe"
            | "vivaldi.exe"
    )
}
impl Rules {
    pub fn covers(&self, host: &str) -> bool {
        self.policies.iter().any(|p| {
            p.denied.iter().any(|d| matches(host, d))
                || (p.only_sites && !p.domains.iter().any(|d| matches(host, d)))
        })
    }
    pub fn minimize(&self, name: &str) -> bool {
        self.policies
            .iter()
            .any(|p| p.only_apps && !p.programs.contains(name))
    }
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
                | "windowsterminal.exe"
                | "sechealthui.exe"
                | "applicationframehost.exe"
                | "textinputhost.exe"
                | "searchhost.exe"
                | "startmenuexperiencehost.exe"
                | "shellexperiencehost.exe"
                | "widgets.exe"
                | "systemsettingsadminflows.exe"
                | "nvidia share.exe"
                | "nvcontainer.exe"
                | "radeonsoftware.exe"
                | "securityhealthhost.exe"
                | "avpui.exe"
                | "msmpengcp.exe"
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
            if let Some(p) = p.policies.get(key) {
                let mut policy = p.clone();
                if !policy.only_apps {
                    policy.programs.clear()
                }
                if !policy.only_sites {
                    policy.domains.clear()
                }
                result.policies.push(policy);
            }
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
        self.policies.len() <= 2
            && self.policies.iter().all(Policy::valid)
            && self.apps.len() <= 96
            && self.apps.iter().all(|v| app(v))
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
#[test]
fn lesson_filters() {
    let mut p = Policy {
        only_sites: true,
        only_apps: true,
        ..Default::default()
    };
    assert!(!p.valid());
    p.domains.insert("school.ru".into());
    p.programs.insert("paint.exe".into());
    let mut r = Rules {
        policies: vec![p],
        ..Default::default()
    };
    assert!(r.valid());
    assert!(!r.covers("a.school.ru"));
    assert!(r.covers("badschool.ru"));
    assert!(!r.minimize("paint.exe"));
    assert!(r.minimize("game.exe"));
    r.policies.push(Policy::default());
    r.policies[1].denied.insert("a.school.ru".into());
    assert!(r.covers("a.school.ru"));
    assert!(!Rules::default().covers("a.school.ru"));
}
