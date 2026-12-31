//! Loopback HTTP server that hands playlists (and downloaded files) to external players.
//! Media is fetched by players straight from YouTube, or relayed when the session asks for
//! it: then the right headers are sent, ranges stay small and expired URLs are renewed.

use crate::error::{Error, Result};
use crate::hls::{self, SubtitleEntry};
use crate::http::Http;
use crate::mp4;
use crate::subtitles;
use crate::video::{ByteRange, Stream};
use std::collections::HashMap;
use std::fs::File;
use std::hash::{BuildHasher, Hasher, RandomState};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

const MAX_SESSIONS: usize = 8;
/// Size of one upstream request of a relayed stream.
const RELAY_CHUNK: u64 = 2 * 1024 * 1024;
const RELAY_ATTEMPTS: u32 = 4;

/// Stream key to a fresh `(url, user agent, size)`.
pub type Renew = Box<dyn Fn(&str) -> Result<(String, &'static str, u64)> + Send + Sync>;

pub enum Source {
    Remote(Remote),
    File(PathBuf),
}

pub struct Remote {
    /// `(url, user agent)`; replaced when a relayed URL is renewed.
    current: Mutex<(String, &'static str)>,
    key: String,
    /// Zero when unknown.
    size: u64,
    mime: &'static str,
}

impl Remote {
    fn new(s: &Stream, user_agent: &'static str) -> Remote {
        Remote {
            current: Mutex::new((s.url.clone(), user_agent)),
            key: s.key(),
            size: s.size,
            mime: match (s.has_video, s.container.as_str()) {
                (true, "webm") => "video/webm",
                (false, "webm") => "audio/webm",
                (false, _) => "audio/mp4",
                _ => "video/mp4",
            },
        }
    }

    fn current(&self) -> (String, &'static str) {
        self.current.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

pub struct Track {
    pub source: Source,
    pub init: ByteRange,
    pub index: ByteRange,
    playlist: OnceLock<String>,
}

impl Track {
    pub fn remote(s: &Stream, user_agent: &'static str) -> Option<Track> {
        Some(Track {
            source: Source::Remote(Remote::new(s, user_agent)),
            init: s.init?,
            index: s.index?,
            playlist: OnceLock::new(),
        })
    }

    /// A whole stream served as one file; only for relayed sessions.
    pub fn direct(s: &Stream, user_agent: &'static str) -> Track {
        Track {
            source: Source::Remote(Remote::new(s, user_agent)),
            init: ByteRange::default(),
            index: ByteRange::default(),
            playlist: OnceLock::new(),
        }
    }

    /// Reads the ranges from a downloaded fragmented MP4.
    pub fn file(path: PathBuf) -> Result<Track> {
        let boxes = mp4::top_level(&mut File::open(&path)?)?;
        let find = |k: &[u8; 4]| {
            boxes
                .iter()
                .find(|b| &b.kind == k)
                .ok_or_else(|| Error::Invalid("file has no segment index".into()))
        };
        let moov = find(b"moov")?;
        let sidx = find(b"sidx")?;
        Ok(Track {
            init: ByteRange {
                start: 0,
                end: moov.offset + moov.size - 1,
            },
            index: ByteRange {
                start: sidx.offset,
                end: sidx.offset + sidx.size - 1,
            },
            source: Source::File(path),
            playlist: OnceLock::new(),
        })
    }
}

pub enum SubtitleSource {
    Remote(String),
    File(PathBuf),
}

pub struct Session {
    /// `None` for sessions that only serve subtitles.
    pub master: Option<String>,
    pub tracks: Vec<Track>,
    pub subtitles: Vec<(SubtitleEntry, SubtitleSource)>,
    pub duration: u64,
    /// Set to relay remote tracks through this server.
    pub relay: Option<Renew>,
}

#[derive(Default)]
struct Sessions {
    order: Vec<String>,
    map: HashMap<String, Arc<Session>>,
}

#[derive(Clone)]
pub struct Server {
    port: u16,
    http: Http,
    sessions: Arc<Mutex<Sessions>>,
    renewing: Arc<Mutex<()>>,
}

impl Server {
    pub fn start(http: Http) -> Result<Server> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let server = Server {
            port: listener.local_addr()?.port(),
            http,
            sessions: Arc::default(),
            renewing: Arc::default(),
        };
        let worker = server.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let server = worker.clone();
                std::thread::spawn(move || {
                    let _ = server.handle(stream);
                });
            }
        });
        Ok(server)
    }

    /// Registers a session and returns its base URL (ending in `/`).
    pub fn publish(&self, session: Session) -> String {
        let mut hasher = RandomState::new().build_hasher();
        hasher.write_u16(self.port);
        let token = format!("{:016x}", hasher.finish());
        let session = Arc::new(session);
        {
            let mut sessions = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
            sessions.map.insert(token.clone(), session.clone());
            sessions.order.push(token.clone());
            if sessions.order.len() > MAX_SESSIONS {
                let old = sessions.order.remove(0);
                sessions.map.remove(&old);
            }
        }
        // Build media playlists right away: iOS suspends us shortly after the player opens.
        let base = format!("http://127.0.0.1:{}/{token}/", self.port);
        let playlists = if session.master.is_some() {
            session.tracks.len()
        } else {
            0
        };
        for i in 0..playlists {
            let (server, session, base) = (self.clone(), session.clone(), base.clone());
            std::thread::spawn(move || {
                let _ = server.playlist(&session, &base, i);
            });
        }
        base
    }

    fn playlist(&self, session: &Session, base: &str, i: usize) -> Result<String> {
        let track = session.tracks.get(i).ok_or(Error::Status(404))?;
        if let Some(p) = track.playlist.get() {
            return Ok(p.clone());
        }
        let ByteRange { start, end } = track.index;
        if end < start || end - start > 4 * 1024 * 1024 {
            return Err(Error::Invalid("bad index range".into()));
        }
        let (index, url) = match &track.source {
            Source::Remote(remote) => match &session.relay {
                Some(renew) => (self.fetch(remote, renew, start, end)?, format!("{base}r/{i}.mp4")),
                None => {
                    let (url, user_agent) = remote.current();
                    (self.http.get_bytes_range(&url, user_agent, start, end)?, url)
                }
            },
            Source::File(path) => {
                let mut file = File::open(path)?;
                file.seek(SeekFrom::Start(start))?;
                let mut buf = vec![0; (end - start + 1) as usize];
                file.read_exact(&mut buf)?;
                (buf, format!("{base}f/{i}.mp4"))
            }
        };
        let segments = mp4::parse_sidx(&index, start)?;
        let playlist = hls::media(&url, track.init, &segments);
        Ok(track.playlist.get_or_init(|| playlist).clone())
    }

    /// One upstream range, renewing the URL when YouTube stops accepting it.
    /// May return less than asked for, never nothing.
    fn fetch(&self, remote: &Remote, renew: &Renew, start: u64, end: u64) -> Result<Vec<u8>> {
        let mut attempt = 0;
        loop {
            attempt += 1;
            let (url, user_agent) = remote.current();
            let error = match self.http.get_bytes_range(&url, user_agent, start, end) {
                Ok(data) if !data.is_empty() => return Ok(data),
                Ok(_) => Error::Network("empty answer".into()),
                Err(e) => e,
            };
            if attempt >= RELAY_ATTEMPTS {
                return Err(error);
            }
            // A broken connection is retried once as is; a refusal needs a new URL.
            if matches!(error, Error::Status(_)) || attempt > 1 {
                self.renew(remote, renew, &url);
            }
            std::thread::sleep(Duration::from_millis(250 * u64::from(attempt)));
        }
    }

    fn renew(&self, remote: &Remote, renew: &Renew, stale: &str) {
        // Parallel tracks fail together: only one of them should ask YouTube.
        let _one = self.renewing.lock().unwrap_or_else(|e| e.into_inner());
        if remote.current().0 != stale {
            return;
        }
        if let Ok((url, user_agent, size)) = renew(&remote.key) {
            // Byte offsets are only valid for the very same file.
            if remote.size == 0 || size == 0 || size == remote.size {
                *remote.current.lock().unwrap_or_else(|e| e.into_inner()) = (url, user_agent);
            }
        }
    }

    fn relay(&self, out: &mut &TcpStream, session: &Session, i: usize, range: Option<&str>, head: bool) -> Result<()> {
        let (remote, renew) = match (session.tracks.get(i).map(|t| &t.source), &session.relay) {
            (Some(Source::Remote(remote)), Some(renew)) => (remote, renew),
            _ => return status_only(out, "404 Not Found"),
        };
        // Players pause for a long time: do not hang up on them.
        out.set_write_timeout(Some(Duration::from_secs(3600)))?;
        let size = match remote.size {
            0 => {
                let (url, user_agent) = remote.current();
                match self.http.get_range(&url, user_agent, 0, 0) {
                    Ok((_, Some(total))) => total,
                    _ => return status_only(out, "502 Bad Gateway"),
                }
            }
            known => known,
        };
        let wanted = byte_range(range, size);
        if range.is_some() && wanted.is_none() {
            write!(
                out,
                "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{size}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            )?;
            return Ok(());
        }
        let (start, end) = wanted.unwrap_or((0, size - 1));
        // Fetch before answering, so that a dead stream is reported as an error.
        let first = if head {
            Vec::new()
        } else {
            match self.fetch(remote, renew, start, end.min(start + RELAY_CHUNK - 1)) {
                Ok(data) => data,
                Err(_) => return status_only(out, "502 Bad Gateway"),
            }
        };
        media_head(out, remote.mime, wanted, end - start + 1, size)?;
        if head {
            return Ok(());
        }
        out.write_all(&first)?;
        let mut at = start + first.len() as u64;
        while at <= end {
            let data = self.fetch(remote, renew, at, end.min(at + RELAY_CHUNK - 1))?;
            out.write_all(&data)?;
            at += data.len() as u64;
        }
        Ok(())
    }

    fn vtt(&self, source: &SubtitleSource) -> Result<String> {
        match source {
            SubtitleSource::Remote(url) => {
                let body = self.http.get_text(&subtitles::json3_url(url), &[])?;
                Ok(subtitles::to_vtt(&subtitles::parse_json3(&body)?))
            }
            SubtitleSource::File(path) => {
                let text = std::fs::read_to_string(path)?;
                if text.starts_with("WEBVTT") {
                    return Ok(text);
                }
                // SRT: only the decimal separator of the timing lines differs.
                let body: String = text
                    .lines()
                    .map(|l| if l.contains(" --> ") { l.replace(',', ".") } else { l.to_string() } + "\n")
                    .collect();
                Ok(format!("WEBVTT\n\n{body}"))
            }
        }
    }

    fn handle(&self, stream: TcpStream) -> Result<()> {
        stream.set_read_timeout(Some(Duration::from_secs(30)))?;
        stream.set_write_timeout(Some(Duration::from_secs(120)))?;
        let mut reader = BufReader::new(&stream).take(16 * 1024);
        let mut request = String::new();
        reader.read_line(&mut request)?;
        let mut range = None;
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line)? == 0 || line == "\r\n" || line == "\n" {
                break;
            }
            if let Some((name, value)) = line.split_once(':') {
                if name.eq_ignore_ascii_case("range") {
                    range = Some(value.trim().to_string());
                }
            }
        }
        let mut parts = request.split_whitespace();
        let method = parts.next().unwrap_or("");
        let path = parts.next().unwrap_or("").split('?').next().unwrap_or("");
        let head = method == "HEAD";
        let mut out = &stream;
        match self.route(path) {
            Ok(Reply::Text(mime, body)) => {
                write!(
                    out,
                    "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                )?;
                if !head {
                    out.write_all(body.as_bytes())?;
                }
            }
            Ok(Reply::File(path)) => send_file(&mut out, path, range.as_deref(), head)?,
            Ok(Reply::Relay(session, i)) => self.relay(&mut out, &session, i, range.as_deref(), head)?,
            Err(e) => {
                let status = if matches!(e, Error::Status(404)) {
                    "404 Not Found"
                } else {
                    "502 Bad Gateway"
                };
                write!(
                    out,
                    "HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                )?;
            }
        }
        Ok(())
    }

    fn route(&self, path: &str) -> Result<Reply> {
        const M3U8: &str = "application/vnd.apple.mpegurl";
        let (token, rest) = path.trim_start_matches('/').split_once('/').ok_or(Error::Status(404))?;
        let session = self
            .sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .map
            .get(token)
            .cloned();
        let session = session.ok_or(Error::Status(404))?;
        let base = format!("http://127.0.0.1:{}/{token}/", self.port);
        let number = |s: &str| s.parse::<usize>().map_err(|_| Error::Status(404));
        if rest == "master.m3u8" {
            let master = session.master.clone().ok_or(Error::Status(404))?;
            return Ok(Reply::Text(M3U8, master));
        }
        match rest.split_once('/') {
            Some(("r", file)) => {
                let i = number(file.split('.').next().unwrap_or(""))?;
                Ok(Reply::Relay(session, i))
            }
            Some(("m", file)) => {
                let i = number(file.trim_end_matches(".m3u8"))?;
                Ok(Reply::Text(M3U8, self.playlist(&session, &base, i)?))
            }
            Some(("s", file)) => {
                let (name, ext) = file.split_once('.').ok_or(Error::Status(404))?;
                let i = number(name)?;
                let (_, source) = session.subtitles.get(i).ok_or(Error::Status(404))?;
                if ext == "m3u8" {
                    Ok(Reply::Text(M3U8, hls::subtitle(&format!("{i}.vtt"), session.duration)))
                } else {
                    Ok(Reply::Text("text/vtt; charset=utf-8", self.vtt(source)?))
                }
            }
            Some(("f", file)) => match session
                .tracks
                .get(number(file.trim_end_matches(".mp4"))?)
                .map(|t| &t.source)
            {
                Some(Source::File(path)) => Ok(Reply::File(path.clone())),
                _ => Err(Error::Status(404)),
            },
            _ => Err(Error::Status(404)),
        }
    }
}

enum Reply {
    Text(&'static str, String),
    File(PathBuf),
    Relay(Arc<Session>, usize),
}

fn status_only(out: &mut &TcpStream, status: &str) -> Result<()> {
    write!(
        out,
        "HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    )?;
    Ok(())
}

/// A single `bytes=` range: `a-b`, `a-` or the suffix form `-n`.
fn byte_range(header: Option<&str>, size: u64) -> Option<(u64, u64)> {
    let (a, b) = header?.strip_prefix("bytes=")?.split_once('-')?;
    let last = size.checked_sub(1)?;
    if a.is_empty() {
        let n: u64 = b.parse().ok()?;
        return (n > 0).then(|| (size.saturating_sub(n), last));
    }
    let start: u64 = a.parse().ok()?;
    let end = b.parse().unwrap_or(u64::MAX).min(last);
    (start <= end).then_some((start, end))
}

fn media_head(out: &mut &TcpStream, mime: &str, wanted: Option<(u64, u64)>, length: u64, size: u64) -> Result<()> {
    let status = if wanted.is_some() {
        "206 Partial Content"
    } else {
        "200 OK"
    };
    write!(out, "HTTP/1.1 {status}\r\nContent-Type: {mime}\r\nAccept-Ranges: bytes\r\nContent-Length: {length}\r\nConnection: close\r\n")?;
    if let Some((start, end)) = wanted {
        write!(out, "Content-Range: bytes {start}-{end}/{size}\r\n")?;
    }
    out.write_all(b"\r\n")?;
    Ok(())
}

fn send_file(out: &mut &TcpStream, path: PathBuf, range: Option<&str>, head: bool) -> Result<()> {
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    let wanted = byte_range(range, size);
    let (start, end) = wanted.unwrap_or((0, size.saturating_sub(1)));
    let length = if size == 0 { 0 } else { end - start + 1 };
    media_head(out, "video/mp4", wanted, length, size)?;
    if !head {
        file.seek(SeekFrom::Start(start))?;
        std::io::copy(&mut file.take(length), out)?;
    }
    Ok(())
}
