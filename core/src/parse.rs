//! Lists of videos, channels and playlists (search, channel tabs, playlists).

use crate::json::{best_image, find, str_at, text};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashSet;

#[derive(Serialize, Debug, Default, Clone)]
pub struct Item {
    /// `video`, `channel` or `playlist`.
    pub kind: &'static str,
    pub id: String,
    pub title: String,
    pub author: String,
    pub author_id: String,
    pub thumbnail: String,
    pub duration: String,
    /// Secondary line: views and publication date, subscriber count, video count.
    pub details: String,
    pub is_live: bool,
}

#[derive(Serialize, Debug, Default)]
pub struct Page {
    pub items: Vec<Item>,
    pub continuation: Option<String>,
}

#[derive(Serialize, Debug, Default)]
pub struct ChannelHeader {
    pub id: String,
    pub title: String,
    pub avatar: String,
    pub banner: String,
    pub description: String,
    pub details: String,
}

pub fn page(response: &Value) -> Page {
    let mut walker = Walker::default();
    // Restrict to result containers so headers and menus do not leak into the list.
    for key in [
        "contents",
        "onResponseReceivedActions",
        "onResponseReceivedCommands",
        "continuationContents",
    ] {
        if let Some(v) = response.get(key) {
            walker.walk(v);
        }
    }
    walker.page
}

#[derive(Default)]
struct Walker {
    page: Page,
    seen: HashSet<String>,
}

impl Walker {
    fn walk(&mut self, v: &Value) {
        match v {
            Value::Object(map) => {
                for (key, child) in map {
                    match key.as_str() {
                        "videoRenderer" | "gridVideoRenderer" | "compactVideoRenderer" | "playlistVideoRenderer" => {
                            self.push(video_renderer(child))
                        }
                        "channelRenderer" => self.push(channel_renderer(child)),
                        "playlistRenderer" | "gridPlaylistRenderer" => self.push(playlist_renderer(child)),
                        "lockupViewModel" => self.push(lockup(child)),
                        "shortsLockupViewModel" => self.push(short(child)),
                        "continuationItemRenderer" => {
                            if let Some(token) = find(child, "token").and_then(Value::as_str) {
                                self.page.continuation = Some(token.to_string());
                            }
                        }
                        _ => self.walk(child),
                    }
                }
            }
            Value::Array(list) => list.iter().for_each(|c| self.walk(c)),
            _ => {}
        }
    }

    fn push(&mut self, item: Option<Item>) {
        if let Some(item) = item {
            if !item.id.is_empty() && self.seen.insert(format!("{}:{}", item.kind, item.id)) {
                self.page.items.push(item);
            }
        }
    }
}

fn join(parts: &[String]) -> String {
    parts
        .iter()
        .filter(|p| !p.is_empty())
        .cloned()
        .collect::<Vec<_>>()
        .join(" • ")
}

fn byline(v: &Value) -> (String, String) {
    for key in ["ownerText", "longBylineText", "shortBylineText"] {
        if let Some(by) = v.get(key) {
            let name = by
                .pointer("/runs/0/text")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| text(by));
            let id = find(by, "browseId")
                .and_then(Value::as_str)
                .filter(|s| s.starts_with("UC"))
                .unwrap_or("");
            return (name, id.to_string());
        }
    }
    Default::default()
}

fn video_renderer(v: &Value) -> Option<Item> {
    let (author, author_id) = byline(v);
    let duration = text(&v["lengthText"]);
    let badges = v.get("badges").map(Value::to_string).unwrap_or_default();
    let is_live = badges.contains("BADGE_STYLE_TYPE_LIVE_NOW");
    let mut details = join(&[
        text(v.get("shortViewCountText").unwrap_or(&v["viewCountText"])),
        text(&v["publishedTimeText"]),
    ]);
    if details.is_empty() {
        details = text(&v["videoInfo"]);
    }
    Some(Item {
        kind: "video",
        id: v.get("videoId")?.as_str()?.to_string(),
        title: text(&v["title"]),
        author,
        author_id,
        thumbnail: best_image(&v["thumbnail"]["thumbnails"]),
        duration,
        details,
        is_live,
    })
}

fn channel_renderer(v: &Value) -> Option<Item> {
    // YouTube swaps these two fields around: collect whatever is not the handle first.
    let a = text(&v["videoCountText"]);
    let b = text(&v["subscriberCountText"]);
    Some(Item {
        kind: "channel",
        id: v.get("channelId")?.as_str()?.to_string(),
        title: text(&v["title"]),
        thumbnail: best_image(&v["thumbnail"]["thumbnails"]),
        details: join(&[b, a]),
        ..Default::default()
    })
}

