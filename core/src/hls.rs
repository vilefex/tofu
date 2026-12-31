//! Builds HLS playlists over fragmented MP4 byte ranges, so that external players
//! see every quality, audio track and subtitle of a video behind a single URL.

use crate::mp4::Segment;
use crate::video::{ByteRange, Stream};

pub struct SubtitleEntry {
    pub lang: String,
    pub name: String,
}

fn quote(s: &str) -> String {
    s.replace(['"', '\n', '\r'], "'")
}

fn mp4_only(s: &&Stream) -> bool {
    s.container == "mp4" && !(s.has_video && s.has_audio) && s.init.is_some() && s.index.is_some()
}

/// One video stream per resolution/frame rate, preferring H.264 for compatibility.
pub fn video_variants<'a>(streams: &'a [Stream], only: Option<&str>) -> Vec<&'a Stream> {
    let mut out: Vec<&Stream> = Vec::new();
    for s in streams.iter().filter(|s| s.has_video).filter(mp4_only) {
        if let Some(key) = only {
            if s.key() == key {
                out.push(s);
            }
            continue;
        }
        match out
            .iter_mut()
            .find(|o| (o.height, o.fps, o.hdr) == (s.height, s.fps, s.hdr))
        {
            Some(existing) => {
                if s.codecs.starts_with("avc1") && !existing.codecs.starts_with("avc1") {
                    *existing = s;
                }
            }
            None => out.push(s),
        }
    }
    out
}

/// Best AAC stream of every language; the preferred (or original) one comes first.
pub fn audio_tracks<'a>(streams: &'a [Stream], preferred: Option<&str>) -> Vec<&'a Stream> {
    let mut out: Vec<&Stream> = Vec::new();
    for s in streams.iter().filter(|s| !s.has_video && !s.drc).filter(mp4_only) {
        match out.iter_mut().find(|o| o.audio_id == s.audio_id) {
            Some(existing) => {
                if preferred == Some(s.key().as_str())
                    || (s.bitrate > existing.bitrate && preferred != Some(existing.key().as_str()))
                {
                    *existing = s;
                }
            }
            None => out.push(s),
        }
    }
    // An explicitly chosen DRC stream is not collected above.
    if let Some(chosen) = streams
        .iter()
        .find(|s| Some(s.key().as_str()) == preferred && !s.has_video && s.drc)
    {
        out.retain(|s| s.audio_id != chosen.audio_id);
        out.push(chosen);
    }
    out.sort_by_key(|s| (Some(s.key().as_str()) != preferred, !s.audio_default));
    out
}

/// Trims the playlist for phone players built on FFmpeg (mpv-android). They do not adapt:
/// they open every track up front and then play the biggest one, which YouTube only offers
/// as AV1 above 1080p, and many phones cannot decode that. Keeps the best H.264 video (if
/// there is any) and at most two audio tracks: the preferred one and the original.
pub fn compatible(videos: &mut Vec<&Stream>, audios: &mut Vec<&Stream>) {
    let best = videos
        .iter()
        .copied()
        .filter(|v| v.codecs.starts_with("avc1"))
        .max_by_key(|v| (v.height, v.fps, v.bitrate));
    // A single variant is either an explicit choice or all there is.
    if let Some(best) = best.filter(|_| videos.len() > 1) {
        *videos = vec![best];
    }
    // `audio_tracks` has already put the preferred track first.
    let mut index = 0;
    audios.retain(|a| {
        index += 1;
        index == 1 || a.audio_default
    });
    audios.truncate(2);
}

