//! Download manager: parallel ranged requests, resume, URL refresh and merging.

use crate::error::{Error, Result};
use crate::http::Http;
use crate::mux;
use crate::subtitles;
use crate::video::Stream;
use crate::Resolved;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

/// googlevideo throttles large ranges, so media is requested in small pieces.
pub const CHUNK: u64 = 4 * 1024 * 1024;
const WORKERS: usize = 4;
const PARALLEL_TASKS: usize = 2;
const ATTEMPTS: usize = 4;

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct SubtitlePick {
    pub lang: String,
    pub auto: bool,
}

/// What the user asked to save.
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Request {
    pub id: String,
    pub video_key: Option<String>,
    pub audio_keys: Vec<String>,
    pub subtitles: Vec<SubtitlePick>,
    /// `srt` (default) or `vtt`.
    pub sub_format: String,
    pub thumbnail: bool,
    pub description: bool,
    /// Combine video and audio into one file (MP4 only).
    pub merge: bool,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct FileEntry {
    pub name: String,
    /// `video` (with sound), `video_only`, `audio`, `subtitle`, `image`, `text`.
    pub role: String,
    pub label: String,
    pub lang: String,
    pub codecs: String,
    pub width: u64,
    pub height: u64,
    pub fps: u64,
    pub bitrate: u64,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Record {
    pub id: String,
    pub video_id: String,
    pub title: String,
    pub author: String,
    pub thumbnail: String,
    pub duration_seconds: u64,
    /// `queued`, `running`, `done`, `failed` or `cancelled`.
    pub state: String,
    pub error: String,
    pub downloaded: u64,
    pub total: u64,
    pub created: u64,
    pub dir: String,
    pub files: Vec<FileEntry>,
    pub request: Request,
}

struct Live {
    cancel: Arc<AtomicBool>,
    progress: Arc<AtomicU64>,
}

type Resolver = Box<dyn Fn(&str, bool) -> Result<Arc<Resolved>> + Send + Sync>;

pub struct Manager {
    root: PathBuf,
    index: PathBuf,
    http: Http,
    records: Mutex<Vec<Record>>,
    live: Mutex<HashMap<String, Live>>,
    slots: (Mutex<usize>, Condvar),
    resolver: Resolver,
    counter: AtomicU64,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Manager {
    pub fn new(data_dir: &Path, http: Http, resolver: Resolver) -> Result<Arc<Manager>> {
        let root = data_dir.join("downloads");
        fs::create_dir_all(&root)?;
        let index = data_dir.join("downloads.json");
        let mut records: Vec<Record> = fs::read(&index)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        for r in &mut records {
            // The data directory moves between launches on iOS.
            r.dir = root.join(&r.id).to_string_lossy().into_owned();
            if r.state == "running" || r.state == "queued" {
                r.state = "failed".into();
                r.error = "interrupted".into();
            }
        }
        Ok(Arc::new(Manager {
            root,
            index,
            http,
            records: Mutex::new(records),
            live: Mutex::default(),
            slots: (Mutex::new(PARALLEL_TASKS), Condvar::new()),
            resolver,
            counter: AtomicU64::new(0),
        }))
    }

    pub fn list(&self) -> Vec<Record> {
        let mut records = lock(&self.records).clone();
        let live = lock(&self.live);
        for r in &mut records {
            if let Some(l) = live.get(&r.id) {
                r.downloaded = l.progress.load(Ordering::Relaxed);
            }
        }
        records.reverse();
        records
    }

    pub fn get(&self, id: &str) -> Option<Record> {
        lock(&self.records).iter().find(|r| r.id == id).cloned()
    }

    fn save(&self, records: &[Record]) {
        let tmp = self.index.with_extension("tmp");
        if let Ok(data) = serde_json::to_vec(records) {
            if fs::write(&tmp, data).is_ok() {
                let _ = fs::rename(&tmp, &self.index);
            }
        }
    }

    fn update(&self, id: &str, change: impl FnOnce(&mut Record)) {
        let mut records = lock(&self.records);
        if let Some(r) = records.iter_mut().find(|r| r.id == id) {
            change(r);
            self.save(&records);
        }
    }

    pub fn add(self: &Arc<Self>, request: Request) -> Result<String> {
        if request.video_key.is_none()
            && request.audio_keys.is_empty()
            && request.subtitles.is_empty()
            && !request.thumbnail
            && !request.description
        {
            return Err(Error::Invalid("nothing selected".into()));
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64);
        let id = format!("{now}-{}", self.counter.fetch_add(1, Ordering::Relaxed));
        let record = Record {
            id: id.clone(),
            video_id: request.id.clone(),
            title: request.id.clone(),
            state: "queued".into(),
            created: now / 1000,
            dir: self.root.join(&id).to_string_lossy().into_owned(),
            request,
            ..Default::default()
        };
        let mut records = lock(&self.records);
        records.push(record);
        self.save(&records);
        drop(records);
        self.start(id.clone());
        Ok(id)
    }

    pub fn retry(self: &Arc<Self>, id: &str) -> Result<()> {
        if lock(&self.live).contains_key(id) {
            return Ok(());
        }
        self.get(id).ok_or_else(|| Error::Invalid("unknown download".into()))?;
        self.update(id, |r| {
            r.state = "queued".into();
            r.error.clear();
            r.files.clear();
        });
        self.start(id.to_string());
        Ok(())
    }

    pub fn cancel(&self, id: &str) {
        if let Some(l) = lock(&self.live).get(id) {
            l.cancel.store(true, Ordering::Relaxed);
        }
        // Taking the lock first makes sure a queued task cannot miss the wake up.
        let _slots = lock(&self.slots.0);
        self.slots.1.notify_all();
    }

    pub fn delete(&self, id: &str) -> Result<()> {
        self.cancel(id);
        let mut records = lock(&self.records);
        let before = records.len();
        records.retain(|r| r.id != id);
        if records.len() == before {
            return Err(Error::Invalid("unknown download".into()));
        }
        self.save(&records);
        drop(records);
        // A running task removes its directory again when it notices the cancellation.
        let _ = fs::remove_dir_all(self.root.join(id));
        Ok(())
    }

    fn start(self: &Arc<Self>, id: String) {
        let cancel = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(AtomicU64::new(0));
        lock(&self.live).insert(
            id.clone(),
            Live {
                cancel: cancel.clone(),
                progress: progress.clone(),
            },
        );
        let manager = self.clone();
        std::thread::spawn(move || {
            let mut free = lock(&manager.slots.0);
            while *free == 0 && !cancel.load(Ordering::Relaxed) {
                free = manager.slots.1.wait(free).unwrap_or_else(|e| e.into_inner());
            }
            let took = !cancel.load(Ordering::Relaxed);
            if took {
                *free -= 1;
            }
            drop(free);

            let result = if took {
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| manager.run(&id, &cancel, &progress)))
                    .unwrap_or_else(|_| Err(Error::Invalid("internal error".into())))
            } else {
                Err(Error::Cancelled)
            };
            if took {
                *lock(&manager.slots.0) += 1;
                manager.slots.1.notify_all();
            }
            let done = progress.load(Ordering::Relaxed);
            manager.update(&id, |r| {
                r.downloaded = done;
                match &result {
                    Ok(()) => {
                        r.state = "done".into();
                        r.total = done;
                    }
                    Err(Error::Cancelled) => r.state = "cancelled".into(),
                    Err(e) => {
                        r.state = "failed".into();
                        r.error = e.to_string();
                    }
                }
            });
            if manager.get(&id).is_none() {
                let _ = fs::remove_dir_all(manager.root.join(&id));
            }
            lock(&manager.live).remove(&id);
        });
    }

    fn run(&self, id: &str, cancel: &AtomicBool, progress: &AtomicU64) -> Result<()> {
        let record = self.get(id).ok_or(Error::Cancelled)?;
        let request = record.request;
        self.update(id, |r| r.state = "running".into());
        let resolved = (self.resolver)(&request.id, false)?;
        let info = resolved.info.clone();
        if info.is_live && (request.video_key.is_some() || !request.audio_keys.is_empty()) {
            return Err(Error::Invalid("a live stream can be downloaded after it ends".into()));
        }
        let dir = self.root.join(id);
        fs::create_dir_all(&dir)?;
        let base = format!("{} [{}]", sanitize(&info.title, 120), info.id);

        let mut wanted = Vec::new();
        for key in request.video_key.iter().chain(&request.audio_keys) {
            wanted.push(resolved.stream(key).ok_or_else(|| {
                Error::Unavailable(
                    resolved
                        .error
                        .clone()
                        .unwrap_or_else(|| "selected quality is not available".into()),
                )
            })?);
        }
        let total: u64 = wanted.iter().map(|s| s.size).sum();
        self.update(id, |r| {
            r.title = info.title.clone();
            r.author = info.author.clone();
            r.thumbnail = info.thumbnail.clone();
            r.duration_seconds = info.duration_seconds;
            r.total = total;
        });

        let mut media: Vec<(PathBuf, FileEntry, Stream)> = Vec::new();
        for stream in wanted {
            let (role, suffix) = match (stream.has_video, stream.has_audio) {
                (true, true) => ("video", stream.label.clone()),
                (true, false) => ("video_only", format!("{} video", stream.label)),
                _ => {
                    let lang = stream.audio_id.split('.').next().unwrap_or("");
                    ("audio", format!("{lang} {}", stream.label).trim().to_string())
                }
            };
            // The itag keeps names unique when two tracks share a label.
            let name = format!(
                "{base} {} {}.{}",
                sanitize(&suffix, 40),
                stream.itag,
                stream.extension()
            );
            let path = dir.join(&name);
            self.fetch_stream(&request.id, &stream, &path, cancel, progress)?;
            let entry = FileEntry {
                name,
                role: role.into(),
                label: stream.label.clone(),
                lang: stream.audio_id.split('.').next().unwrap_or("").into(),
                codecs: stream.codecs.clone(),
                width: stream.width,
                height: stream.height,
                fps: stream.fps,
                bitrate: stream.bitrate,
            };
            media.push((path, entry, stream));
        }

        let mergeable = request.merge
            && media.len() > 1
            && media.iter().filter(|m| m.1.role == "video_only").count() == 1
            && media.iter().all(|m| m.2.container == "mp4" && m.1.role != "video");
        let mut files = Vec::new();
        if mergeable {
            media.sort_by_key(|m| m.1.role != "video_only");
            let mut entry = media[0].1.clone();
            entry.name = format!("{base} {}.mp4", sanitize(&entry.label, 20));
            entry.role = "video".into();
            let inputs: Vec<&Path> = media.iter().map(|m| m.0.as_path()).collect();
            mux::merge(&inputs, &dir.join(&entry.name), &|| cancel.load(Ordering::Relaxed))?;
            for m in &media {
                let _ = fs::remove_file(&m.0);
            }
            files.push(entry);
        } else {
            files.extend(media.into_iter().map(|m| m.1));
        }
        self.update(id, |r| r.files = files.clone());

        let format = if request.sub_format == "vtt" { "vtt" } else { "srt" };
        for pick in &request.subtitles {
            let track = resolved
                .subtitles()
                .iter()
                .find(|s| s.lang == pick.lang && s.auto == pick.auto)
                .ok_or_else(|| Error::Unavailable("subtitles are not available".into()))?;
            let cues = subtitles::parse_json3(&self.http.get_text(&subtitles::json3_url(&track.url), &[])?)?;
            let body = if format == "vtt" {
                subtitles::to_vtt(&cues)
            } else {
                subtitles::to_srt(&cues)
            };
            let auto = if pick.auto { ".auto" } else { "" };
            let name = format!("{base}.{}{auto}.{format}", sanitize(&pick.lang, 12));
            fs::write(dir.join(&name), &body)?;
            progress.fetch_add(body.len() as u64, Ordering::Relaxed);
            files.push(FileEntry {
                name,
                role: "subtitle".into(),
                label: track.name.clone(),
                lang: pick.lang.clone(),
                ..Default::default()
            });
        }
        if request.thumbnail {
            let name = format!("{base}.jpg");
            let size = self.thumbnail(&info.id, &info.thumbnail, &dir.join(&name))?;
            progress.fetch_add(size, Ordering::Relaxed);
            files.push(FileEntry {
                name,
                role: "image".into(),
                label: "Cover".into(),
                ..Default::default()
            });
        }
        if request.description {
            let name = format!("{base}.txt");
            let body = format!(
                "{}\n{}\n{}\nhttps://www.youtube.com/watch?v={}\n\n{}\n",
                info.title, info.author, info.published, info.id, info.description
            );
            fs::write(dir.join(&name), &body)?;
            progress.fetch_add(body.len() as u64, Ordering::Relaxed);
            files.push(FileEntry {
                name,
                role: "text".into(),
                label: "Description".into(),
                ..Default::default()
            });
        }
        self.update(id, |r| r.files = files);
        Ok(())
    }

    fn thumbnail(&self, video_id: &str, fallback: &str, path: &Path) -> Result<u64> {
        let max = format!("https://i.ytimg.com/vi/{video_id}/maxresdefault.jpg");
        let hq = format!("https://i.ytimg.com/vi/{video_id}/hqdefault.jpg");
        let mut last = Error::Invalid("no thumbnail".into());
        for url in [max.as_str(), fallback, hq.as_str()] {
            if url.is_empty() {
                continue;
            }
            match self.http.get_bytes_range(url, "Mozilla/5.0", 0, 8 * 1024 * 1024) {
                Ok(data) => {
                    fs::write(path, &data)?;
                    return Ok(data.len() as u64);
                }
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    fn fetch_stream(
        &self,
        video_id: &str,
        stream: &Stream,
        path: &Path,
        cancel: &AtomicBool,
        progress: &AtomicU64,
    ) -> Result<()> {
        let resolved = (self.resolver)(video_id, false)?;
        let fresh = resolved.stream(&stream.key()).unwrap_or_else(|| stream.clone());
        let url = Mutex::new((fresh.url, resolved.user_agent()));
        let key = stream.key();
        // Stream URLs expire: ask for new ones when the server starts refusing.
        let refresh = |stale: &str| -> Result<()> {
            let mut current = lock(&url);
            if current.0 != stale {
                return Ok(()); // another worker already did it
            }
            let resolved = (self.resolver)(video_id, true)?;
            let s = resolved
                .stream(&key)
                .ok_or_else(|| Error::Unavailable("stream disappeared".into()))?;
            *current = (s.url, resolved.user_agent());
            Ok(())
        };
        let source = || lock(&url).clone();
        fetch(&self.http, &source, &refresh, stream.size, path, cancel, progress)
    }
}

/// Downloads one resource to `path`, resuming from `path.part` when possible.
pub fn fetch(
    http: &Http,
    source: &(dyn Fn() -> (String, &'static str) + Sync),
    refresh: &(dyn Fn(&str) -> Result<()> + Sync),
    size: u64,
    path: &Path,
    cancel: &AtomicBool,
    progress: &AtomicU64,
) -> Result<()> {
    let with_suffix = |suffix: &str| {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        PathBuf::from(name)
    };
    let (part, map) = (with_suffix(".part"), with_suffix(".map"));
    if path.exists() {
        progress.fetch_add(fs::metadata(path)?.len(), Ordering::Relaxed);
        return Ok(());
    }

    // One range, retried; returns the number of bytes written at `offset`.
    let chunk = |file: &mut File, offset: u64, end: u64| -> Result<u64> {
        let mut attempt = 0;
        loop {
            attempt += 1;
            let (url, ua) = source();
            let mut written = 0u64;
            let result = (|| -> Result<()> {
                let (reader, _) = http.get_range(&url, ua, offset, end)?;
                let mut reader = reader.take(end - offset + 1);
                file.seek(SeekFrom::Start(offset))?;
                let mut buf = vec![0u8; 64 * 1024];
                loop {
                    if cancel.load(Ordering::Relaxed) {
                        return Err(Error::Cancelled);
                    }
                    let n = reader.read(&mut buf)?;
                    if n == 0 {
                        break;
                    }
                    file.write_all(&buf[..n])?;
                    written += n as u64;
                    progress.fetch_add(n as u64, Ordering::Relaxed);
                }
                if size > 0 && written != end - offset + 1 {
                    return Err(Error::Network("connection closed early".into()));
                }
                Ok(())
            })();
            match result {
                Ok(()) => return Ok(written),
                Err(e) => {
                    progress.fetch_sub(written, Ordering::Relaxed);
                    if matches!(e, Error::Cancelled) || attempt >= ATTEMPTS {
                        return Err(e);
                    }
                    if matches!(e, Error::Status(403 | 410)) {
                        refresh(&url)?;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(300 * attempt as u64));
                }
            }
        }
    };

    if size == 0 {
        // Unknown length: go sequentially until a short answer.
        let mut file = File::create(&part)?;
        let mut offset = 0;
        loop {
            match chunk(&mut file, offset, offset + CHUNK - 1) {
                Ok(n) => {
                    offset += n;
                    if n < CHUNK {
                        break;
                    }
                }
                Err(Error::Status(416)) if offset > 0 => break,
                Err(e) => return Err(e),
            }
        }
    } else {
        let count = size.div_ceil(CHUNK) as usize;
        let mut done = fs::read(&map).unwrap_or_default();
        if done.len() != count || fs::metadata(&part).map_or(true, |m| m.len() != size) {
            done = vec![0; count];
            File::create(&part)?.set_len(size)?;
            fs::write(&map, &done)?;
        }
        let missing: Vec<usize> = (0..count).filter(|&i| done[i] == 0).collect();
        let resumed: u64 = (0..count as u64)
            .filter(|&i| done[i as usize] != 0)
            .map(|i| CHUNK.min(size - i * CHUNK))
            .sum();
        progress.fetch_add(resumed, Ordering::Relaxed);

        let next = AtomicUsize::new(0);
        let failure: Mutex<Option<Error>> = Mutex::new(None);
        let worker = || -> Result<()> {
            let mut file = OpenOptions::new().write(true).open(&part)?;
            let mut marks = OpenOptions::new().write(true).open(&map)?;
            loop {
                if lock(&failure).is_some() {
                    return Ok(());
                }
                let Some(&i) = missing.get(next.fetch_add(1, Ordering::Relaxed)) else {
                    return Ok(());
                };
                let offset = i as u64 * CHUNK;
                chunk(&mut file, offset, (offset + CHUNK).min(size) - 1)?;
                marks.seek(SeekFrom::Start(i as u64))?;
                marks.write_all(&[1])?;
            }
        };
        std::thread::scope(|scope| {
            for _ in 0..WORKERS.min(missing.len()) {
                scope.spawn(|| {
                    if let Err(e) = worker() {
                        lock(&failure).get_or_insert(e);
                    }
                });
            }
        });
        if let Some(e) = failure.into_inner().unwrap_or_else(|e| e.into_inner()) {
            return Err(e);
        }
    }
    fs::rename(&part, path)?;
    let _ = fs::remove_file(&map);
    Ok(())
}

/// Makes `name` safe for every filesystem, limited to `max_bytes` of UTF-8.
pub fn sanitize(name: &str, max_bytes: usize) -> String {
    let mut out = String::new();
    for c in name.chars() {
        let c = if c.is_control() || "/\\:*?\"<>|#%".contains(c) {
            ' '
        } else {
            c
        };
        if out.len() + c.len_utf8() > max_bytes {
            break;
        }
        if !(c == ' ' && out.ends_with(' ')) {
            out.push(c);
        }
    }
    let out = out.trim_matches(|c| c == ' ' || c == '.');
    if out.is_empty() {
        "video".into()
    } else {
        out.into()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn sanitizes_names() {
        assert_eq!(super::sanitize("a/b: c?  \n..", 100), "a b c");
        assert_eq!(super::sanitize("", 100), "video");
        assert_eq!(super::sanitize("ёёёё", 5), "ёё");
    }
}
