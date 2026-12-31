//! Video metadata and stream description parsed from `player` and `next`.

use crate::json::{best_image, find, num, str_at, text};
use serde::Serialize;
use serde_json::Value;

#[derive(Serialize, Debug, Default, Clone)]
pub struct Info {
    pub id: String,
    pub title: String,
    pub author: String,
    pub author_id: String,
    pub description: String,
    pub duration_seconds: u64,
    pub views: String,
    pub published: String,
    pub thumbnail: String,
    pub is_live: bool,
}

#[derive(Serialize, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ByteRange {
    pub start: u64,
    pub end: u64,
}

#[derive(Serialize, Debug, Default, Clone)]
pub struct Stream {
    pub itag: u64,
    #[serde(skip_serializing)]
    pub url: String,
    /// `mp4`, `webm` or `m4a`.
    pub container: String,
    pub codecs: String,
    pub has_video: bool,
    pub has_audio: bool,
    pub width: u64,
    pub height: u64,
    pub fps: u64,
    pub hdr: bool,
    pub bitrate: u64,
    pub size: u64,
    /// Human readable quality: `1080p60`, `128 kbps`.
    pub label: String,
    /// Audio only: identifies the language track.
    pub audio_id: String,
    pub audio_name: String,
    pub audio_default: bool,
    pub drc: bool,
    #[serde(skip_serializing)]
    pub sample_rate: u64,
    #[serde(skip_serializing)]
    pub init: Option<ByteRange>,
    #[serde(skip_serializing)]
    pub index: Option<ByteRange>,
}

impl Stream {
    /// Stable identity used to pick a stream again after URLs are refreshed.
    pub fn key(&self) -> String {
        format!("{}:{}:{}", self.itag, self.audio_id, u8::from(self.drc))
    }

    pub fn extension(&self) -> &str {
        match (self.has_video, self.container.as_str()) {
            (false, "mp4") => "m4a",
            (false, "webm") => "opus",
            (_, c) => c,
        }
    }
}

#[derive(Serialize, Debug, Default, Clone)]
pub struct Subtitle {
    pub lang: String,
    pub name: String,
    #[serde(skip_serializing)]
    pub url: String,
    pub auto: bool,
}

#[derive(Debug, Default, Clone)]
pub struct Playback {
    pub streams: Vec<Stream>,
    pub subtitles: Vec<Subtitle>,
    pub hls: Option<String>,
    /// User agent that must be used to fetch the stream URLs.
    pub user_agent: &'static str,
    pub expires_in: u64,
    /// No client gave URLs that reach the end of the file.
    pub partial: bool,
}

pub fn playability_error(player: &Value) -> Option<String> {
    let status = str_at(player, "/playabilityStatus/status");
    if status == "OK" {
        return None;
    }
    let reason = str_at(player, "/playabilityStatus/reason");
    Some(if reason.is_empty() {
        format!("video unavailable ({status})")
    } else {
        reason.to_string()
    })
}

pub fn playback(player: &Value, user_agent: &'static str) -> Playback {
    let data = &player["streamingData"];
    let mut streams = Vec::new();
    for (key, muxed) in [("formats", true), ("adaptiveFormats", false)] {
        for f in data[key].as_array().into_iter().flatten() {
            if let Some(s) = stream(f, muxed) {
                streams.push(s);
            }
        }
    }
    // Best first: video by resolution, audio by bitrate.
    streams.sort_by_key(|s| std::cmp::Reverse((s.has_video, s.height, s.fps, s.bitrate)));

    let tracks = &player["captions"]["playerCaptionsTracklistRenderer"]["captionTracks"];
    let subtitles = tracks
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| {
            Some(Subtitle {
                lang: t["languageCode"].as_str()?.to_string(),
                name: text(&t["name"]),
                url: t["baseUrl"].as_str()?.to_string(),
                auto: str_at(t, "/kind") == "asr",
            })
        })
        .collect();

    Playback {
        streams,
        subtitles,
        hls: data["hlsManifestUrl"].as_str().map(str::to_string),
        user_agent,
        expires_in: num(data.get("expiresInSeconds")),
        partial: false,
    }
}

