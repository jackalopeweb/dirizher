use crate::store::Profile;
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use snow::{Builder, HandshakeState, TransportState};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

const MAX_FRAME: usize = 32768;
const SUITE: &str = "Noise_IK_25519_ChaChaPoly_SHA256";

pub fn builder<'a>() -> Result<Builder<'a>> {
    Ok(Builder::new(SUITE.parse()?).prologue(b"dirizher/classroom/1")?)
}
pub fn key(id: &str) -> Result<[u8; 32]> {
    let mut bytes = [0; 32];
    hex::decode_to_slice(id, &mut bytes)?;
    ensure!(bytes != [0; 32], "Пустой ключ");
    Ok(bytes)
}
pub fn name(text: &str) -> Result<String> {
    let value = text.trim();
    ensure!(
        !value.is_empty()
            && value.len() <= 96
            && value
                .chars()
                .all(|c| c.is_alphanumeric() || " ._()-".contains(c)),
        "Некорректное имя ПК"
    );
    Ok(value.to_string())
}

#[derive(Serialize, Deserialize, Debug)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Message {
    Hello {
        name: String,
        enrolled: bool,
    },
    HelloV2 {
        name: String,
        enrolled: bool,
        version: String,
    },
    Update {
        manifest: crate::spec::Signed,
    },
    Ready,
    Failed,
    Waiting,
    Accepted {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tasks: Option<bool>,
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        verifier: Option<String>,
    },
    PinChanged {
        verifier: String,
    },
    Refused,
    Ping,
    Tasks {
        names: Vec<String>,
    },
    Attention {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        power: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        lesson: Option<crate::rules::Rules>,
        on: bool,
        revision: u64,
    },
    Display {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        status: Option<(Option<String>, Vec<String>)>,
        showing: bool,
        released: bool,
        revision: u64,
        names: Option<Vec<String>>,
    },
    Pong,
}

fn read_frame(stream: &mut TcpStream, buf: &mut [u8]) -> Result<usize> {
    let mut size = [0; 2];
    stream.read_exact(&mut size)?;
    let len = u16::from_be_bytes(size) as usize;
    ensure!(
        (16..=buf.len()).contains(&len),
        "Размер пакета вне диапазона"
    );
    stream.read_exact(&mut buf[..len])?;
    Ok(len)
}
fn write_frame(stream: &mut TcpStream, buf: &[u8]) -> Result<()> {
    stream.write_all(&(buf.len() as u16).to_be_bytes())?;
    stream.write_all(buf)?;
    Ok(())
}

pub struct Channel {
    socket: TcpStream,
    transport: TransportState,
    pub peer: String,
    pub code: String,
}

impl Channel {
    pub fn send_package(&mut self, bytes: &[u8]) -> Result<()> {
        let mut frame = vec![0; 32768 + 16];
        for chunk in bytes.chunks(32768) {
            let n = self.transport.write_message(chunk, &mut frame)?;
            write_frame(&mut self.socket, &frame[..n])?;
        }
        Ok(())
    }
    pub fn recv_package(&mut self, size: usize) -> Result<Vec<u8>> {
        ensure!(size <= crate::spec::LIMIT, "Пакет превышает лимит");
        let mut result = Vec::with_capacity(size);
        let mut plain = vec![0; 32768];
        let mut frame = vec![0; 32768 + 16];
        while result.len() < size {
            let n = read_frame(&mut self.socket, &mut frame)?;
            let count = self.transport.read_message(&frame[..n], &mut plain)?;
            ensure!(
                count == (size - result.len()).min(32768),
                "Повреждён фрагмент обновления"
            );
            result.extend_from_slice(&plain[..count]);
        }
        Ok(result)
    }
    pub fn connect(socket: TcpStream, profile: &Profile, teacher: Option<&str>) -> Result<Self> {
        socket.set_nodelay(true)?;
        socket.set_read_timeout(Some(Duration::from_secs(6)))?;
        socket.set_write_timeout(Some(Duration::from_secs(4)))?;
        let b = builder()?.local_private_key(&profile.secret)?;
        let mut state: HandshakeState = if let Some(id) = teacher {
            b.remote_public_key(&key(id)?)?.build_initiator()?
        } else {
            b.build_responder()?
        };
        let mut socket = socket;
        let mut frame = [0; MAX_FRAME];
        let mut payload = [0; MAX_FRAME];
        while !state.is_handshake_finished() {
            if state.is_my_turn() {
                let n = state.write_message(&[], &mut frame)?;
                write_frame(&mut socket, &frame[..n])?;
            } else {
                let n = read_frame(&mut socket, &mut frame)?;
                ensure!(
                    state.read_message(&frame[..n], &mut payload)? == 0,
                    "Лишние данные"
                );
            }
        }
        let peer = hex::encode(
            state
                .get_remote_static()
                .ok_or_else(|| anyhow::anyhow!("Нет ключа"))?,
        );
        if let Some(expected) = teacher {
            ensure!(peer == expected, "Ключ педагога не совпал");
        }
        // Both parties compare a short rendering of the *current* Noise transcript.
        // On reconnect, trust only the entire 32-byte key, never the six digits.
        let prefix = u32::from_be_bytes(state.get_handshake_hash()[..4].try_into()?);
        Ok(Self {
            socket,
            transport: state.into_transport_mode()?,
            peer,
            code: format!("{:06}", prefix % 1_000_000),
        })
    }
    pub fn send(&mut self, msg: &Message) -> Result<()> {
        let mut frame = [0; MAX_FRAME];
        let n = self
            .transport
            .write_message(&serde_json::to_vec(msg)?, &mut frame)?;
        write_frame(&mut self.socket, &frame[..n])
    }
    pub fn recv(&mut self) -> Result<Message> {
        let mut frame = [0; MAX_FRAME];
        let n = read_frame(&mut self.socket, &mut frame)?;
        let mut plain = [0; MAX_FRAME];
        let size = self.transport.read_message(&frame[..n], &mut plain)?;
        Ok(serde_json::from_slice(&plain[..size])?)
    }
}
