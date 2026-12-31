//! Tofu core. The native apps talk to it through a single JSON function, [`Engine::handle`].

pub mod clients;
pub mod download;
pub mod error;
pub mod hls;
pub mod http;
pub mod innertube;
mod json;
pub mod link;
pub mod mp4;
pub mod mux;
pub mod parse;
pub mod server;
pub mod subtitles;
pub mod video;

use crate::error::{Error, Result};
use crate::http::Http;
use crate::innertube::InnerTube;
use crate::link::Link;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

const CACHE_ENTRIES: usize = 16;

/// Everything known about one video.
#[derive(Default)]
pub struct Resolved {
    pub info: video::Info,
    pub playback: Option<video::Playback>,
    /// Why there are no streams.
    pub error: Option<String>,
}

impl Resolved {
    pub fn streams(&self) -> &[video::Stream] {
        self.playback.as_ref().map_or(&[], |p| &p.streams)
    }

    pub fn subtitles(&self) -> &[video::Subtitle] {
        self.playback.as_ref().map_or(&[], |p| &p.subtitles)
    }

    pub fn stream(&self, key: &str) -> Option<video::Stream> {
        self.streams().iter().find(|s| s.key() == key).cloned()
    }

    pub fn user_agent(&self) -> &'static str {
        self.playback.as_ref().map_or(clients::WEB.user_agent, |p| p.user_agent)
    }
}

/// Metadata and stream resolution with a small in-memory cache.
struct Resolver {
    api: InnerTube,
    cache: Mutex<HashMap<String, (Instant, Arc<Resolved>)>>,
    /// User option, off by default: retry refused videos as an embedded player.
    age_bypass: AtomicBool,
}

impl Resolver {
    fn resolve(&self, id: &str, force: bool) -> Result<Arc<Resolved>> {
        if !link::is_video_id(id) {
            return Err(Error::Invalid("not a video id".into()));
        }
        if !force {
            let cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((until, resolved)) = cache.get(id) {
                if Instant::now() < *until {
                    return Ok(resolved.clone());
                }
            }
        }
        self.api.ensure_visitor();
        let (next, streams) = std::thread::scope(|scope| {
            let next = scope.spawn(|| self.api.next(id));
            let streams = self.streams(id);
            (
                next.join()
                    .unwrap_or_else(|_| Err(Error::Invalid("internal error".into()))),
                streams,
            )
        });

        let mut info = video::Info {
            id: id.to_string(),
            ..Default::default()
        };
        if let Ok(next) = &next {
            video::info_from_next(&mut info, next);
        }
        let (playback, error) = match streams {
            Ok((player, playback)) => {
                video::info_from_player(&mut info, &player);
                (Some(playback), None)
            }
            Err((player, error)) => {
                if let Some(player) = player {
                    video::info_from_player(&mut info, &player);
                }
                (None, Some(error))
            }
        };
        if info.title.is_empty() {
            // Neither request produced metadata: report the underlying problem.
            return Err(match (error, next) {
                (Some(e), _) => Error::Unavailable(e),
                (None, Err(e)) => e,
                _ => Error::Unavailable("video not found".into()),
            });
        }
        if info.thumbnail.is_empty() {
            info.thumbnail = format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg");
        }

        let lifetime = match &playback {
            Some(p) if p.partial => 30,
            Some(p) => p.expires_in.saturating_sub(600).clamp(60, 3600),
            None => 15,
        };
        let resolved = Arc::new(Resolved { info, playback, error });
        let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        if cache.len() >= CACHE_ENTRIES {
            let now = Instant::now();
            cache.retain(|_, (until, _)| *until > now);
            if cache.len() >= CACHE_ENTRIES {
                cache.clear();
            }
        }
        cache.insert(
            id.to_string(),
            (Instant::now() + Duration::from_secs(lifetime), resolved.clone()),
        );
        Ok(resolved)
    }

    fn set_age_bypass(&self, enabled: bool) {
        if self.age_bypass.swap(enabled, Ordering::Relaxed) != enabled {
            self.cache.lock().unwrap_or_else(|e| e.into_inner()).clear();
        }
    }