/// `uri(i)` must return the media playlist of `videos[i]`, then of `audios`, numbered consecutively.
pub fn master(videos: &[&Stream], audios: &[&Stream], subtitles: &[SubtitleEntry]) -> String {
    let mut out = String::from("#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-INDEPENDENT-SEGMENTS\n");
    let mut names: Vec<String> = Vec::new();
    for (i, a) in audios.iter().enumerate() {
        let mut name = if a.audio_name.is_empty() {
            "Original".to_string()
        } else {
            quote(&a.audio_name)
        };
        if names.contains(&name) {
            name = format!("{name} {}", i + 1);
        }
        names.push(name.clone());
        let lang = a.audio_id.split('.').next().filter(|l| !l.is_empty());
        let lang = lang.map(|l| format!(",LANGUAGE=\"{}\"", quote(l))).unwrap_or_default();
        out.push_str(&format!(
            "#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"audio\",NAME=\"{name}\"{lang},DEFAULT={},AUTOSELECT=YES,URI=\"m/{}.m3u8\"\n",
            if i == 0 { "YES" } else { "NO" },
            videos.len() + i
        ));
    }
    for (i, s) in subtitles.iter().enumerate() {
        out.push_str(&format!(
            "#EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"subs\",NAME=\"{}\",LANGUAGE=\"{}\",DEFAULT=NO,AUTOSELECT=NO,URI=\"s/{i}.m3u8\"\n",
            quote(&s.name),
            quote(&s.lang)
        ));
    }
    let subs = if subtitles.is_empty() {
        ""
    } else {
        ",SUBTITLES=\"subs\""
    };
    let audio_group = if audios.is_empty() { "" } else { ",AUDIO=\"audio\"" };
    let audio_rate = audios.iter().map(|a| a.bitrate).max().unwrap_or(0);
    for (i, v) in videos.iter().enumerate() {
        let mut codecs = v.codecs.clone();
        if let Some(a) = audios.first() {
            codecs = format!("{codecs},{}", a.codecs);
        }
        out.push_str(&format!(
            "#EXT-X-STREAM-INF:BANDWIDTH={},RESOLUTION={}x{},FRAME-RATE={},CODECS=\"{}\"{audio_group}{subs}\nm/{i}.m3u8\n",
            v.bitrate + audio_rate,
            v.width,
            v.height,
            v.fps.max(1),
            quote(&codecs),
        ));
    }
    if videos.is_empty() {
        // Audio only export: every track is its own variant.
        for (i, a) in audios.iter().enumerate() {
            out.push_str(&format!(
                "#EXT-X-STREAM-INF:BANDWIDTH={},CODECS=\"{}\"{subs}\nm/{i}.m3u8\n",
                a.bitrate, a.codecs
            ));
        }
    }
    out
}

/// FFmpeg based players (mpv, many iOS apps) refuse segments whose URL does not end in a media
/// extension. googlevideo ignores unsigned query parameters, so one is appended.
fn with_extension(url: &str) -> String {
    let path = url.split('?').next().unwrap_or(url);
    if path.ends_with(".mp4") {
        return url.to_string();
    }
    format!("{url}{}tofu=.mp4", if url.contains('?') { '&' } else { '?' })
}

pub fn media(url: &str, init: ByteRange, segments: &[Segment]) -> String {
    let url = &with_extension(url);
    let target = segments.iter().map(|s| s.seconds.ceil() as u64).max().unwrap_or(1);
    let mut out = format!(
        "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:{target}\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-MAP:URI=\"{url}\",BYTERANGE=\"{}@{}\"\n",
        init.end - init.start + 1,
        init.start
    );
    for s in segments {
        out.push_str(&format!(
            "#EXTINF:{:.3},\n#EXT-X-BYTERANGE:{}@{}\n{url}\n",
            s.seconds, s.size, s.offset
        ));
    }
    out.push_str("#EXT-X-ENDLIST\n");
    out
}

pub fn subtitle(uri: &str, seconds: u64) -> String {
    let seconds = seconds.max(1);
    format!("#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:{seconds}\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXTINF:{seconds},\n{uri}\n#EXT-X-ENDLIST\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compatible_keeps_best_h264_and_two_audios() {
        let video = |height, codecs: &str| Stream {
            height,
            codecs: codecs.into(),
            has_video: true,
            ..Default::default()
        };
        let audio = |id: &str, audio_default| Stream {
            audio_id: id.into(),
            audio_default,
            has_audio: true,
            ..Default::default()
        };
        let v = [video(2160, "av01"), video(1080, "avc1"), video(720, "avc1")];
        let a = [audio("ru", false), audio("de", false), audio("en", true)];
        let (mut videos, mut audios) = (v.iter().collect(), a.iter().collect());
        compatible(&mut videos, &mut audios);
        assert_eq!(videos.iter().map(|v| v.height).collect::<Vec<_>>(), [1080]);
        assert_eq!(
            audios.iter().map(|a| a.audio_id.as_str()).collect::<Vec<_>>(),
            ["ru", "en"]
        );
    }
}
