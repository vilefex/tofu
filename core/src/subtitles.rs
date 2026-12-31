//! YouTube `json3` captions to SRT / WebVTT.

use crate::error::Result;
use serde_json::Value;

pub struct Cue {
    start_ms: u64,
    end_ms: u64,
    text: String,
}

/// URL of the `json3` flavour of a caption track.
pub fn json3_url(base: &str) -> String {
    let base: Vec<&str> = base.split('&').filter(|p| !p.starts_with("fmt=")).collect();
    format!("{}&fmt=json3", base.join("&"))
}

pub fn parse_json3(body: &str) -> Result<Vec<Cue>> {
    let value: Value = serde_json::from_str(body)?;
    let mut cues: Vec<Cue> = Vec::new();
    for event in value["events"].as_array().into_iter().flatten() {
        let text: String = event["segs"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| s["utf8"].as_str())
            .collect();
        let text = text.trim().replace("\n\n", "\n");
        if text.is_empty() {
            continue;
        }
        let start_ms = event["tStartMs"].as_u64().unwrap_or(0);
        // Auto generated captions overlap each other: cut the previous one.
        if let Some(previous) = cues.last_mut() {
            if previous.end_ms > start_ms && start_ms > previous.start_ms {
                previous.end_ms = start_ms;
            }
        }
        cues.push(Cue {
            start_ms,
            end_ms: start_ms + event["dDurationMs"].as_u64().unwrap_or(2000),
            text,
        });
    }
    Ok(cues)
}

fn stamp(ms: u64, separator: char) -> String {
    format!(
        "{:02}:{:02}:{:02}{separator}{:03}",
        ms / 3_600_000,
        ms / 60_000 % 60,
        ms / 1000 % 60,
        ms % 1000
    )
}

pub fn to_srt(cues: &[Cue]) -> String {
    cues.iter()
        .enumerate()
        .map(|(i, c)| {
            format!(
                "{}\n{} --> {}\n{}\n\n",
                i + 1,
                stamp(c.start_ms, ','),
                stamp(c.end_ms, ','),
                c.text
            )
        })
        .collect()
}

pub fn to_vtt(cues: &[Cue]) -> String {
    let body: String = cues
        .iter()
        .map(|c| {
            let text = c.text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
            format!("{} --> {}\n{text}\n\n", stamp(c.start_ms, '.'), stamp(c.end_ms, '.'))
        })
        .collect();
    format!("WEBVTT\n\n{body}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_and_trims_overlaps() {
        let json = r#"{"events":[{"tStartMs":0,"dDurationMs":5000,"segs":[{"utf8":"a <b>"}]},
            {"tStartMs":1000,"segs":[{"utf8":"\n"}]},
            {"tStartMs":3723004,"dDurationMs":10,"segs":[{"utf8":"x"},{"utf8":"y"}]},
            {"tStartMs":3723009,"dDurationMs":10,"segs":[{"utf8":"z"}]}]}"#;
        let cues = parse_json3(json).unwrap();
        let srt = to_srt(&cues);
        assert!(srt.starts_with("1\n00:00:00,000 --> 00:00:05,000\na <b>\n\n"));
        assert!(srt.contains("01:02:03,004 --> 01:02:03,009\nxy"));
        assert!(to_vtt(&cues).contains("a &lt;b&gt;"));
    }

    #[test]
    fn replaces_format_parameter() {
        assert_eq!(
            json3_url("https://x/api?v=1&fmt=srv3&l=en"),
            "https://x/api?v=1&l=en&fmt=json3"
        );
    }
}
