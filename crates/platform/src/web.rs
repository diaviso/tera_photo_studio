//! Une demande HTTPS, par la bibliothèque réseau de Windows : son chiffrement, ses certificats
//! et le serveur mandataire de l'ordinateur. Ni témoin (cookie), ni identifiant, ni redirection
//! suivie : le cœur décide de chaque adresse.

use std::ffi::c_void;
use std::io::{self, ErrorKind, Read};
use std::ptr::null_mut;

use windows::Win32::Networking::WinHttp::*;
use windows::core::{PCWSTR, w};

use crate::wide;

/// Le même pour tout le monde : il ne dit rien de l'ordinateur ni de la version.
const AGENT: PCWSTR = w!("TeraPhoto");
const ACCEPT_ALL: &str = "Accept: */*\r\nAccept-Encoding: identity\r\n";
const CONNECT_MS: i32 = 15_000;
const ANSWER_MS: i32 = 30_000;
const MAX_HEADERS: u32 = 64 << 10;

/// Une poignée de Windows, refermée une seule fois.
struct Handle(*mut c_void);

// SAFETY: une poignée WinHTTP n'est liée à aucun fil ; elle n'a ici qu'un propriétaire.
unsafe impl Send for Handle {}

impl Handle {
    fn new(raw: *mut c_void) -> io::Result<Self> {
        if raw.is_null() {
            return Err(refused(windows::core::Error::from_thread()));
        }
        Ok(Self(raw))
    }

    fn set(&self, option: u32, value: u32) -> io::Result<()> {
        // SAFETY: poignée ouverte ; Windows copie ces quatre octets.
        unsafe { WinHttpSetOption(Some(self.0), option, Some(&value.to_ne_bytes())) }
            .map_err(refused)
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: poignée ouverte par `new`, jamais refermée ailleurs.
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

/// Erreurs de Windows utiles au cœur : délai passé, site pas sûr, liaison coupée.
fn refused(e: windows::core::Error) -> io::Error {
    let kind = match e.code().0.cast_unsigned() & 0xffff {
        12_002 => ErrorKind::TimedOut,
        // Certificat faux, périmé, d'un autre site, ou chiffrement trop ancien.
        12_037 | 12_038 | 12_044 | 12_045 | 12_157 | 12_169 | 12_170 | 12_175 | 12_179 => {
            ErrorKind::InvalidData
        }
        _ => ErrorKind::NotConnected,
    };
    kind.into()
}

/// Réponse d'un serveur. Rien n'en est cru : le cœur contrôle chaque champ.
pub struct Reply {
    pub status: u16,
    pub location: Option<String>,
    pub etag: Option<String>,
    pub length: Option<u64>,
    pub range: Option<String>,
    pub body: Body,
}

/// Contenu, dans l'ordre d'arrivée.
pub struct Body {
    request: Handle,
    // Refermées après la demande qu'elles portent.
    _connection: Handle,
    _session: Handle,
}

impl Read for Body {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let (wanted, mut got) = (buffer.len().min(1 << 20) as u32, 0u32);
        // SAFETY: `buffer` a au moins `wanted` octets ; la demande est ouverte.
        unsafe {
            let into = buffer.as_mut_ptr().cast::<c_void>();
            WinHttpReadData(self.request.0, into, wanted, &raw mut got).map_err(refused)?;
        }
        Ok(got as usize)
    }
}

/// Texte d'un en-tête, s'il est présent, court et lisible.
fn header(request: &Handle, which: u32) -> Option<String> {
    let mut buffer = vec![0u16; 8192];
    let mut bytes = (buffer.len() * 2) as u32;
    // SAFETY: `bytes` annonce la taille réelle du tampon ; aucun index demandé.
    unsafe {
        let into = Some(buffer.as_mut_ptr().cast::<c_void>());
        let size = &raw mut bytes;
        WinHttpQueryHeaders(request.0, which, PCWSTR::null(), into, size, null_mut()).ok()?;
    }
    String::from_utf16(buffer.get(..bytes as usize / 2)?).ok()
}

struct Place<'a> {
    host: &'a str,
    port: u16,
    secure: bool,
}

