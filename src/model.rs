use crate::{Role, store::Profile, wire};
use anyhow::{Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub type Shared = Arc<Mutex<Model>>;

#[derive(Clone, Serialize)]
pub struct Peer {
    #[serde(skip)]
    pub power: Option<(bool, Instant)>,
    pub capable: bool,
    pub focus: bool,
    pub showing: bool,
    #[serde(skip)]
    pub revision: u64,
    pub site: Option<String>,
    pub remaining: Vec<String>,
    pub tasks: Option<Vec<String>>,
    pub id: String,
    pub name: String,
    pub ip: Ipv4Addr,
    pub online: bool,
    pub code: Option<String>,
    pub session: u64,
    pub version: Option<String>,
    pub transfer: String,
    #[serde(skip)]
    pub v2: bool,
    #[serde(skip)]
    pub seen: Instant,
}

#[derive(Deserialize, Debug)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Power {
        targets: BTreeMap<String, u64>,
        restart: bool,
    },
    Layout {
        cols: usize,
        rows: usize,
        slots: Vec<Option<String>>,
    },
    Toggle {
        id: String,
        exe: Option<String>,
        on: bool,
    },
    Remember {
        id: String,
        exe: String,
    },
    Attention {
        id: Option<String>,
        on: bool,
    },
    Policy {
        id: String,
        policy: crate::rules::Policy,
    },
    Site {
        id: String,
        host: String,
        add: bool,
    },
    Restrict {
        id: String,
        exe: String,
        add: bool,
    },
    Rename {
        id: String,
        name: String,
    },
    Open,
    Close,
    Select {
        id: String,
    },
    Cancel,
    Decide {
        id: String,
        session: u64,
        accept: bool,
    },
    Forget {
        id: String,
    },
    Address {
        ip: String,
    },
}

#[derive(Serialize)]
pub struct Model {
    #[serde(skip)]
    pub warning: Option<(bool, Instant, Option<Instant>)>,
    #[serde(skip)]
    pub retired: bool,
    #[serde(skip)]
    pub local_pin: Option<String>,
    #[serde(skip)]
    pub lesson_seen: Option<Instant>,
    pub site: Option<String>,
    pub remaining: Vec<String>,
    pub lesson: crate::rules::Rules,
    #[serde(skip)]
    pub attention: Option<Instant>,
    #[serde(skip)]
    pub displaying: bool,
    #[serde(skip)]
    pub attempts: crate::preferences::Attempts,
    pub updates: crate::updates::Updates,
    pub role: Role,
    pub name: String,
    pub id: String,
    pub addresses: Vec<Ipv4Addr>,
    pub manual: Option<Ipv4Addr>,
    pub selected: Option<String>,
    pub peers: BTreeMap<String, Peer>,
    pub error: String,
    pub notice: String,
    #[serde(skip)]
    pub profile: Profile,
    #[serde(skip)]
    pub dir: PathBuf,
    #[serde(skip)]
    pub until: Instant,
    #[serde(skip)]
    pub serial: u64,
}