    /// Walks the client list until one returns URLs that really download.
    #[allow(clippy::type_complexity)]
    fn streams(&self, id: &str) -> std::result::Result<(Value, video::Playback), (Option<Value>, String)> {
        let mut refused = None;
        let mut reason = String::new();
        // URLs that serve the beginning of a file but not its end.
        let mut partial: Option<(Value, video::Playback)> = None;
        let embedded: &[clients::Client] = if self.age_bypass.load(Ordering::Relaxed) {
            clients::EMBEDDED_CLIENTS
        } else {
            &[]
        };
        for (attempt, client) in clients::PLAYER_CLIENTS.iter().chain(embedded).enumerate() {
            let player = match self.api.player(client, id) {
                Ok(p) => p,
                Err(e) => {
                    reason = e.to_string();
                    if matches!(e, Error::Network(_)) {
                        break;
                    }
                    continue;
                }
            };
            if let Some(e) = video::playability_error(&player) {
                // Embedded players fail with their own, less helpful, messages.
                if reason.is_empty() {
                    reason = e;
                }
                refused.get_or_insert(player);
                // The anonymous session may be flagged: try the rest with a new one.
                if attempt == 1 {
                    self.api.reset_visitor();
                    self.api.ensure_visitor();
                }
                continue;
            }
            let mut playback = video::playback(&player, client.user_agent);
            let probes = probes(&playback.streams);
            let answers = |s: &video::Stream, start: u64, end: u64| {
                self.api
                    .http
                    .get_bytes_range(&s.url, client.user_agent, start, end)
                    .is_ok()
            };
            let usable = if probes.is_empty() {
                playback.hls.is_some()
            } else {
                probes.iter().any(|s| answers(s, 0, 1))
            };
            if usable {
                // Gated URLs answer the first bytes and then 403, which players only
                // discover minutes later. Prefer a client whose URLs reach the end.
                if probes.iter().all(|s| s.size < 2 || answers(s, s.size - 2, s.size - 1)) {
                    return Ok((player, playback));
                }
                playback.partial = true;
                match &mut partial {
                    None => partial = Some((player, playback)),
                    // YouTube's own manifest is not gated the same way: keep one around.
                    Some((_, first)) if first.hls.is_none() => first.hls = playback.hls,
                    Some(_) => {}
                }
                continue;
            }
            reason = "YouTube rejected the stream URLs".into();
            refused.get_or_insert(player);
        }
        // Nothing better: partly working URLs still beat an error.
        partial.ok_or((refused, reason))
    }
}

/// The streams players are most likely to open: the best video, the best H.264 video
/// and the best AAC audio. Each one can be gated separately.
fn probes(streams: &[video::Stream]) -> Vec<&video::Stream> {
    let mut out: Vec<&video::Stream> = streams.first().into_iter().collect();
    let h264 = streams.iter().find(|s| s.has_video && s.codecs.starts_with("avc1"));
    let aac = streams.iter().find(|s| !s.has_video && s.container == "mp4");
    for s in h264.into_iter().chain(aac) {
        if !out.iter().any(|o| o.url == s.url) {
            out.push(s);
        }
    }
    out
}

pub struct Engine {
    resolver: Arc<Resolver>,
    downloads: Arc<download::Manager>,
    server: OnceLock<server::Server>,
}

fn arg<'a>(req: &'a Value, name: &str) -> &'a str {
    req[name].as_str().unwrap_or("")
}

fn required<'a>(req: &'a Value, name: &str) -> Result<&'a str> {
    Some(arg(req, name))
        .filter(|v| !v.is_empty())
        .ok_or_else(|| Error::Invalid(format!("missing '{name}'")))
}

impl Engine {
    pub fn new(data_dir: &Path) -> Result<Engine> {
        let http = Http::default();
        let resolver = Arc::new(Resolver {
            api: InnerTube::new(http.clone()),
            cache: Mutex::default(),
            age_bypass: AtomicBool::new(false),
        });
        let for_downloads = resolver.clone();
        let downloads = download::Manager::new(
            data_dir,
            http,
            Box::new(move |id, force| for_downloads.resolve(id, force)),
        )?;
        Ok(Engine {
            resolver,
            downloads,
            server: OnceLock::new(),
        })
    }

    /// `{"method": ..., ...}` to `{"ok": ...}` or `{"error": "..."}`. Blocking: call off the UI thread.
    pub fn handle(&self, request: &str) -> String {
        let result = serde_json::from_str::<Value>(request)
            .map_err(Error::from)
            .and_then(|r| self.dispatch(&r));
        match result {
            Ok(v) => json!({ "ok": v }),
            Err(e) => json!({ "error": e.to_string() }),
        }
        .to_string()
    }

