use crate::Role;
use crate::model::{Peer, Shared};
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
        let model = shared.clone();
        spawn(move || advertise(model, udp));
        let model = shared.clone();
        spawn(move || {
            loop {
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
    loop {
        let Ok((n, SocketAddr::V4(addr))) = socket.recv_from(&mut buf) else {
            sleep(Duration::from_millis(40));
            continue;
        };
        if !local(*addr.ip()) || n != MAGIC.len() + 16 || !buf[..n].starts_with(MAGIC) {
            continue;
        }
        let s = shared.lock().unwrap();
        let offer = Offer {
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
    loop {
        let Ok((socket, SocketAddr::V4(addr))) = tcp.accept() else {
            sleep(Duration::from_millis(100));
            continue;
        };
        if !local(*addr.ip()) || active.load(Ordering::Relaxed) >= 64 {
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
    let Message::Hello { name, enrolled } = ch.recv()? else {
        return Ok(());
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
        let peer = Peer {
            id: id.clone(),
            ip,
            name,
            code: needs_check.then(|| ch.code.clone()),
            session,
            online: false,
            seen: Instant::now(),
        };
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
    loop {
        let decision = {
            let s = shared.lock().unwrap();
            match s.peers.get(id) {
                Some(p) if p.session == session && p.code.is_some() && s.open() => Message::Waiting,
                Some(p)
                    if p.session == session
                        && p.code.is_none()
                        && s.profile.trusted.contains_key(id) =>
                {
                    if accepted {
                        Message::Pong
                    } else {
                        Message::Accepted {
                            name: teacher.clone(),
                        }
                    }
                }
                _ => Message::Refused,
            }
        };
        ch.send(&decision)?;
        if matches!(decision, Message::Refused) {
            return Ok(());
        }
        accepted = !matches!(decision, Message::Waiting);
        ensure!(matches!(ch.recv()?, Message::Ping), "Ожидался сигнал связи");
        let mut s = shared.lock().unwrap();
        if let Some(p) = s.peers.get_mut(id).filter(|p| p.session == session) {
            p.online = accepted;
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
    loop {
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
                        s.peers.remove(&id);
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
    ch.send(&Message::Hello { name, enrolled })?;
    loop {
        let response = ch.recv()?;
        let interval = {
            let mut s = shared.lock().unwrap();
            if s.selected.as_ref() != Some(&peer.id) {
                return Ok(());
            }
            s.error.clear();
            match response {
                Message::Waiting if !enrolled => peer.code = Some(ch.code.clone()),
                Message::Accepted { name } => {
                    let name = wire::name(&name)?;
                    if !enrolled {
                        s.trust(&peer.id, &name)?;
                        enrolled = true;
                    }
                    peer.name = name;
                    peer.online = true;
                    peer.code = None;
                    s.notice.clear();
                }
                Message::Pong if peer.online => {}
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
        ch.send(&Message::Ping)?;
        sleep(interval);
    }
}
