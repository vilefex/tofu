//! Recognises anything a user may paste into the link field.

#[derive(Debug, PartialEq, Eq)]
pub enum Link {
    Video(String),
    /// Channel id (`UC...`).
    Channel(String),
    Playlist(String),
    /// `@handle`, `/c/name`, `/user/name`: needs a server lookup.
    Vanity(String),
}

pub fn is_video_id(s: &str) -> bool {
    s.len() == 11 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn is_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 128 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Finds the first YouTube link (or bare video id / @handle) inside `text`.
pub fn parse(text: &str) -> Option<Link> {
    let text = text.trim();
    if is_video_id(text) {
        return Some(Link::Video(text.into()));
    }
    if let Some(handle) = text.strip_prefix('@') {
        if !handle.is_empty() && !handle.contains(char::is_whitespace) && !handle.contains('/') {
            return Some(Link::Vanity(format!("https://www.youtube.com/@{handle}")));
        }
    }
    text.split_whitespace().find_map(parse_url)
}

fn parse_url(raw: &str) -> Option<Link> {
    let raw = raw.trim_matches(|c| matches!(c, '<' | '>' | '"' | '\'' | '(' | ')' | ','));
    let rest = raw
        .strip_prefix("https://")
        .or_else(|| raw.strip_prefix("http://"))
        .or_else(|| raw.strip_prefix("vnd.youtube:"))
        .unwrap_or(raw);
    if raw.starts_with("vnd.youtube:") && is_video_id(rest) {
        return Some(Link::Video(rest.into()));
    }
    let rest = rest.split('#').next()?;
    let (host_path, query) = rest.split_once('?').unwrap_or((rest, ""));
    let (host, path) = host_path.split_once('/').unwrap_or((host_path, ""));
    let host = host.to_ascii_lowercase();
    let host = host
        .strip_prefix("www.")
        .or_else(|| host.strip_prefix("m."))
        .unwrap_or(&host);
    let param = |name: &str| {
        query.split('&').find_map(|kv| {
            kv.split_once('=')
                .filter(|(k, _)| *k == name)
                .map(|(_, v)| v.to_string())
        })
    };
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    let video = |id: &str| is_video_id(id).then(|| Link::Video(id.to_string()));

    if host == "youtu.be" {
        return video(segments.first()?);
    }
    if !matches!(
        host,
        "youtube.com" | "music.youtube.com" | "youtube-nocookie.com" | "gaming.youtube.com"
    ) {
        return None;
    }
    match segments.first().copied() {
        Some("watch") | None => match param("v") {
            Some(v) => video(&v),
            None => param("list").filter(|l| is_id(l)).map(Link::Playlist),
        },
        Some("shorts" | "live" | "embed" | "v" | "e") => video(segments.get(1)?),
        Some("playlist") => param("list").filter(|l| is_id(l)).map(Link::Playlist),
        Some("channel") => segments
            .get(1)
            .filter(|s| is_id(s))
            .map(|s| Link::Channel(s.to_string())),
        Some("c" | "user") => {
            let name = segments.get(1)?;
            Some(Link::Vanity(format!("https://www.youtube.com/{}/{name}", segments[0])))
        }
        Some(s) if s.starts_with('@') => Some(Link::Vanity(format!("https://www.youtube.com/{s}"))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_video_links() {
        for input in [
            "aqz-KE-bpKQ",
            "https://youtu.be/aqz-KE-bpKQ?si=abc",
            "https://www.youtube.com/watch?feature=share&v=aqz-KE-bpKQ&t=10s",
            "m.youtube.com/shorts/aqz-KE-bpKQ",
            "https://youtube.com/live/aqz-KE-bpKQ?feature=shared",
            "https://music.youtube.com/watch?v=aqz-KE-bpKQ&list=RDAMVM",
            "https://www.youtube-nocookie.com/embed/aqz-KE-bpKQ",
            "vnd.youtube:aqz-KE-bpKQ",
            "Look at this: https://youtu.be/aqz-KE-bpKQ !",
        ] {
            assert_eq!(parse(input), Some(Link::Video("aqz-KE-bpKQ".into())), "{input}");
        }
    }

    #[test]
    fn recognises_channels_and_playlists() {
        assert_eq!(
            parse("https://www.youtube.com/channel/UCSMOQeBJ2RAnuFungnQOxLg/videos"),
            Some(Link::Channel("UCSMOQeBJ2RAnuFungnQOxLg".into()))
        );
        assert_eq!(
            parse("@BlenderOfficial"),
            Some(Link::Vanity("https://www.youtube.com/@BlenderOfficial".into()))
        );
        assert_eq!(
            parse("https://youtube.com/playlist?list=PL123_-a"),
            Some(Link::Playlist("PL123_-a".into()))
        );
    }

    #[test]
    fn rejects_other_input() {
        assert_eq!(parse("https://example.com/watch?v=aqz-KE-bpKQ"), None);
        assert_eq!(parse("how to make tofu"), None);
        assert_eq!(parse("https://notyoutube.com/watch?v=aqz-KE-bpKQ"), None);
    }
}