/// Demande `target` à ce site, en HTTPS. `from` reprend un fichier déjà commencé, seulement s'il
/// porte encore cette marque `etag`.
pub fn get(host: &str, target: &str, from: u64, etag: Option<&str>) -> io::Result<Reply> {
    let place = Place {
        host,
        port: 443,
        secure: true,
    };
    ask(&place, target, from, etag)
}

fn ask(place: &Place<'_>, target: &str, from: u64, etag: Option<&str>) -> io::Result<Reply> {
    let plain = |t: &str| t.len() < 8000 && t.bytes().all(|b| (0x21..0x7f).contains(&b));
    if !plain(place.host) || !target.starts_with('/') || !plain(target) || !etag.is_none_or(plain) {
        return Err(ErrorKind::InvalidInput.into());
    }
    let (host, path) = (wide(place.host)?, wide(target)?);
    // SAFETY: textes terminés par zéro et vivants pendant chaque appel ; chaque poignée est
    // contrôlée puis possédée par `Handle`.
    unsafe {
        let none = PCWSTR::null();
        let proxy = WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY;
        let session = Handle::new(WinHttpOpen(AGENT, proxy, none, none, 0))?;
        WinHttpSetTimeouts(session.0, CONNECT_MS, CONNECT_MS, ANSWER_MS, ANSWER_MS)
            .map_err(refused)?;
        let modern = WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2 | WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3;
        session.set(WINHTTP_OPTION_SECURE_PROTOCOLS, modern)?;
        let connection = WinHttpConnect(session.0, PCWSTR(host.as_ptr()), place.port, 0);
        let connection = Handle::new(connection)?;
        let mut flags = WINHTTP_FLAG_ESCAPE_DISABLE;
        if place.secure {
            flags = WINHTTP_OPEN_REQUEST_FLAGS(flags.0 | WINHTTP_FLAG_SECURE.0);
        }
        let path = PCWSTR(path.as_ptr());
        let any = std::ptr::null();
        let request = WinHttpOpenRequest(connection.0, w!("GET"), path, none, none, any, flags);
        let request = Handle::new(request)?;
        let without =
            WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_AUTHENTICATION;
        request.set(WINHTTP_OPTION_DISABLE_FEATURE, without)?;
        request.set(
            WINHTTP_OPTION_REDIRECT_POLICY,
            WINHTTP_OPTION_REDIRECT_POLICY_NEVER,
        )?;
        request.set(
            WINHTTP_OPTION_AUTOLOGON_POLICY,
            WINHTTP_AUTOLOGON_SECURITY_LEVEL_HIGH,
        )?;
        request.set(WINHTTP_OPTION_MAX_RESPONSE_HEADER_SIZE, MAX_HEADERS)?;
        let mut headers = ACCEPT_ALL.to_owned();
        if from > 0
            && let Some(etag) = etag
        {
            headers.push_str(&format!("Range: bytes={from}-\r\nIf-Range: {etag}\r\n"));
        }
        let headers: Vec<u16> = headers.encode_utf16().collect();
        WinHttpSendRequest(request.0, Some(&headers), None, 0, 0, 0).map_err(refused)?;
        WinHttpReceiveResponse(request.0, null_mut()).map_err(refused)?;
        let status = header(&request, WINHTTP_QUERY_STATUS_CODE);
        let status = status.and_then(|s| s.parse().ok());
        Ok(Reply {
            status: status.ok_or(ErrorKind::NotConnected)?,
            location: header(&request, WINHTTP_QUERY_LOCATION),
            etag: header(&request, WINHTTP_QUERY_ETAG),
            length: header(&request, WINHTTP_QUERY_CONTENT_LENGTH).and_then(|l| l.parse().ok()),
            range: header(&request, WINHTTP_QUERY_CONTENT_RANGE),
            body: Body {
                request,
                _connection: connection,
                _session: session,
            },
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::io::{BufRead, BufReader, Write};
    use std::net::{TcpListener, TcpStream};
    use std::thread::{self, JoinHandle};

    use super::*;

    /// Répond une fois, sur cet ordinateur seulement, et rend la demande reçue.
    fn serve(answer: &'static str) -> (u16, JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let thread = thread::spawn(move || {
            let (stream, _): (TcpStream, _) = listener.accept().unwrap();
            let lines = BufReader::new(&stream).lines();
            let asked: Vec<String> = lines
                .map_while(Result::ok)
                .take_while(|l| !l.is_empty())
                .collect();
            let _ = (&stream).write_all(answer.as_bytes());
            asked
        });
        (port, thread)
    }

    fn here(port: u16, secure: bool) -> Place<'static> {
        Place {
            host: "127.0.0.1",
            port,
            secure,
        }
    }

    #[test]
    fn a_request_says_nothing_about_the_computer() {
        let answer = "HTTP/1.1 206 Partial Content\r\nETag: \"abc\"\r\nContent-Length: 4\r\n\
                      Content-Range: bytes 6-9/10\r\nSet-Cookie: a=b\r\n\r\nsuit";
        let (port, asked) = serve(answer);
        let mut reply = ask(&here(port, false), "/a?b=%20c", 6, Some("\"abc\"")).unwrap();
        assert_eq!((reply.status, reply.length), (206, Some(4)));
        assert_eq!(reply.etag.as_deref(), Some("\"abc\""));
        assert_eq!(reply.range.as_deref(), Some("bytes 6-9/10"));
        let mut body = String::new();
        reply.body.read_to_string(&mut body).unwrap();
        assert_eq!(body, "suit");
        let mut asked = asked.join().unwrap();
        assert_eq!(asked.remove(0), "GET /a?b=%20c HTTP/1.1");
        asked.sort();
        let expected = [
            "Accept-Encoding: identity",
            "Accept: */*",
            "Connection: Keep-Alive",
            &format!("Host: 127.0.0.1:{port}"),
            "If-Range: \"abc\"",
            "Range: bytes=6-",
            "User-Agent: TeraPhoto",
        ];
        assert_eq!(asked, expected);
    }

    #[test]
    fn a_redirection_is_reported_and_never_followed() {
        let answer = "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:1/piege\r\n\
                      Content-Length: 0\r\n\r\n";
        let (port, asked) = serve(answer);
        let reply = ask(&here(port, false), "/", 0, None).unwrap();
        assert_eq!(reply.status, 302);
        assert_eq!(reply.location.as_deref(), Some("http://127.0.0.1:1/piege"));
        assert_eq!(asked.join().unwrap().len(), 6);
    }

    #[test]
    fn a_site_without_encryption_or_with_a_hostile_address_is_refused() {
        let (port, _asked) = serve("HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n");
        assert!(ask(&here(port, true), "/", 0, None).is_err());
        for target in ["a", "/a b", "/a\r\nHost: autre", "/é"] {
            let refused = ask(&here(port, false), target, 0, None).err().unwrap();
            assert_eq!(refused.kind(), ErrorKind::InvalidInput);
        }
        let split = ask(&here(port, false), "/", 1, Some("\"a\"\r\nX: y"));
        assert_eq!(split.err().unwrap().kind(), ErrorKind::InvalidInput);
    }

    #[test]
    fn a_cut_answer_is_seen() {
        let (port, _asked) = serve("HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\nabc");
        let mut reply = ask(&here(port, false), "/", 0, None).unwrap();
        let mut body = Vec::new();
        let done = reply.body.read_to_end(&mut body);
        assert!(done.is_err() || body.len() < 10);
    }
}
