use super::*;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, TcpListener};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

fn addr(n: u8) -> Ipv4Addr {
    Ipv4Addr::new(127, 0, 0, n)
}

#[test]
#[ignore = "runs as a subprocess of the reconnect test"]
fn endpoint() {
    let role = if std::env::var("D_ROLE").unwrap() == "teacher" {
        Role::Teacher
    } else {
        Role::Student
    };
    let bind = addr(std::env::var("D_ADDR").unwrap().parse().unwrap());
    let dir = PathBuf::from(std::env::var_os("D_HOME").unwrap());
    let port = std::env::var("D_PORT").unwrap().parse().unwrap();
    let m = Model::new(dir, role, "Test PC".into()).unwrap();
    net::start(
        m.clone(),
        net::Network {
            bind,
            port,
            probes: if bind == addr(5) || bind == addr(6) {
                vec![addr(9)]
            } else {
                vec![addr(2), addr(3)]
            },
        },
    )
    .unwrap();
    for line in std::io::stdin().lock().lines() {
        let line = line.unwrap();
        let mut s = m.lock().unwrap();
        if line != "?" {
            s.apply(serde_json::from_str(&line).unwrap()).unwrap();
        }
        println!("SNAP {}", s.snapshot());
        std::io::stdout().flush().unwrap();
    }
}

