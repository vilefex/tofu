//! Loopback HTTP server that hands playlists (and downloaded files) to external players.
//! Remote media is never proxied: players fetch segments straight from YouTube.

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

pub enum Source {
    Remote { url: String, user_agent: &'static str },
    File(PathBuf),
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
            source: Source::Remote {
                url: s.url.clone(),
                user_agent,
            },
            init: s.init?,
            index: s.index?,
            playlist: OnceLock::new(),
        })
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
}

impl Server {
    pub fn start(http: Http) -> Result<Server> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let server = Server {
            port: listener.local_addr()?.port(),
            http,
            sessions: Arc::default(),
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
        for i in 0..session.tracks.len() {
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
            Source::Remote { url, user_agent } => {
                (self.http.get_bytes_range(url, user_agent, start, end)?, url.clone())
            }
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
}

fn send_file(out: &mut &TcpStream, path: PathBuf, range: Option<&str>, head: bool) -> Result<()> {
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    let wanted = range
        .and_then(|r| r.strip_prefix("bytes="))
        .and_then(|r| r.split_once('-'))
        .and_then(|(a, b)| {
            let start: u64 = a.parse().ok()?;
            let end = b.parse().unwrap_or(u64::MAX).min(size.saturating_sub(1));
            (start <= end).then_some((start, end))
        });
    let (start, end, status) = match wanted {
        Some((s, e)) => (s, e, "206 Partial Content"),
        None => (0, size.saturating_sub(1), "200 OK"),
    };
    let length = if size == 0 { 0 } else { end - start + 1 };
    write!(out, "HTTP/1.1 {status}\r\nContent-Type: video/mp4\r\nAccept-Ranges: bytes\r\nContent-Length: {length}\r\nConnection: close\r\n")?;
    if wanted.is_some() {
        write!(out, "Content-Range: bytes {start}-{end}/{size}\r\n")?;
    }
    out.write_all(b"\r\n")?;
    if !head {
        file.seek(SeekFrom::Start(start))?;
        std::io::copy(&mut file.take(length), out)?;
    }
    Ok(())
}