    fn server(&self) -> Result<&server::Server> {
        if let Some(s) = self.server.get() {
            return Ok(s);
        }
        let server = server::Server::start(self.resolver.api.http.clone())?;
        Ok(self.server.get_or_init(|| server))
    }

    fn dispatch(&self, req: &Value) -> Result<Value> {
        let api = &self.resolver.api;
        let continuation = req["continuation"].as_str().filter(|s| !s.is_empty());
        match arg(req, "method") {
            "configure" => {
                api.set_locale(arg(req, "language"), arg(req, "country"));
                if let Some(enabled) = req["age_bypass"].as_bool() {
                    self.resolver.set_age_bypass(enabled);
                }
                Ok(json!(true))
            }
            "suggest" => Ok(json!(api.suggest(required(req, "query")?)?)),
            "search" => {
                let query = if continuation.is_some() {
                    ""
                } else {
                    required(req, "query")?
                };
                Ok(json!(parse::page(&api.search(
                    query,
                    arg(req, "filter"),
                    continuation
                )?)))
            }
            "channel" => {
                let response = api.channel(required(req, "id")?, arg(req, "tab"), continuation)?;
                let mut page = parse::page(&response);
                let header = parse::channel_header(&response);
                // Channel tabs omit the author on every entry.
                if let Some(h) = &header {
                    for item in page
                        .items
                        .iter_mut()
                        .filter(|i| i.author.is_empty() || i.author_id == h.id)
                    {
                        item.author = h.title.clone();
                        item.author_id = h.id.clone();
                    }
                }
                Ok(json!({ "header": header, "items": page.items, "continuation": page.continuation }))
            }
            "playlist" => Ok(json!(parse::page(&api.playlist(required(req, "id")?, continuation)?))),
            "resolve_link" => {
                let link = link::parse(arg(req, "text"))
                    .ok_or_else(|| Error::Invalid("this does not look like a YouTube link".into()))?;
                let (kind, id) = match link {
                    Link::Video(id) => ("video", id),
                    Link::Channel(id) => ("channel", id),
                    Link::Playlist(id) => ("playlist", id),
                    Link::Vanity(url) => ("channel", api.resolve_channel(&url)?),
                };
                Ok(json!({ "kind": kind, "id": id }))
            }
            "video" => {
                let force = req["refresh"].as_bool().unwrap_or(false);
                let resolved = self.resolver.resolve(required(req, "id")?, force)?;
                Ok(describe(&resolved))
            }
            "export" => self.export(req),
            "download" => {
                let request: download::Request = serde_json::from_value(req.clone())?;
                required(req, "id")?;
                Ok(json!(self.downloads.add(request)?))
            }
            "downloads" => Ok(json!(self.downloads.list())),
            "cancel" => {
                self.downloads.cancel(required(req, "download_id")?);
                Ok(json!(true))
            }
            "retry" => {
                self.downloads.retry(required(req, "download_id")?)?;
                Ok(json!(true))
            }
            "delete" => {
                self.downloads.delete(required(req, "download_id")?)?;
                Ok(json!(true))
            }
            "export_download" => self.export_download(required(req, "download_id")?),
            other => Err(Error::Invalid(format!("unknown method '{other}'"))),
        }
    }