fn range(v: &Value) -> Option<ByteRange> {
    v.as_object()?;
    Some(ByteRange {
        start: num(v.get("start")),
        end: num(v.get("end")),
    })
}

fn stream(f: &Value, muxed: bool) -> Option<Stream> {
    // Formats that need signature deciphering carry no `url` and are unusable.
    let url = f["url"].as_str()?.to_string();
    let mime = str_at(f, "/mimeType");
    let (kind, rest) = mime.split_once('/')?;
    let (container, params) = rest.split_once(';').unwrap_or((rest, ""));
    let codecs = params
        .split_once("codecs=")
        .map(|(_, c)| c.trim_matches('"'))
        .unwrap_or("");
    let has_video = kind == "video";
    let has_audio = kind == "audio" || muxed;
    let height = num(f.get("height"));
    let fps = num(f.get("fps"));
    let bitrate = num(f.get("averageBitrate").or_else(|| f.get("bitrate")));
    let hdr = str_at(f, "/qualityLabel").contains("HDR");
    let label = if has_video {
        match f["qualityLabel"].as_str() {
            Some(q) => q.to_string(),
            None => format!("{height}p"),
        }
    } else {
        format!("{} kbps", (bitrate + 500) / 1000)
    };
    let track = &f["audioTrack"];
    Some(Stream {
        itag: num(f.get("itag")),
        url,
        container: container.to_string(),
        codecs: codecs.to_string(),
        has_video,
        has_audio,
        width: num(f.get("width")),
        height,
        fps,
        hdr,
        bitrate,
        size: num(f.get("contentLength")),
        label,
        audio_id: str_at(track, "/id").to_string(),
        audio_name: str_at(track, "/displayName").to_string(),
        audio_default: track["audioIsDefault"].as_bool().unwrap_or(false),
        drc: f["isDrc"].as_bool().unwrap_or(false),
        sample_rate: num(f.get("audioSampleRate")),
        init: range(&f["initRange"]),
        index: range(&f["indexRange"]),
    })
}

/// Metadata from a `player` response (may be partial when playback is refused).
pub fn info_from_player(info: &mut Info, player: &Value) {
    let d = &player["videoDetails"];
    let micro = &player["microformat"]["playerMicroformatRenderer"];
    set(&mut info.title, str_at(d, "/title"));
    set(&mut info.author, str_at(d, "/author"));
    set(&mut info.author_id, str_at(d, "/channelId"));
    set(&mut info.description, str_at(d, "/shortDescription"));
    set(&mut info.views, str_at(d, "/viewCount"));
    set(&mut info.published, str_at(micro, "/publishDate"));
    set(&mut info.thumbnail, &best_image(&d["thumbnail"]["thumbnails"]));
    info.duration_seconds = info.duration_seconds.max(num(d.get("lengthSeconds")));
    info.is_live |= d["isLive"].as_bool().unwrap_or(false);
}

/// Metadata from the watch page data (`next`), which stays available when `player` is not.
pub fn info_from_next(info: &mut Info, next: &Value) {
    if let Some(p) = find(next, "videoPrimaryInfoRenderer") {
        set(&mut info.title, &text(&p["title"]));
        set(&mut info.published, &text(&p["dateText"]));
        if let Some(v) = find(p, "videoViewCountRenderer") {
            set(&mut info.views, &text(&v["viewCount"]));
        }
    }
    if let Some(s) = find(next, "videoSecondaryInfoRenderer") {
        if let Some(owner) = find(s, "videoOwnerRenderer") {
            set(&mut info.author, &text(&owner["title"]));
            let id = find(owner, "browseId").and_then(Value::as_str).unwrap_or("");
            set(&mut info.author_id, id);
        }
        set(&mut info.description, &text(&s["attributedDescription"]));
    }
}

/// Fills `target` only when it is still empty.
fn set(target: &mut String, value: &str) {
    if target.is_empty() && !value.is_empty() {
        *target = value.to_string();
    }
}