struct Endpoint(Child, BufReader<ChildStdout>);
impl Endpoint {
    fn new(home: &std::path::Path, role: &str, ip: u8, port: u16) -> Self {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "tests::endpoint", "--ignored", "--nocapture"])
            .env("D_ROLE", role)
            .env("D_HOME", home)
            .env("D_ADDR", ip.to_string())
            .env("D_PORT", port.to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        Self(child, stdout)
    }
    fn send(&mut self, action: Value) -> Value {
        let input = if action.is_null() {
            "?".to_string()
        } else {
            action.to_string()
        };
        writeln!(self.0.stdin.as_mut().unwrap(), "{input}").unwrap();
        loop {
            let mut line = String::new();
            assert!(
                self.1.read_line(&mut line).unwrap() > 0,
                "child process exited"
            );
            if let Some((_, data)) = line.split_once("SNAP ") {
                return serde_json::from_str(data).unwrap();
            }
        }
    }
    fn wait(&mut self, pred: impl Fn(&Value) -> bool) -> Value {
        let start = Instant::now();
        loop {
            let s = self.send(Value::Null);
            if pred(&s) {
                return s;
            }
            assert!(start.elapsed() < Duration::from_secs(14), "timeout: {s}");
            std::thread::sleep(Duration::from_millis(65));
        }
    }
}
impl Drop for Endpoint {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn reconnect_and_pin() {
    let t = tempfile::tempdir().unwrap();
    let c = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let port = TcpListener::bind((addr(2), 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let mut teacher = Endpoint::new(t.path(), "teacher", 2, port);
    let mut pupil = Endpoint::new(c.path(), "student", 4, port);
    let tid = teacher.send(json!({"action":"open"}))["id"]
        .as_str()
        .unwrap()
        .to_string();
    let sid = pupil.wait(|v| v["peers"][&tid].is_object())["id"]
        .as_str()
        .unwrap()
        .to_string();
    pupil.send(json!({"action":"select","id":tid}));
    let pending = teacher.wait(|v| v["peers"][&sid]["code"].is_string());
    let seen = pupil.wait(|v| v["peers"][&tid]["code"].is_string());
    assert_eq!(seen["peers"][&tid]["code"], pending["peers"][&sid]["code"]);
    assert_eq!(seen["peers"][&tid]["code"].as_str().unwrap().len(), 6);
    assert!(pending["trusted"][&sid].is_null());
    teacher.send(json!({"action":"decide","id":sid,"session":pending["peers"][&sid]["session"],"accept":true}));
    teacher.send(json!({"action":"close"}));
    teacher.wait(|v| v["peers"][&sid]["online"] == true);
    pupil.wait(|v| v["peers"][&tid]["online"] == true);
    println!("Paired once and closed enrollment");
    drop(teacher);
    let start = Instant::now();
    pupil.wait(|v| v["peers"][&tid]["online"] != true);
    println!("Student detected disconnect in {:?}", start.elapsed());
    let mut fake = Endpoint::new(other.path(), "teacher", 2, port);
    let other_id = fake.send(json!({"action":"open"}))["id"].clone();
    assert_ne!(other_id, tid);
    std::thread::sleep(Duration::from_millis(2400));
    assert!(fake.send(Value::Null)["peers"][&sid].is_null());
    assert_eq!(pupil.send(Value::Null)["selected"], tid);
    println!("Different key at previous address was ignored");
    let start = Instant::now();
    let mut teacher = Endpoint::new(t.path(), "teacher", 3, port);
    pupil.wait(|v| v["peers"][&tid]["ip"] == "127.0.0.3" && v["peers"][&tid]["online"] == true);
    teacher.wait(|v| v["peers"][&sid]["online"] == true && v["seconds"] == 0);
    println!("Teacher IP .2 -> .3, reconnected in {:?}", start.elapsed());
    drop(pupil);
    let start = Instant::now();
    let mut pupil = Endpoint::new(c.path(), "student", 5, port);
    teacher.wait(|v| v["peers"][&sid]["ip"] == "127.0.0.5" && v["peers"][&sid]["online"] == true);
    let s = pupil.wait(|v| v["peers"][&tid]["online"] == true);
    assert_eq!(s["trusted"].as_object().unwrap().len(), 1);
    println!("Student IP .4 -> .5, reconnected in {:?}", start.elapsed());
    teacher.send(json!({"action":"forget","id":sid}));
    pupil.wait(|v| v["notice"].as_str().unwrap().contains("удалил"));
    assert!(teacher.send(Value::Null)["peers"][&sid].is_null());
    assert!(pupil.send(Value::Null)["selected"].is_null());
    drop(pupil);
    let mut pupil = Endpoint::new(c.path(), "student", 6, port);
    pupil.send(json!({"action":"address","ip":"127.0.0.3"}));
    pupil.wait(|v| v["error"].as_str().unwrap().contains("Добавить ПК"));
    teacher.send(json!({"action":"open"}));
    pupil.wait(|v| v["peers"][&tid].is_object());
    pupil.send(json!({"action":"select","id":tid}));
    let pending = teacher.wait(|v| v["peers"][&sid]["code"].is_string());
    teacher.send(json!({"action":"decide","id":sid,"session":pending["peers"][&sid]["session"],"accept":true}));
    pupil.wait(|v| v["peers"][&tid]["online"] == true);
    println!("Re-enrolled using manual TCP without UDP");
}

#[test]
fn protects_private_data_and_rejects_stale_ui() {
    let t = tempfile::tempdir().unwrap();
    let model = Model::new(t.path().into(), Role::Teacher, "Test".into()).unwrap();
    let mut m = model.lock().unwrap();
    let data = std::fs::read(t.path().join("profile-v1.dat")).unwrap();
    assert!(serde_json::from_slice::<Value>(&data).is_err());
    assert!(!m.snapshot().contains("secret"));
    let id = hex::encode([42; 32]);
    m.apply(Action::Open).unwrap();
    m.peers.insert(
        id.clone(),
        model::Peer {
            power: None,
            site: None,
            remaining: vec![],
            tasks: None,
            id: id.clone(),
            ip: addr(2),
            name: "Test".into(),
            code: Some("111222".into()),
            session: 3,
            version: None,
            transfer: String::new(),
            capable: false,
            focus: false,
            showing: false,
            revision: 0,
            v2: false,
            seen: Instant::now(),
            online: false,
        },
    );
    assert!(
        m.apply(Action::Decide {
            id: id.clone(),
            session: 2,
            accept: true
        })
        .is_err()
    );
    assert!(m.profile.trusted.is_empty());
    m.apply(Action::Close).unwrap();
    assert!(
        m.apply(Action::Decide {
            id,
            session: 3,
            accept: true
        })
        .is_err()
    );
}
#[test]
fn validation() {
    assert!(wire::name("<img src=x>").is_err());
    assert!(wire::key("abc").is_err());
    assert!(!net::local(Ipv4Addr::new(8, 8, 8, 8)));
    assert!(net::local(Ipv4Addr::new(192, 168, 0, 17)));
}

#[test]
fn thirty_simultaneous_clients() {
    use crate::store::Profile;
    use crate::wire::{Channel, Message};
    use std::{net::TcpStream, sync::mpsc, thread};
    let t = tempfile::tempdir().unwrap();
    let mut profile = Profile::open(t.path()).unwrap();
    let tid = hex::encode(profile.public);
    let mut clients = vec![];
    for i in 1..=30 {
        let name = format!("PC-{i:02}");
        let p = Profile::open(&t.path().join(&name)).unwrap();
        profile.trusted.insert(hex::encode(p.public), name.clone());
        clients.push((name, p));
    }
    profile.save(t.path()).unwrap();
    let port = TcpListener::bind((addr(2), 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let mut teacher = Endpoint::new(t.path(), "teacher", 2, port);
    assert_eq!(teacher.send(Value::Null)["id"], tid);
    let (tx, rx) = mpsc::channel();
    let jobs: Vec<_> = clients
        .into_iter()
        .map(|(name, p)| {
            let tx = tx.clone();
            let tid = tid.clone();
            thread::spawn(move || {
                let socket = TcpStream::connect((addr(2), port)).unwrap();
                let mut ch = Channel::connect(socket, &p, Some(&tid)).unwrap();
                ch.send(&Message::Hello {
                    name,
                    enrolled: true,
                })
                .unwrap();
                assert!(matches!(ch.recv().unwrap(), Message::Accepted { .. }));
                ch.send(&Message::Ping).unwrap();
                assert!(matches!(ch.recv().unwrap(), Message::Pong));
                tx.send(ch).ok().unwrap();
            })
        })
        .collect();
    drop(tx);
    let connected: Vec<_> = rx.into_iter().collect();
    for job in jobs {
        job.join().unwrap();
    }
    assert_eq!(connected.len(), 30);
    let state = teacher.send(Value::Null);
    let cards = state["peers"].as_object().unwrap();
    assert_eq!(cards.len(), 30);
    assert!(cards.values().all(|p| p["online"] == true));
    drop(connected);
    teacher.wait(|v| v["peers"].as_object().unwrap().is_empty());
}
#[test]
fn layout_keeps_empty_seats_and_rejects_duplicate_ids() {
    let temp = tempfile::tempdir().unwrap();
    let new = || Model::new(temp.path().into(), Role::Teacher, "Room".into()).unwrap();
    let id = hex::encode([1; 32]);
    let mut slots = vec![None; 12];
    slots[6] = Some(id.clone());
    {
        let shared = new();
        let mut m = shared.lock().unwrap();
        m.trust(&id, "Desk").unwrap();
        m.apply(Action::Layout {
            cols: 4,
            rows: 3,
            slots: slots.clone(),
        })
        .unwrap();
        slots[0] = Some(id.clone());
        assert!(
            m.apply(Action::Layout {
                cols: 4,
                rows: 3,
                slots
            })
            .is_err()
        );
        assert!(
            m.apply(Action::Power {
                targets: std::collections::BTreeMap::from([(id.clone(), 1)]),
                restart: true
            })
            .is_err()
        );
    }
    let shared = new();
    let mut m = shared.lock().unwrap();
    assert_eq!(
        m.profile.layout.as_ref().unwrap().slots[6],
        Some(id.clone())
    );
    m.apply(Action::Forget { id }).unwrap();
    assert!(
        m.profile
            .layout
            .as_ref()
            .unwrap()
            .slots
            .iter()
            .all(Option::is_none)
    );
}
