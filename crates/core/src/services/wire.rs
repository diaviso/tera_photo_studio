//! Le fil vers l'extérieur : une demande, une réponse bornée, et rien d'autre.
//!
//! Chaque connexion passe par [`Inner::exchange`] : l'interrupteur « local uniquement » y est
//! relu à chaque fois, et la connexion est notée au journal que l'utilisateur peut lire.

use std::io::{self, Read};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

pub use tp_platform::secret::Secret;
pub use tp_platform::web::Lost;
use tp_platform::web::{Order, send};
use tp_protocol::common::ErrorCode;
use tp_protocol::services::NetworkPurpose;

use crate::Inner;
use crate::db::word;
use crate::fault::{Fault, Result};
use crate::time::now_ms;

/// Une demande. La clé voyage à part : elle n'est recopiée nulle part avant l'envoi.
pub struct Ask {
    pub method: &'static str,
    pub host: String,
    pub target: String,
    pub headers: Vec<(&'static str, String)>,
    /// Mot du site devant la clé (`Key`, `Bearer`), et la clé.
    pub access: Option<(&'static str, Arc<Secret>)>,
    pub body: Vec<u8>,
}

/// Début de réponse. Rien n'en est cru.
pub struct Got {
    pub status: u16,
    pub media: Option<String>,
    pub retry_after: Option<String>,
    pub body: Box<dyn Read>,
}

/// Qui porte la demande : la bibliothèque réseau de Windows, ou un petit serveur d'essai.
pub trait Wire: Send + Sync {
    /// Une seule fois, sans suivre de renvoi.
    fn send(&self, ask: &Ask) -> std::result::Result<Got, Lost>;
}

/// Qui garde les clés.
pub trait Vault: Send + Sync {
    fn save(&self, name: &str, secret: &Secret) -> io::Result<()>;
    fn load(&self, name: &str) -> io::Result<Option<Secret>>;
    fn forget(&self, name: &str) -> io::Result<()>;
}

/// Ce que l'application utilise pour sortir de l'ordinateur.
pub struct Outside {
    pub wire: Arc<dyn Wire>,
    pub vault: Arc<dyn Vault>,
    /// Attente entre deux questions au service.
    pub pace: Duration,
}

struct Windows;

const ANSWER_MS: u32 = 60_000;

impl Wire for Windows {
    fn send(&self, ask: &Ask) -> std::result::Result<Got, Lost> {
        let access = ask.access.as_ref();
        let access = access.map(|(word, key)| format!("{word} {}", key.reveal()));
        let mut headers: Vec<(&str, &str)> =
            ask.headers.iter().map(|(n, v)| (*n, v.as_str())).collect();
        headers.extend(access.as_deref().map(|a| ("Authorization", a)));
        let reply = send(&Order {
            method: ask.method,
            host: &ask.host,
            target: &ask.target,
            headers: &headers,
            body: &ask.body,
            answer_ms: ANSWER_MS,
        })?;
        Ok(Got {
            status: reply.status,
            media: reply.media,
            retry_after: reply.retry_after,
            body: Box::new(reply.body),
        })
    }
}

impl Vault for Windows {
    fn save(&self, name: &str, secret: &Secret) -> io::Result<()> {
        tp_platform::secret::save(name, secret)
    }
    fn load(&self, name: &str) -> io::Result<Option<Secret>> {
        tp_platform::secret::load(name)
    }
    fn forget(&self, name: &str) -> io::Result<()> {
        tp_platform::secret::forget(name)
    }
}

impl Outside {
    /// Réseau et coffre de Windows.
    pub fn windows() -> Self {
        Self {
            wire: Arc::new(Windows),
            vault: Arc::new(Windows),
            pace: Duration::from_secs(2),
        }
    }
}

/// Réponse entière.
pub struct Told {
    pub status: u16,
    pub media: String,
    /// Secondes demandées avant un nouvel essai.
    pub retry_after: Option<u64>,
    pub body: Vec<u8>,
}

/// Pourquoi il n'y a pas de réponse entière.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Broken {
    /// L'interrupteur « local uniquement » est actif : rien n'est parti.
    Offline,
    /// Rien n'est parti.
    Never {
        unsafe_site: bool,
    },
    /// Partie, et peut-être reçue.
    Unsure,
    TooLarge,
    /// L'utilisateur annule, ou l'application se ferme.
    Stopped,
}

pub const LOCAL_ONLY: Fault = Fault::new(ErrorCode::ConsentRequired, "services.local_only");
pub const NO_ANSWER: Fault = Fault::new(ErrorCode::Network, "services.no_answer");

impl From<Broken> for Fault {
    fn from(b: Broken) -> Self {
        match b {
            Broken::Offline => LOCAL_ONLY,
            Broken::Never { unsafe_site: true } => {
                Self::new(ErrorCode::Network, "services.unsafe_site")
            }
            Broken::Never { .. } => Self::new(ErrorCode::Network, "services.unreachable"),
            Broken::Unsure => NO_ANSWER,
            Broken::TooLarge => Self::new(ErrorCode::Network, "services.answer_too_large"),
            Broken::Stopped => Self::CANCELLED,
        }
    }
}

/// Bornes d'une réponse.
pub struct Limits<'a> {
    pub bytes: usize,
    pub time: Duration,
    /// Arrête d'attendre. La demande déjà partie n'est pas rappelée pour autant.
    pub stopped: &'a dyn Fn() -> bool,
    /// Vrai quand ce qui est déjà reçu suffit, pour une réponse qui ne se ferme pas.
    pub enough: Option<Enough>,
}