    /// Prepares a URL for an external player.
    /// `mode`: `adaptive` (all qualities and tracks), `direct` (one stream) or `manifest`.
    fn export(&self, req: &Value) -> Result<Value> {
        let resolved = self.resolver.resolve(required(req, "id")?, false)?;
        let playback = resolved
            .playback
            .as_ref()
            .ok_or_else(|| Error::Unavailable(resolved.error.clone().unwrap_or_else(|| "no streams".into())))?;
        let video_key = Some(arg(req, "video_key")).filter(|k| !k.is_empty());
        let audio_key = Some(arg(req, "audio_key")).filter(|k| !k.is_empty());
        let audio_only = req["audio_only"].as_bool().unwrap_or(false);
        let mode = arg(req, "mode");
        // Media goes through the local server, which fixes headers and renews URLs.
        // Only for platforms that keep the app running next to the player.
        let relay = req["relay"].as_bool().unwrap_or(false) && !resolved.info.is_live;
        let title = resolved.info.title.clone();
        let reply = |url: String, subtitles: Vec<Value>| {
            Ok(json!({
                "url": url,
                "title": title,
                "user_agent": playback.user_agent,
                "subtitles": subtitles,
                "duration_seconds": resolved.info.duration_seconds,
            }))
        };

        if mode == "direct" {
            let key = video_key
                .or(audio_key)
                .ok_or_else(|| Error::Invalid("no stream selected".into()))?;
            let stream = resolved
                .stream(key)
                .ok_or_else(|| Error::Unavailable("stream not available".into()))?;
            if relay {
                return reply(self.relay_file(&resolved, &stream)?, self.subtitle_links(playback)?);
            }
            return reply(stream.url, self.subtitle_links(playback)?);
        }
        // Gated streams stop after a few minutes; the manifest, when there is one, does not.
        let gated = playback.partial && playback.hls.is_some();
        if mode == "manifest" || gated || (resolved.info.is_live && playback.hls.is_some()) {
            let url = playback
                .hls
                .clone()
                .ok_or_else(|| Error::Unavailable("no manifest for this video".into()))?;
            return reply(url, self.subtitle_links(playback)?);
        }

        let mut videos = if audio_only {
            Vec::new()
        } else {
            hls::video_variants(&playback.streams, video_key)
        };
        let mut audios = hls::audio_tracks(&playback.streams, audio_key);
        // Asked for by one tap playback on Android: see `hls::compatible`.
        if req["compatible"].as_bool().unwrap_or(false) {
            hls::compatible(&mut videos, &mut audios);
        }
        if audios.is_empty() || (videos.is_empty() && !audio_only) {
            // Nothing to assemble a playlist from: fall back to the best single file.
            let single = playback.streams.iter().find(|s| s.has_video && s.has_audio);
            let url = match single {
                Some(s) if relay => Some(self.relay_file(&resolved, s)?),
                Some(s) => Some(s.url.clone()),
                None => playback.hls.clone(),
            };
            let url = url.ok_or_else(|| Error::Unavailable("no compatible streams".into()))?;
            return reply(url, self.subtitle_links(playback)?);
        }
        let tracks: Vec<server::Track> = videos
            .iter()
            .chain(&audios)
            .filter_map(|s| server::Track::remote(s, playback.user_agent))
            .collect();
        let subtitles = subtitle_sources(playback);
        let names: Vec<(String, String)> = subtitles.iter().map(|s| (s.0.lang.clone(), s.0.name.clone())).collect();
        let entries: Vec<hls::SubtitleEntry> = subtitles
            .iter()
            .map(|s| hls::SubtitleEntry {
                lang: s.0.lang.clone(),
                name: s.0.name.clone(),
            })
            .collect();
        let master = hls::master(&videos, &audios, &entries);
        let base = self.server()?.publish(server::Session {
            master: Some(master),
            tracks,
            subtitles,
            duration: resolved.info.duration_seconds,
            relay: relay.then(|| self.renewer(&resolved.info.id)),
        });
        reply(format!("{base}master.m3u8"), links(&base, &names))
    }

    /// Asks YouTube again when a relayed URL stops working.
    fn renewer(&self, id: &str) -> server::Renew {
        let (resolver, id) = (self.resolver.clone(), id.to_string());
        Box::new(move |key| {
            let fresh = resolver.resolve(&id, true)?;
            let stream = fresh
                .stream(key)
                .ok_or_else(|| Error::Unavailable("stream not available".into()))?;
            Ok((stream.url, fresh.user_agent(), stream.size))
        })
    }

    /// One stream as a plain local file URL, the form every player understands.
    fn relay_file(&self, resolved: &Resolved, stream: &video::Stream) -> Result<String> {
        let extension = match (stream.has_video, stream.container.as_str()) {
            (false, "mp4") => "m4a",
            (_, container) => container,
        };
        let base = self.server()?.publish(server::Session {
            master: None,
            tracks: vec![server::Track::direct(stream, resolved.user_agent())],
            subtitles: Vec::new(),
            duration: resolved.info.duration_seconds,
            relay: Some(self.renewer(&resolved.info.id)),
        });
        Ok(format!("{base}r/0.{extension}"))
    }