fn playlist_renderer(v: &Value) -> Option<Item> {
    let (author, author_id) = byline(v);
    let thumbs = find(v, "thumbnails").map(best_image).unwrap_or_default();
    let count = text(v.get("videoCountText").unwrap_or(&v["videoCountShortText"]));
    Some(Item {
        kind: "playlist",
        id: v.get("playlistId")?.as_str()?.to_string(),
        title: text(&v["title"]),
        author,
        author_id,
        thumbnail: thumbs,
        details: count,
        ..Default::default()
    })
}

fn lockup(v: &Value) -> Option<Item> {
    let id = v.get("contentId")?.as_str()?.to_string();
    let kind = match str_at(v, "/contentType") {
        "LOCKUP_CONTENT_TYPE_VIDEO" => "video",
        "LOCKUP_CONTENT_TYPE_PLAYLIST" | "LOCKUP_CONTENT_TYPE_PODCAST" | "LOCKUP_CONTENT_TYPE_ALBUM" => "playlist",
        "LOCKUP_CONTENT_TYPE_CHANNEL" => "channel",
        _ => return None,
    };
    let meta = &v["metadata"]["lockupMetadataViewModel"];
    let thumbnail = find(&v["contentImage"], "image")
        .map(|i| best_image(&i["sources"]))
        .unwrap_or_default();
    let badge = find(&v["contentImage"], "thumbnailBadgeViewModel")
        .map(|b| text(&b["text"]))
        .unwrap_or_default();

    let mut author = String::new();
    let mut author_id = String::new();
    let mut details = Vec::new();
    let rows = find(meta, "metadataRows").and_then(Value::as_array);
    for part in rows
        .into_iter()
        .flatten()
        .filter_map(|r| r["metadataParts"].as_array())
        .flatten()
    {
        let value = text(&part["text"]);
        let channel = find(&part["text"], "browseId")
            .and_then(Value::as_str)
            .filter(|s| s.starts_with("UC"));
        // The "View full playlist" link is navigation, not information.
        let is_link = find(&part["text"], "browseId")
            .and_then(Value::as_str)
            .is_some_and(|s| s.starts_with("VL"));
        match channel {
            Some(c) if author.is_empty() => {
                author = value;
                author_id = c.to_string();
            }
            _ if is_link => {}
            _ => details.push(value),
        }
    }

    // Playlists also preview a few video titles: keep only the short facts.
    if kind == "playlist" {
        details.retain(|d| d.chars().count() <= 40 && !d.contains(" · "));
    }
    let is_live = v["contentImage"].to_string().contains("BADGE_STYLE_LIVE");
    let mut duration = String::new();
    if badge.contains(':') {
        duration = badge;
    } else if kind == "playlist" {
        details.insert(0, badge);
    }
    Some(Item {
        kind,
        id,
        title: text(&meta["title"]),
        author,
        author_id,
        thumbnail,
        duration,
        details: join(&details),
        is_live,
    })
}

fn short(v: &Value) -> Option<Item> {
    let id = find(v, "videoId")?.as_str()?.to_string();
    let thumbnail = format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg");
    Some(Item {
        kind: "video",
        id,
        title: text(&v["overlayMetadata"]["primaryText"]),
        thumbnail,
        details: join(&[text(&v["overlayMetadata"]["secondaryText"]), "Shorts".into()]),
        ..Default::default()
    })
}

pub fn channel_header(response: &Value) -> Option<ChannelHeader> {
    let meta = find(response.get("metadata")?, "channelMetadataRenderer")?;
    let header = response.get("header").unwrap_or(&Value::Null);
    let rows = find(header, "metadataRows").and_then(Value::as_array);
    let details: Vec<String> = rows
        .into_iter()
        .flatten()
        .filter_map(|r| r["metadataParts"].as_array())
        .flatten()
        .map(|p| text(&p["text"]))
        .collect();
    let banner = find(header, "imageBannerViewModel")
        .and_then(|b| find(b, "sources"))
        .map(best_image);
    Some(ChannelHeader {
        id: str_at(meta, "/externalId").to_string(),
        title: str_at(meta, "/title").to_string(),
        avatar: best_image(&meta["avatar"]["thumbnails"]),
        banner: banner.unwrap_or_default(),
        description: str_at(meta, "/description").to_string(),
        details: join(&details),
    })
}