/// Ce qui est déjà reçu suffit-il ?
type Enough = fn(&[u8]) -> bool;

/// Envoie et lit tout, dans un fil à part.
fn carry(
    wire: &dyn Wire,
    ask: &Ask,
    (most, enough): (usize, Option<Enough>),
    abandoned: &AtomicBool,
) -> std::result::Result<Told, Broken> {
    let mut got = wire.send(ask).map_err(|l| match l {
        Lost::Never { unsafe_site } => Broken::Never { unsafe_site },
        Lost::Unsure => Broken::Unsure,
    })?;
    let mut body = Vec::new();
    let mut piece = vec![0; 64 << 10];
    loop {
        if abandoned.load(Ordering::SeqCst) {
            return Err(Broken::Stopped);
        }
        let read = got.body.read(&mut piece).map_err(|_| Broken::Unsure)?;
        let Some(fresh) = piece.get(..read).filter(|p| !p.is_empty()) else {
            break;
        };
        if body.len() + fresh.len() > most {
            return Err(Broken::TooLarge);
        }
        body.extend_from_slice(fresh);
        if enough.is_some_and(|done| done(&body)) {
            break;
        }
    }
    let media = got.media.unwrap_or_default().to_ascii_lowercase();
    Ok(Told {
        status: got.status,
        media: media.split(';').next().unwrap_or("").trim().to_owned(),
        // Une date est aussi permise par la norme : elle est ignorée, l'attente devient la nôtre.
        retry_after: got.retry_after.and_then(|t| t.trim().parse().ok()),
        body,
    })
}

const KEPT_USES: i64 = 2000;

impl Inner {
    /// L'accès à l'extérieur, s'il est permis en ce moment.
    pub fn reach_out(&self) -> Result<&Outside> {
        if !self.online() {
            return Err(LOCAL_ONLY);
        }
        let absent = Fault::new(ErrorCode::EngineUnavailable, "services.unavailable");
        self.config.outside.as_ref().ok_or(absent)
    }

    /// Une demande, une réponse. L'interrupteur est relu ici : aucune connexion ne le contourne.
    pub fn exchange(
        &self,
        purpose: NetworkPurpose,
        ask: Ask,
        limits: &Limits<'_>,
    ) -> std::result::Result<Told, Broken> {
        let outside = self.reach_out().map_err(|_| Broken::Offline)?;
        let wire = Arc::clone(&outside.wire);
        let (host, sent) = (ask.host.clone(), ask.body.len());
        let (most, enough) = (limits.bytes, limits.enough);
        let abandoned = Arc::new(AtomicBool::new(false));
        let (give, take) = sync_channel(1);
        let started = Instant::now();
        let theirs = Arc::clone(&abandoned);
        thread::spawn(move || {
            let told = carry(wire.as_ref(), &ask, (most, enough), &theirs);
            let _ = give.send(told);
        });
        let told = loop {
            match take.recv_timeout(Duration::from_millis(50)) {
                Ok(told) => break told,
                Err(RecvTimeoutError::Disconnected) => break Err(Broken::Unsure),
                Err(RecvTimeoutError::Timeout) if (limits.stopped)() => {
                    break Err(Broken::Stopped);
                }
                Err(RecvTimeoutError::Timeout) if started.elapsed() > limits.time => {
                    break Err(Broken::Unsure);
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
        };
        abandoned.store(true, Ordering::SeqCst);
        let status = told.as_ref().ok().map(|t| t.status);
        let received = told.as_ref().map_or(0, |t| t.body.len());
        let elapsed = started.elapsed().as_millis() as u64;
        let noted = self.db(|db| {
            db.execute(
                "INSERT INTO network_uses(at, host, purpose, status, sent_bytes, received_bytes,
                   elapsed_ms) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                (
                    now_ms(),
                    host,
                    word(&purpose),
                    status,
                    sent as u64,
                    received as u64,
                    elapsed,
                ),
            )?;
            let sql =
                "DELETE FROM network_uses WHERE seq <= (SELECT max(seq) FROM network_uses) - ?1";
            db.execute(sql, [KEPT_USES])?;
            Ok(())
        });
        if let Err(e) = noted {
            self.write_log("services.log", e.key);
        }
        told
    }
}

/// Lit du base64 ordinaire. `None` : ce n'en est pas.
pub fn from_base64(text: &str) -> Option<Vec<u8>> {
    let text = text.as_bytes();
    if !text.len().is_multiple_of(4) {
        return None;
    }
    let padding = text.iter().rev().take_while(|b| **b == b'=').count();
    if padding > 2 {
        return None;
    }
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut held, mut bits) = (0u32, 0);
    for b in text.get(..text.len() - padding)? {
        let six = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        held = held << 6 | u32::from(six);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((held >> bits) as u8);
            held &= (1 << bits) - 1;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_is_read_back() {
        for (text, bytes) in [
            ("", &b""[..]),
            ("Zg==", b"f"),
            ("Zm8=", b"fo"),
            ("Zm9v", b"foo"),
            ("++//", &[0xfb, 0xef, 0xff]),
        ] {
            assert_eq!(from_base64(text).as_deref(), Some(bytes));
        }
        for bad in ["Z", "Zg=", "Z===", "Zm9\n", "Zm9v Zm9v", "é=="] {
            assert_eq!(from_base64(bad), None, "{bad}");
        }
    }
}
