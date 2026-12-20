use crate::Role;
use crate::model::{Peer, Shared};
use crate::updates;
use crate::wire::{self, Channel, Message};
use anyhow::{Context, Result, ensure};
use if_addrs::{IfAddr, get_if_addrs};
use serde::{Deserialize, Serialize};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use std::thread::{sleep, spawn};
use std::time::{Duration, Instant};

const PORT: u16 = 47826;
const MAGIC: &[u8] = b"DIRIZHER/1?";
const SECOND: Duration = Duration::from_secs(1);

#[derive(Clone)]
pub struct Network {
    pub bind: Ipv4Addr,
    pub port: u16,
    #[cfg(test)]
    pub probes: Vec<Ipv4Addr>,
}
impl Default for Network {
    fn default() -> Self {
        Self {
            bind: Ipv4Addr::UNSPECIFIED,
            port: PORT,
            #[cfg(test)]
            probes: vec![],
        }
    }
}
pub fn local(addr: Ipv4Addr) -> bool {
    addr.is_private() || addr.is_link_local() || addr.is_loopback()
}

fn interfaces() -> (Vec<Ipv4Addr>, Vec<Ipv4Addr>) {
    let mut addresses = vec![];
    let mut destinations = vec![];
    for interface in get_if_addrs().unwrap_or_default() {
        if !interface.is_oper_up() {
            continue;
        }
        if let IfAddr::V4(v) = interface.addr
            && local(v.ip)
            && !v.ip.is_loopback()
        {
            addresses.push(v.ip);
            if let Some(b) = v.broadcast
                && v.prefixlen < 31
            {
                destinations.push(b);
            }
        }
    }
    destinations.sort_unstable();
    destinations.dedup();
    (addresses, destinations)
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Offer {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    upgrade: Option<u8>,
    echo: String,
    id: String,
    name: String,
    open: bool,
}

pub fn start(shared: Shared, net: Network) -> Result<()> {
    let teacher = shared.lock().unwrap().role == Role::Teacher;
    if teacher {
        let tcp = TcpListener::bind((net.bind, net.port))
            .context("Не удалось открыть TCP. Возможно, педагог уже запущен.")?;
        let udp =
            UdpSocket::bind((net.bind, net.port)).context("Не удалось открыть UDP для поиска")?;
        tcp.set_nonblocking(true)?;
        udp.set_read_timeout(Some(Duration::from_millis(120)))?;
        let model = shared.clone();
        spawn(move || advertise(model, udp));
        let model = shared.clone();
        spawn(move || {
            while !model.lock().unwrap().retired {
                let addresses = interfaces().0;
                model.lock().unwrap().addresses = addresses;
                sleep(SECOND * 4);
            }
        });
        spawn(move || listen(shared, tcp));
    } else {
        spawn(move || student_loop(shared, net));
    }
    Ok(())
}

fn advertise(shared: Shared, socket: UdpSocket) {
    let mut buf = [0; 512];
    while !shared.lock().unwrap().retired {
        let Ok((n, SocketAddr::V4(addr))) = socket.recv_from(&mut buf) else {
            sleep(Duration::from_millis(40));
            continue;
        };
        if !local(*addr.ip()) || n != MAGIC.len() + 16 || !buf[..n].starts_with(MAGIC) {
            continue;
        }
        let s = shared.lock().unwrap();
        let offer = Offer {
            upgrade: buf[MAGIC.len()..n].starts_with(b"DZR2").then_some(2),
            echo: hex::encode(&buf[MAGIC.len()..n]),
            id: s.id.clone(),
            name: s.name.clone(),
            open: s.open(),
        };
        drop(s);
        let _ = socket.send_to(&serde_json::to_vec(&offer).unwrap(), addr);
    }
}

fn listen(shared: Shared, tcp: TcpListener) {
    let active = Arc::new(AtomicUsize::new(0));
    while !shared.lock().unwrap().retired {
        let Ok((socket, SocketAddr::V4(addr))) = tcp.accept() else {
            sleep(Duration::from_millis(45));
            continue;
        };
        if socket.set_nonblocking(false).is_err()
            || !local(*addr.ip())
            || active.load(Ordering::Relaxed) >= 64
        {
            continue;
        }
        let shared = shared.clone();
        let active = active.clone();
        active.fetch_add(1, Ordering::Relaxed);
        spawn(move || {
            let _ = serve(&shared, socket, *addr.ip());
            active.fetch_sub(1, Ordering::Relaxed);
        });
    }
}
fn serve(shared: &Shared, socket: TcpStream, ip: Ipv4Addr) -> Result<()> {
    let profile = shared.lock().unwrap().profile.clone();
    let mut ch = Channel::connect(socket, &profile, None)?;
    let (name, enrolled, version) = match ch.recv()? {
        Message::Hello { name, enrolled } => (name, enrolled, None),
        Message::HelloV2 {
            name,
            enrolled,
            version,
        } if version.len() <= 32 && semver::Version::parse(&version).is_ok() => {
            (name, enrolled, Some(version))
        }
        _ => return Ok(()),
    };
    let name = wire::name(&name)?;
    let id = ch.peer.clone();
    let (session, teacher) = {
        let mut s = shared.lock().unwrap();
        let known = s.profile.trusted.contains_key(&id);
        // Neither the name nor the address can revive revoked trust.
        let needs_check = !known || !enrolled;
        if (enrolled && !known) || (needs_check && !s.open()) {
            drop(s);
            return ch.send(&Message::Refused);
        }
        s.serial += 1;
        let session = s.serial;
        let mut peer = Peer {
            power: None,
            site: None,
            remaining: vec![],
            tasks: None,
            v2: version.is_some(),
            version,
            transfer: String::new(),
            capable: false,
            focus: false,
            showing: false,
            revision: 0,
            id: id.clone(),
            ip,
            name,
            code: needs_check.then(|| ch.code.clone()),
            session,
            online: false,
            seen: Instant::now(),
        };
        peer.capable = peer.version.as_ref().is_some_and(|v| {
            semver::Version::parse(v).is_ok_and(|v| v >= semver::Version::new(0, 5, 0))
        });
        s.peers.insert(id.clone(), peer);
        (session, s.name.clone())
    };
    let result = teacher_session(shared, &mut ch, &id, session, teacher);
    let mut s = shared.lock().unwrap();
    // A previous connection may time out after the replacement has gone live.
    if s.peers.get(&id).is_some_and(|p| p.session == session) {
        s.peers.remove(&id);
    }
    result
}
fn teacher_session(
    shared: &Shared,
    ch: &mut Channel,
    id: &str,
    session: u64,
    teacher: String,
) -> Result<()> {
    let mut accepted = false;
    let mut attempted = std::sync::Weak::new();
    let mut sent_pin = None;
    loop {
        let decision = {
            let mut s = shared.lock().unwrap();
            if s.retired {
                return Ok(());
            }
            let power = s
                .peers
                .get_mut(id)
                .filter(|p| p.session == session)
                .and_then(|p| p.power.take())
                .filter(|(_, t)| t.elapsed() < SECOND * 6)
                .map(|v| v.0);
            match s.peers.get(id) {
                Some(p) if p.session == session && p.code.is_some() && s.open() => Message::Waiting,
                Some(p)
                    if p.session == session
                        && p.code.is_none()
                        && s.profile.trusted.contains_key(id) =>
                {
                    let verifier = if p.version.as_deref().is_some_and(|v| {
                        !updates::older(v, "0.3.0")
                            && semver::Version::parse(v).is_ok_and(|v| v.pre.is_empty())
                    }) {
                        s.profile.pin_verifier.clone()
                    } else {
                        None
                    };
                    let supports_rules = p.version.as_ref().is_some_and(|v| {
                        semver::Version::parse(v).is_ok_and(|v| v >= semver::Version::new(0, 6, 0))
                    });
                    if accepted
                        && let Some(changed) = verifier.as_ref().filter(|_| sent_pin != verifier)
                    {
                        sent_pin = verifier.clone();
                        Message::PinChanged {
                            verifier: changed.clone(),
                        }
                    } else if accepted
                        && p.capable
                        && verifier.is_some()
                        && (supports_rules || p.focus || p.showing || p.revision > 0)
                    {
                        Message::Attention {
                            power,
                            lesson: supports_rules.then(|| {
                                let mut r = crate::rules::Rules::collect(&s.profile, id);
                                if !p.version.as_ref().is_some_and(|v| {
                                    semver::Version::parse(v)
                                        .is_ok_and(|v| v >= semver::Version::new(0, 8, 0))
                                }) {
                                    r.policies.clear()
                                }
                                r
                            }),
                            on: p.focus,
                            revision: p.revision,
                        }
                    } else if accepted {
                        Message::Pong
                    } else {
                        sent_pin = verifier.clone();
                        Message::Accepted {
                            tasks: p
                                .version
                                .as_deref()
                                .filter(|v| !updates::older(v, "0.4.0"))
                                .map(|_| true),
                            name: teacher.clone(),
                            verifier,
                        }
                    }
                }
                _ => Message::Refused,
            }
        };
        if matches!(
            decision,
            Message::Pong | Message::Attention { on: false, .. }
        ) {
            let package = {
                let mut s = shared.lock().unwrap();
                let class = s.updates.class.clone();
                let peer = s.peers.get_mut(id).filter(|p| p.session == session);
                match (class, peer) {
                    (Some(p), Some(peer))
                        if peer
                            .version
                            .as_deref()
                            .is_some_and(|v| updates::older(v, &p.signed.release.version))
                            && !std::sync::Weak::ptr_eq(&attempted, &Arc::downgrade(&p)) =>
                    {
                        peer.transfer = "Обновление…".into();
                        Some(p)
                    }
                    _ => None,
                }
            };
            if let Some(p) = package {
                attempted = Arc::downgrade(&p);
                ch.send(&Message::Update {
                    manifest: p.signed.clone(),
                })?;
                let mut answer = ch.recv()?;
                if matches!(answer, Message::Ready) {
                    ch.send_package(&p.zip)?;
                    // Success is confirmed by reconnecting with the new version.
                    answer = ch.recv()?;
                }
                ensure!(matches!(answer, Message::Failed), "Ожидался перезапуск");
                if let Some(peer) = shared
                    .lock()
                    .unwrap()
                    .peers
                    .get_mut(id)
                    .filter(|p| p.session == session)
                {
                    peer.transfer = "Ошибка установки".into();
                }
            }
        }
        ch.send(&decision)?;
        if matches!(decision, Message::Refused) {
            return Ok(());
        }
        accepted = !matches!(decision, Message::Waiting);
        let report = match ch.recv()? {
            Message::Display {
                status,
                showing,
                released,
                revision,
                names,
            } if accepted && matches!(decision, Message::Attention { .. }) => {
                ensure!(
                    names.as_ref().is_none_or(
                        |list| list.len() <= 512 && list.iter().all(|n| crate::tasks::valid(n))
                    ),
                    "Неверный список"
                );
                if let Some(p) = shared
                    .lock()
                    .unwrap()
                    .peers
                    .get_mut(id)
                    .filter(|p| p.session == session && p.revision == revision)
                {
                    if let Some((site, remaining)) = status {
                        ensure!(
                            site.as_ref().is_none_or(|v| crate::rules::domain(v))
                                && remaining.len() <= 96
                                && remaining.iter().all(|v| crate::rules::app(v)),
                            "Неверный отчёт"
                        );
                        p.site = site;
                        p.remaining = remaining;
                    }
                    p.showing = showing;
                    if released && p.focus {
                        p.focus = false;
                        p.revision += 1;
                    }
                }
                names
            }
            Message::Ping => None,
            Message::Tasks { names }
                if accepted
                    && names.len() <= 512
                    && names.iter().all(|n| crate::tasks::valid(n)) =>
            {
                Some(names)
            }
            _ => anyhow::bail!("Ожидался сигнал связи"),
        };
        let mut s = shared.lock().unwrap();
        if let Some(p) = s.peers.get_mut(id).filter(|p| p.session == session) {
            p.online = accepted;
            if let Some(names) = report {
                p.tasks = Some(names);
            }
            p.seen = Instant::now();
        }
    }
}

fn discover(shared: &Shared, net: &Network) -> Result<Vec<Peer>> {
    let socket = UdpSocket::bind((net.bind, 0))?;
    socket.set_broadcast(true)?;
    socket.set_read_timeout(Some(Duration::from_millis(160)))?;
    let (addresses, mut destinations) = interfaces();
    #[cfg(test)]
    if !net.probes.is_empty() {
        destinations.clone_from(&net.probes);
    }
    let (selected, manual) = {
        let mut s = shared.lock().unwrap();
        s.addresses = addresses;
        (s.selected.clone(), s.manual)
    };
    if let Some(addr) = manual {
        destinations.insert(0, addr);
    }
    if destinations.is_empty() {
        return Ok(vec![]);
    }
    let mut nonce = [0u8; 16];
    getrandom::fill(&mut nonce).map_err(|_| anyhow::anyhow!("Нет источника случайных чисел"))?;
    // Older teachers echo the full nonce without advertising update support.
    nonce[..4].copy_from_slice(b"DZR2");
    let query = [MAGIC, &nonce].concat();
    let mut sent = false;
    for ip in destinations {
        sent |= socket.send_to(&query, (ip, net.port)).is_ok();
    }
    ensure!(sent, "Не удалось начать поиск. Проверь локальную сеть.");
    let mut buf = [0; 512];
    let mut seen = vec![];
    let deadline = Instant::now() + Duration::from_millis(470);
    while Instant::now() < deadline && seen.len() < 32 {
        match socket.recv_from(&mut buf) {
            Ok((n, SocketAddr::V4(addr))) if local(*addr.ip()) && addr.port() == net.port => {
                let Ok(offer) = serde_json::from_slice::<Offer>(&buf[..n]) else {
                    continue;
                };
                if offer.echo != hex::encode(nonce) || wire::key(&offer.id).is_err() {
                    continue;
                }
                let Ok(name) = wire::name(&offer.name) else {
                    continue;
                };
                if selected.as_ref().map_or(!offer.open, |id| *id != offer.id) {
                    continue;
                }
                let ip = *addr.ip();
                if !seen.iter().any(|p: &Peer| p.ip == ip && p.id == offer.id) {
                    seen.push(Peer {
                        power: None,
                        site: None,
                        remaining: vec![],
                        tasks: None,
                        version: None,
                        transfer: String::new(),
                        capable: false,
                        focus: false,
                        showing: false,
                        revision: 0,
                        v2: offer.upgrade == Some(2),
                        id: offer.id,
                        name,
                        ip,
                        code: None,
                        session: 0,
                        online: false,
                        seen: Instant::now(),
                    });
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset => continue,
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                break;
            }
            _ => break,
        }
    }
    Ok(seen)
}

fn student_loop(shared: Shared, net: Network) {
    while !shared.lock().unwrap().retired {
        match discover(&shared, &net) {
            Err(e) => shared.lock().unwrap().error = e.to_string(),
            Ok(candidates) => {
                let target = {
                    let mut s = shared.lock().unwrap();
                    if candidates.is_empty() || s.selected.is_none() {
                        s.error.clear();
                    }
                    s.peers.retain(|_, p| p.seen.elapsed() < SECOND * 4);
                    for p in &candidates {
                        s.peers.insert(p.id.clone(), p.clone());
                    }
                    s.selected.clone()
                };
                if let Some(id) = target {
                    for peer in candidates.into_iter().filter(|p| p.id == id) {
                        if shared.lock().unwrap().selected.as_ref() != Some(&id) {
                            break;
                        }
                        let result = student_session(&shared, peer, &net);
                        let mut s = shared.lock().unwrap();
                        s.updates.info.clear();
                        s.peers.remove(&id);
                        s.site = None;
                        s.remaining.clear();
                        s.warning = None;
                        s.lesson_seen = None;
                        s.lesson = Default::default();
                        if let Err(e) = &result {
                            s.error = if e.is::<std::io::Error>() {
                                "Соединение прервалось. Повторяю поиск.".into()
                            } else {
                                e.to_string()
                            };
                        }
                        if result.is_ok() {
                            break;
                        }
                    }
                }
            }
        }
        sleep(Duration::from_millis(850));
    }
}

fn student_session(shared: &Shared, mut peer: Peer, net: &Network) -> Result<()> {
    let (profile, name) = {
        let s = shared.lock().unwrap();
        (s.profile.clone(), s.name.clone())
    };
    let addr = SocketAddr::new(IpAddr::V4(peer.ip), net.port);
    #[cfg(not(test))]
    let socket = TcpStream::connect_timeout(&addr, Duration::from_millis(1450))?;
    #[cfg(test)]
    let socket = {
        let s = socket2::Socket::new(socket2::Domain::IPV4, socket2::Type::STREAM, None)?;
        s.bind(&SocketAddr::new(IpAddr::V4(net.bind), 0).into())?;
        s.connect_timeout(&addr.into(), Duration::from_millis(1450))?;
        TcpStream::from(s)
    };
    let mut ch = Channel::connect(socket, &profile, Some(&peer.id))?;
    let mut enrolled = profile.trusted.contains_key(&peer.id);
    let mut reporting = false;
    let mut previous_revision = None;
    let mut last_report = None::<Instant>;
    if peer.v2 {
        ch.send(&Message::HelloV2 {
            name,
            enrolled,
            version: updates::CURRENT.into(),
        })?;
    } else {
        ch.send(&Message::Hello { name, enrolled })?;
    }
    loop {
        let response = ch.recv()?;
        if shared.lock().unwrap().retired {
            return Ok(());
        }
        if let Message::Update { manifest } = response {
            ensure!(
                peer.online && enrolled && peer.v2,
                "Обновление без привязки"
            );
            let trusted = || {
                let s = shared.lock().unwrap();
                !s.retired
                    && s.selected.as_ref() == Some(&peer.id)
                    && s.profile.trusted.contains_key(&peer.id)
            };
            ensure!(trusted(), "Педагог отключён");
            if let Err(e) = updates::require_upgrade(&manifest) {
                shared.lock().unwrap().notice = format!("Пакет отклонён. {e}");
                ch.send(&Message::Failed)?;
                continue;
            }
            {
                let mut m = shared.lock().unwrap();
                if m.retired {
                    return Ok(());
                }
                m.updates.info =
                    format!("Получаю версию {} от педагога…", manifest.release.version);
            }
            ch.send(&Message::Ready)?;
            let zip = ch.recv_package(manifest.release.student.size)?;
            ensure!(trusted(), "Педагог отключён");
            let package = updates::Package {
                signed: manifest,
                zip,
            };
            if let Err(e) = updates::install(&package, Role::Student) {
                let mut s = shared.lock().unwrap();
                s.updates.info.clear();
                s.notice = format!("Не удалось установить обновление. {e}");
            }
            ch.send(&Message::Failed)?;
            continue;
        }
        let mut display = None;
        let interval = {
            let mut s = shared.lock().unwrap();
            if s.retired || s.selected.as_ref() != Some(&peer.id) {
                return Ok(());
            }
            s.error.clear();
            match response {
                Message::Waiting if !enrolled => peer.code = Some(ch.code.clone()),
                Message::Accepted {
                    name,
                    verifier,
                    tasks,
                } => {
                    reporting = tasks == Some(true);
                    let name = wire::name(&name)?;
                    if !enrolled {
                        s.trust(&peer.id, &name)?;
                        enrolled = true;
                    }
                    if let Some(value) = verifier {
                        crate::preferences::sync_pin(&mut s, &value)?;
                    }
                    peer.name = name;
                    peer.online = true;
                    peer.code = None;
                    s.notice.clear();
                }
                Message::Attention {
                    power,
                    on,
                    revision,
                    lesson,
                } if peer.online
                    && enrolled
                    && s.profile.trusted.contains_key(&peer.id)
                    && s.profile.pin_verifier.is_some() =>
                {
                    if let Some(restart) = power
                        && s.warning.is_none()
                    {
                        s.warning = Some((restart, Instant::now(), None));
                    }
                    if on {
                        s.warning = None;
                    }
                    s.lesson_seen = lesson.as_ref().map(|_| Instant::now());
                    let rules = lesson.unwrap_or_default();
                    ensure!(rules.valid(), "Некорректные правила");
                    s.lesson = rules;
                    let released =
                        on && previous_revision == Some(revision) && s.attention.is_none();
                    s.attention =
                        (on && !released).then(|| Instant::now() + Duration::from_secs(15));
                    previous_revision = Some(revision);
                    display = Some((
                        revision,
                        s.displaying,
                        released,
                        s.lesson_seen.map(|_| (s.site.clone(), s.remaining.clone())),
                    ));
                }
                Message::Pong if peer.online => {
                    s.warning = None;
                    s.lesson_seen = None;
                    s.lesson = Default::default();
                    s.attention = None;
                }
                Message::PinChanged { verifier } if peer.online && enrolled => {
                    crate::preferences::sync_pin(&mut s, &verifier)?
                }
                Message::Refused => {
                    if enrolled {
                        s.notice = "Педагог удалил привязку. Отключись и подключись заново.".into();
                    } else {
                        s.selected = None;
                        s.notice = "Заявка отклонена или время подключения истекло.".into();
                    }
                    return Ok(());
                }
                _ => anyhow::bail!("Неожиданный ответ педагога"),
            }
            peer.seen = Instant::now();
            s.peers.insert(peer.id.clone(), peer.clone());
            if peer.online {
                SECOND * 2
            } else {
                Duration::from_millis(500)
            }
        };
        let names =
            if reporting && peer.online && last_report.is_none_or(|t| t.elapsed() >= SECOND * 4) {
                let mut names = crate::tasks::list();
                while serde_json::to_vec(&names)?.len() > 19000 {
                    names.truncate(names.len() * 9 / 10);
                }
                if shared.lock().unwrap().selected.as_ref() != Some(&peer.id) {
                    return Ok(());
                }
                last_report = Some(Instant::now());
                Some(names)
            } else {
                None
            };
        if let Some((revision, showing, released, status)) = display {
            ch.send(&Message::Display {
                status,
                showing,
                released,
                revision,
                names,
            })?;
        } else if let Some(names) = names {
            ch.send(&Message::Tasks { names })?;
        } else {
            ch.send(&Message::Ping)?;
        }
        sleep(interval);
    }
}