    fn subtitle_links(&self, playback: &video::Playback) -> Result<Vec<Value>> {
        if playback.subtitles.is_empty() {
            return Ok(Vec::new());
        }
        let subtitles = subtitle_sources(playback);
        let names: Vec<(String, String)> = subtitles.iter().map(|s| (s.0.lang.clone(), s.0.name.clone())).collect();
        let base = self.server()?.publish(server::Session {
            master: None,
            tracks: Vec::new(),
            subtitles,
            duration: 0,
            relay: None,
        });
        Ok(links(&base, &names))
    }

    /// Files of a finished download. Separate tracks are also bundled into one local HLS URL.
    fn export_download(&self, id: &str) -> Result<Value> {
        let record = self
            .downloads
            .get(id)
            .ok_or_else(|| Error::Invalid("unknown download".into()))?;
        let dir = Path::new(&record.dir);
        let stream = |f: &download::FileEntry, video: bool| video::Stream {
            container: "mp4".into(),
            codecs: f.codecs.clone(),
            has_video: video,
            has_audio: !video,
            width: f.width,
            height: f.height,
            fps: f.fps,
            bitrate: f.bitrate,
            audio_id: f.lang.clone(),
            audio_name: f.lang.clone(),
            ..Default::default()
        };
        let mut tracks = Vec::new();
        let mut videos = Vec::new();
        let mut audios = Vec::new();
        for (role, video) in [("video_only", true), ("audio", false)] {
            for f in record.files.iter().filter(|f| f.role == role) {
                // WebM files have no `sidx` and are skipped here.
                if let Ok(track) = server::Track::file(dir.join(&f.name)) {
                    tracks.push(track);
                    if video { &mut videos } else { &mut audios }.push(stream(f, video));
                }
            }
        }
        let mut playlist = String::new();
        if !videos.is_empty() && !audios.is_empty() {
            let subtitles: Vec<(hls::SubtitleEntry, server::SubtitleSource)> = record
                .files
                .iter()
                .filter(|f| f.role == "subtitle")
                .map(|f| {
                    let entry = hls::SubtitleEntry {
                        lang: f.lang.clone(),
                        name: f.label.clone(),
                    };
                    (entry, server::SubtitleSource::File(dir.join(&f.name)))
                })
                .collect();
            let entries: Vec<hls::SubtitleEntry> = subtitles
                .iter()
                .map(|s| hls::SubtitleEntry {
                    lang: s.0.lang.clone(),
                    name: s.0.name.clone(),
                })
                .collect();
            let master = hls::master(
                &videos.iter().collect::<Vec<_>>(),
                &audios.iter().collect::<Vec<_>>(),
                &entries,
            );
            let base = self.server()?.publish(server::Session {
                master: Some(master),
                tracks,
                subtitles,
                duration: record.duration_seconds,
                relay: None,
            });
            playlist = format!("{base}master.m3u8");
        }
        Ok(json!({ "title": record.title, "dir": record.dir, "files": record.files, "playlist": playlist }))
    }
}

/// Human-made subtitles first; automatic ones only when nothing else exists in that language.
fn subtitle_sources(playback: &video::Playback) -> Vec<(hls::SubtitleEntry, server::SubtitleSource)> {
    let all = &playback.subtitles;
    all.iter()
        .filter(|s| !s.auto || !all.iter().any(|o| !o.auto && o.lang == s.lang))
        .map(|s| {
            let entry = hls::SubtitleEntry {
                lang: s.lang.clone(),
                name: s.name.clone(),
            };
            (entry, server::SubtitleSource::Remote(s.url.clone()))
        })
        .collect()
}

fn links(base: &str, names: &[(String, String)]) -> Vec<Value> {
    names
        .iter()
        .enumerate()
        .map(|(i, (lang, name))| json!({ "url": format!("{base}s/{i}.vtt"), "lang": lang, "name": name }))
        .collect()
}

fn describe(resolved: &Resolved) -> Value {
    let streams: Vec<Value> = resolved
        .streams()
        .iter()
        .map(|s| {
            let mut v = serde_json::to_value(s).unwrap_or_default();
            v["key"] = json!(s.key());
            v["extension"] = json!(s.extension());
            v
        })
        .collect();
    json!({
        "info": resolved.info,
        "streams": streams,
        "subtitles": resolved.subtitles(),
        "partial": resolved.playback.as_ref().is_some_and(|p| p.partial && p.hls.is_none()),
        "has_manifest": resolved.playback.as_ref().is_some_and(|p| p.hls.is_some()),
        "error": resolved.error,
    })
}