impl Model {
    pub fn new(dir: PathBuf, role: Role, name: String) -> Result<Shared> {
        let profile = Profile::open(&dir)?;
        let selected = if role == Role::Student {
            profile.trusted.keys().next().cloned()
        } else {
            None
        };
        let local_pin = if role == Role::Student && dir.ends_with("student") {
            let other = dir.with_file_name("teacher");
            if other.join("profile-v1.dat").is_file() {
                Profile::open(&other).ok().and_then(|p| p.pin_verifier)
            } else {
                None
            }
        } else {
            None
        };
        let m = Self {
            warning: None,
            local_pin,
            attempts: Default::default(),
            updates: Default::default(),
            role,
            name: wire::name(&name)?,
            id: hex::encode(profile.public),
            dir,
            profile,
            selected,
            addresses: vec![],
            manual: None,
            peers: BTreeMap::new(),
            error: String::new(),
            notice: String::new(),
            until: Instant::now(),
            serial: 0,
            retired: false,
            lesson_seen: None,
            site: None,
            remaining: vec![],
            lesson: Default::default(),
            attention: None,
            displaying: false,
        };
        Ok(Arc::new(Mutex::new(m)))
    }
    pub fn open(&self) -> bool {
        self.until > Instant::now()
    }
    pub fn pin(&self) -> Option<&str> {
        if self.role == Role::Student && self.profile.trusted.is_empty() {
            self.local_pin
                .as_deref()
                .or(self.profile.pin_verifier.as_deref())
        } else {
            self.profile.pin_verifier.as_deref()
        }
    }
    pub fn snapshot(&self) -> String {
        let mut data = serde_json::to_value(self).expect("model is serializable");
        data["layout"] = serde_json::json!(self.profile.layout);
        data["trusted"] = serde_json::json!(self.profile.trusted);
        data["enforced"] = serde_json::json!(self.profile.enforced);
        data["policies"] = serde_json::json!(self.profile.policies);
        data["sites"] = serde_json::json!(self.profile.sites);
        data["restrictions"] = serde_json::json!(self.profile.restrictions);
        data["startup"] = serde_json::json!(self.profile.startup);
        data["protected"] = serde_json::json!(self.pin().is_some());
        data["seconds"] = serde_json::json!(
            self.until
                .saturating_duration_since(Instant::now())
                .as_secs_f32()
                .ceil() as u32
        );
        data["version"] = serde_json::json!(env!("CARGO_PKG_VERSION"));
        data.to_string()
    }
    pub fn trust(&mut self, id: &str, name: &str) -> Result<()> {
        let mut next = self.profile.clone();
        if self.role == Role::Student {
            ensure!(
                next.trusted.is_empty() || next.trusted.contains_key(id),
                "Сначала отключи текущего педагога"
            );
            if next.trusted.is_empty() {
                next.pin_verifier = None;
                next.last_teacher = None;
            }
            crate::preferences::lock(self);
        }
        if self.role == Role::Teacher
            && !next.trusted.contains_key(id)
            && let Some(layout) = &mut next.layout
        {
            if !layout.slots.contains(&None) && layout.rows < 12 {
                layout.rows += 1;
                layout.slots.resize(layout.cols * layout.rows, None);
            }
            if let Some(slot) = layout.slots.iter_mut().find(|x| x.is_none()) {
                *slot = Some(id.into());
            } else {
                next.layout = None;
            }
        }
        next.trusted.insert(id.into(), name.into());
        next.save(&self.dir)?;
        self.profile = next;
        Ok(())
    }
    pub fn apply(&mut self, a: Action) -> Result<()> {
        use Action::*;
        self.notice.clear();
        match (self.role, a) {
            (Role::Teacher, Power { targets, restart }) => {
                ensure!(
                    !targets.is_empty()
                        && targets.iter().all(|(id, session)| self
                            .profile
                            .trusted
                            .contains_key(id)
                            && self.peers.get(id).is_some_and(|p| p.online
                                && p.session == *session
                                && p.version.as_ref().is_some_and(|v| semver::Version::parse(v)
                                    .is_ok_and(|v| v >= semver::Version::new(0, 7, 0))))),
                    "Состав класса изменился. Выбери ПК заново."
                );
                for id in targets.keys() {
                    let p = self.peers.get_mut(id).unwrap();
                    p.focus = false;
                    p.revision += 1;
                    p.power = Some((restart, Instant::now()));
                }
                self.notice = format!("Команда поставлена на отправку · {} ПК", targets.len());
            }

            (Role::Teacher, Layout { cols, rows, slots }) => {
                let mut next = self.profile.clone();
                if cols == 0 && rows == 0 {
                    next.layout = None;
                } else {
                    ensure!(
                        (1..=12).contains(&cols)
                            && (1..=12).contains(&rows)
                            && cols * rows == slots.len(),
                        "Проверь размер сетки"
                    );
                    let mut ids = std::collections::BTreeSet::new();
                    ensure!(
                        slots
                            .iter()
                            .flatten()
                            .all(|id| next.trusted.contains_key(id) && ids.insert(id))
                            && ids.len() == next.trusted.len(),
                        "Состав класса изменился. Открой сетку заново."
                    );
                    next.layout = Some(crate::store::Layout { cols, rows, slots });
                }
                next.save(&self.dir)?;
                self.profile = next;
            }
            (Role::Teacher, Attention { id, on }) => {
                ensure!(self.profile.pin_verifier.is_some(), "Сначала задай PIN");
                for p in self.peers.values_mut().filter(|p| {
                    p.online
                        && p.capable
                        && self.profile.trusted.contains_key(&p.id)
                        && id.as_ref().is_none_or(|key| key == &p.id)
                }) {
                    if p.focus != on {
                        p.focus = on;
                        p.revision += 1;
                    }
                }
            }
            (Role::Teacher, Open) => self.until = Instant::now() + Duration::from_secs(180),
            (Role::Teacher, Close) => {
                self.until = Instant::now();
                self.peers.retain(|_, p| p.code.is_none());
            }
            (Role::Student, Select { id }) => {
                ensure!(
                    self.profile.trusted.is_empty()
                        && self.selected.is_none()
                        && self.peers.contains_key(&id),
                    "Список изменился. Выбери педагога ещё раз."
                );
                self.selected = Some(id);
            }
            (Role::Student, Cancel) if self.profile.trusted.is_empty() => {
                self.selected = None;
                self.peers.clear();
            }
            (Role::Student, Address { ip }) => {
                ensure!(
                    !self.peers.values().any(|p| p.online),
                    "Связь уже установлена"
                );
                self.manual = if ip.trim().is_empty() {
                    None
                } else {
                    let addr = ip
                        .trim()
                        .parse::<Ipv4Addr>()
                        .map_err(|_| anyhow::anyhow!("Проверь IP-адрес"))?;
                    ensure!(crate::net::local(addr), "Нужен адрес в локальной сети");
                    Some(addr)
                };
                self.error.clear();
                self.peers.clear();
                if self.profile.trusted.is_empty() {
                    self.selected = None;
                }
                self.notice = self
                    .manual
                    .map(|ip| format!("Ищу педагога по адресу {ip}…"))
                    .unwrap_or_default();
            }
            (
                Role::Teacher,
                Decide {
                    id,
                    session,
                    accept,
                },
            ) => {
                let p = self
                    .peers
                    .get(&id)
                    .filter(|p| p.session == session && p.code.is_some() && self.open())
                    .ok_or_else(|| anyhow::anyhow!("Заявка устарела. Сверь новый код."))?;
                if accept {
                    let name = p.name.clone();
                    self.trust(&id, &name)?;
                    self.peers.get_mut(&id).unwrap().code = None;
                } else {
                    self.peers.remove(&id);
                }
            }
            (Role::Teacher, Forget { id }) => {
                ensure!(self.profile.trusted.contains_key(&id), "ПК уже отключён");
                let mut next = self.profile.clone();
                next.trusted.remove(&id);
                if let Some(layout) = &mut next.layout {
                    for slot in &mut layout.slots {
                        if slot.as_ref() == Some(&id) {
                            *slot = None;
                        }
                    }
                }
                next.restrictions.remove(&id);
                next.policies.remove(&id);
                next.sites.remove(&id);
                next.enforced.remove(&id);
                next.save(&self.dir)?;
                self.profile = next;
                self.peers.remove(&id);
                if self.role == Role::Student {
                    self.selected = None;
                }
            }
            (Role::Teacher, Policy { id, policy }) => {
                ensure!(
                    id == "class" || self.profile.trusted.contains_key(&id),
                    "Нет привязки"
                );
                ensure!(
                    policy.valid(),
                    "Проверь список. До 12 исключений каждого типа и 48 сайтов."
                );
                let mut next = self.profile.clone();
                let sites = next.sites.entry(id.clone()).or_default();
                sites.extend(policy.denied.iter().cloned());
                ensure!(sites.len() <= 48, "До 48 сайтов");
                next.policies.insert(id, policy);
                next.save(&self.dir)?;
                self.profile = next;
            }
            (Role::Teacher, Site { id, host, add }) => {
                ensure!(
                    id == "class" || self.profile.trusted.contains_key(&id),
                    "Нет привязки"
                );
                let host = host.trim().to_ascii_lowercase();
                ensure!(crate::rules::domain(&host), "Нужен домен сайта");
                let mut next = self.profile.clone();
                let list = next.sites.entry(id.clone()).or_default();
                if add {
                    ensure!(list.len() < 48, "До 48 сайтов в списке");
                    next.policies
                        .entry(id)
                        .or_default()
                        .denied
                        .insert(host.clone());
                    list.insert(host);
                } else {
                    next.policies.entry(id).or_default().denied.remove(&host);
                    list.remove(&host);
                }
                next.save(&self.dir)?;
                self.profile = next;
            }
            (Role::Teacher, Toggle { id, exe, on }) => {
                ensure!(
                    id == "class" || self.profile.trusted.contains_key(&id),
                    "Нет привязки"
                );
                let mut next = self.profile.clone();
                let list = next
                    .restrictions
                    .get(&id)
                    .ok_or_else(|| anyhow::anyhow!("Пустой список"))?;
                let enabled = next.enforced.entry(id.clone()).or_default();
                if let Some(name) = exe {
                    ensure!(list.contains(&name), "Нет в списке");
                    if on {
                        ensure!(crate::rules::app(&name), "Недоступно для запрета");
                        enabled.insert(name);
                    } else {
                        enabled.remove(&name);
                    }
                } else if on {
                    *enabled = list
                        .iter()
                        .filter(|x| crate::rules::app(x))
                        .take(48)
                        .cloned()
                        .collect();
                } else {
                    enabled.clear();
                }
                next.save(&self.dir)?;
                self.profile = next;
            }
            (Role::Teacher, Remember { id, exe }) => {
                ensure!(
                    id == "class" || self.profile.trusted.contains_key(&id),
                    "Нет привязки"
                );
                ensure!(
                    crate::rules::app(&exe)
                        && self.peers.values().any(|p| (id == "class" || p.id == id)
                            && p.online
                            && p.tasks.as_ref().is_some_and(|v| v.contains(&exe))),
                    "Задача недоступна"
                );
                let mut next = self.profile.clone();
                let list = next.restrictions.entry(id).or_default();
                ensure!(list.len() < 48, "До 48 программ");
                list.insert(exe);
                next.save(&self.dir)?;
                self.profile = next;
            }
            (Role::Teacher, Restrict { id, exe, add }) => {
                ensure!(
                    (id == "class" || self.profile.trusted.contains_key(&id))
                        && crate::tasks::valid(&exe),
                    "Недоступно"
                );
                let mut next = self.profile.clone();
                let list = next.restrictions.entry(id.clone()).or_default();
                if add {
                    ensure!(
                        self.peers.values().any(|p| (id == "class" || p.id == id)
                            && p.online
                            && p.tasks.as_ref().is_some_and(|v| v.contains(&exe))),
                        "Задача уже закрыта"
                    );
                    ensure!(
                        list.len() < 48 && crate::rules::app(&exe),
                        "Недоступно для запрета или список заполнен"
                    );
                    next.enforced
                        .entry(id.clone())
                        .or_default()
                        .insert(exe.clone());
                    list.insert(exe);
                } else {
                    next.enforced.entry(id.clone()).or_default().remove(&exe);
                    list.remove(&exe);
                }
                next.save(&self.dir)?;
                self.profile = next;
            }
            (Role::Teacher, Rename { id, name }) => {
                ensure!(self.profile.trusted.contains_key(&id), "Нет привязки");
                let name = wire::name(&name)?;
                ensure!(name.chars().count() <= 32, "Не больше 32 символов");
                self.trust(&id, &name)?;
            }
            _ => bail!("Действие недоступно"),
        }
        Ok(())
    }
}
