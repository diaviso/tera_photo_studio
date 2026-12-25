//! Téléchargement d'un fichier de taille connue : adresses contrôlées, reprise, limites.
//!
//! Un fil à part parle au serveur ; celui qui écrit le fichier reste libre de s'arrêter à tout
//! instant, même si le serveur se tait.

use std::fs::{self, File};
use std::io::{self, ErrorKind, Read, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{RecvTimeoutError, SyncSender, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

use tp_protocol::common::ErrorCode;

use super::address::Address;
use crate::fault::{Fault, Result};

/// Réponse d'un serveur. Rien n'en est cru.
pub struct Reply {
    pub status: u16,
    pub location: Option<String>,
    pub etag: Option<String>,
    pub length: Option<u64>,
    pub range: Option<String>,
    pub body: Box<dyn Read + Send>,
}

/// Une demande HTTPS, sans suivre de redirection. `from` et `etag` reprennent un fichier
/// commencé.
pub trait Web: Send + Sync {
    fn get(&self, host: &str, target: &str, from: u64, etag: Option<&str>) -> io::Result<Reply>;
}

/// La bibliothèque réseau de Windows.
pub struct Internet;

impl Web for Internet {
    fn get(&self, host: &str, target: &str, from: u64, etag: Option<&str>) -> io::Result<Reply> {
        let r = tp_platform::web::get(host, target, from, etag)?;
        Ok(Reply {
            status: r.status,
            location: r.location,
            etag: r.etag,
            length: r.length,
            range: r.range,
            body: Box::new(r.body),
        })
    }
}

/// Liaison coupée ou site occupé : ce qui est reçu est gardé, et l'on peut reprendre.
pub const NETWORK: Fault = Fault::new(ErrorCode::Network, "models.network");
const UNSAFE: Fault = Fault::new(ErrorCode::Network, "models.unsafe_site");
const ELSEWHERE: Fault = Fault::new(ErrorCode::PermissionDenied, "models.address_refused");
const GONE: Fault = Fault::new(ErrorCode::NotFound, "models.gone");
const CLOSED: Fault = Fault::new(ErrorCode::PermissionDenied, "models.site_refused");
const NONSENSE: Fault = Fault::new(ErrorCode::Network, "models.site_answer");
pub const WRONG: Fault = Fault::new(ErrorCode::InvalidInput, "models.wrong_content");

const REDIRECTIONS: usize = 5;
const TRIES: u32 = 3;
const PIECE: usize = 256 << 10;

enum Word {
    /// Le contenu commence à cet octet.
    Start(u64, Option<String>),
    Bytes(Vec<u8>),
    End,
    Failed(Fault),
}

struct Wanted {
    start: Address,
    size: u64,
    from: u64,
    etag: Option<String>,
}

fn told(e: &io::Error) -> Fault {
    if e.kind() == ErrorKind::InvalidData {
        UNSAFE
    } else {
        NETWORK
    }
}

/// Suit les renvois permis jusqu'au fichier, et contrôle la réponse avant d'en lire un octet.
fn reach(web: &dyn Web, w: &Wanted) -> Result<(u64, Reply)> {
    let (mut from, mut at) = (w.from, w.start.clone());
    for _ in 0..=REDIRECTIONS {
        let etag = w.etag.as_deref().filter(|_| from > 0);
        let reply = web.get(&at.host, &at.target, from, etag);
        let reply = reply.map_err(|e| told(&e))?;
        let begins = match reply.status {
            200 => 0,
            206 if from > 0 => {
                let range = format!("bytes {from}-{}/{}", w.size - 1, w.size);
                if reply.range.as_deref() != Some(&range) {
                    return Err(NONSENSE);
                }
                from
            }
            // Notre début ne lui convient plus : tout reprendre.
            416 if from > 0 => {
                (from, at) = (0, w.start.clone());
                continue;
            }
            301 | 302 | 303 | 307 | 308 => {
                let next = reply.location.ok_or(NONSENSE)?;
                at = at.follow(&next).ok_or(ELSEWHERE)?;
                continue;
            }
            404 | 410 => return Err(GONE),
            401 | 403 | 451 => return Err(CLOSED),
            408 | 429 | 500..=599 => return Err(NETWORK),
            _ => return Err(NONSENSE),
        };
        if reply.length.is_some_and(|l| l != w.size - begins) {
            return Err(WRONG);
        }
        return Ok((begins, reply));
    }
    Err(ELSEWHERE)
}

/// Marque sûre d'une version du fichier : les marques « faibles » ne permettent pas de reprendre.
fn strong(etag: Option<String>) -> Option<String> {
    let plain = |t: &String| t.len() <= 200 && t.bytes().all(|b| (0x21..0x7f).contains(&b));
    etag.filter(|t| t.starts_with('"') && t.ends_with('"') && t.len() > 2 && plain(t))
}

fn talk(web: &dyn Web, w: &Wanted, send: &SyncSender<Word>) {
    let (begins, reply) = match reach(web, w) {
        Ok(found) => found,
        Err(e) => {
            let _ = send.send(Word::Failed(e));
            return;
        }
    };
    if send.send(Word::Start(begins, strong(reply.etag))).is_err() {
        return;
    }
    let mut body = reply.body;
    loop {
        let mut piece = vec![0; PIECE];
        let word = match body.read(&mut piece) {
            Ok(0) => Word::End,
            Ok(n) => {
                piece.truncate(n);
                Word::Bytes(piece)
            }
            Err(e) => Word::Failed(told(&e)),
        };
        let last = !matches!(word, Word::Bytes(_));
        if send.send(word).is_err() || last {
            return;
        }
    }
}

/// Un téléchargement, et ce que son demandeur veut en savoir.
pub struct Fetch<'a> {
    pub web: &'a Arc<dyn Web>,
    pub url: &'a str,
    pub size: u64,
    pub part: &'a Path,
    /// Marque du fichier commencé.
    pub etag: Option<String>,
    pub stopped: &'a dyn Fn() -> bool,
    /// Enregistre la marque avant le premier octet.
    pub mark: &'a mut dyn FnMut(Option<&str>) -> Result<()>,
    pub progress: &'a mut dyn FnMut(u64),
}

impl Fetch<'_> {
    /// Rend la main quand le fichier est complet. Son contenu reste à vérifier.
    pub fn run(&mut self) -> Result<()> {
        let mut tried = 0;
        loop {
            let done = self.attempt();
            tried += 1;
            if done.as_ref().err() != Some(&NETWORK) || tried == TRIES {
                return done;
            }
            let (since, wait) = (Instant::now(), Duration::from_millis(250 << (2 * tried)));
            while since.elapsed() < wait {
                if (self.stopped)() {
                    return Err(Fault::CANCELLED);
                }
                thread::sleep(Duration::from_millis(20));
            }
        }
    }

    fn attempt(&mut self) -> Result<()> {
        let have = fs::metadata(self.part).map_or(0, |m| m.len());
        if have == self.size {
            return Ok(());
        }
        let resumes = self.etag.is_some() && have < self.size;
        let start = Address::parse(self.url).filter(Address::may_start);
        let wanted = Wanted {
            start: start.ok_or(ELSEWHERE)?,
            size: self.size,
            from: if resumes { have } else { 0 },
            etag: self.etag.clone(),
        };
        let (send, receive) = sync_channel(4);
        let web = Arc::clone(self.web);
        thread::spawn(move || talk(web.as_ref(), &wanted, &send));
        let mut file: Option<File> = None;
        let mut got = 0;
        loop {
            if (self.stopped)() {
                return Err(Fault::CANCELLED);
            }
            match receive.recv_timeout(Duration::from_millis(50)) {
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Err(NETWORK),
                Ok(Word::Failed(e)) => return Err(e),
                Ok(Word::Start(from, etag)) => {
                    if from == 0 || etag.is_some() {
                        self.etag = etag;
                        (self.mark)(self.etag.as_deref())?;
                    }
                    let mut options = File::options();
                    let options = options.write(true).create(true).truncate(from == 0);
                    let opened = options.append(from > 0).open(self.part);
                    file = Some(opened?);
                    got = from;
                }
                Ok(Word::Bytes(piece)) => {
                    got += piece.len() as u64;
                    if got > self.size {
                        return Err(WRONG);
                    }
                    file.as_mut().ok_or(NONSENSE)?.write_all(&piece)?;
                    (self.progress)(got);
                }
                Ok(Word::End) if got == self.size => {
                    file.ok_or(NONSENSE)?.sync_all()?;
                    return Ok(());
                }
                Ok(Word::End) => return Err(NETWORK),
            }
        }
    }
}
