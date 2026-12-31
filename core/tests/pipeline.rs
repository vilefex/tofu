//! End to end checks of the media pipeline against real fragmented MP4 files.
//! Needs `ffmpeg`/`ffprobe`; the test is skipped when they are missing.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use tofu_core::hls::{self, SubtitleEntry};
use tofu_core::http::Http;
use tofu_core::server::{Server, Session, SubtitleSource, Track};
use tofu_core::video::Stream;
use tofu_core::{download, mux};

fn run(program: &str, args: &[&str]) -> String {
    let out = Command::new(program).args(args).output().expect(program);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{program} {args:?}: {err}");
    assert!(!err.contains("Invalid data") && !err.contains("error reading"), "{err}");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Same layout as YouTube DASH: ftyp, moov, sidx, then moof/mdat pairs.
fn generate(path: &Path, args: &[&str]) {
    let mut all = vec!["-v", "error", "-y"];
    all.extend_from_slice(args);
    all.extend_from_slice(&[
        "-movflags",
        "+dash+delay_moov+global_sidx",
        "-frag_duration",
        "1000000",
        "-f",
        "mp4",
    ]);
    all.push(path.to_str().unwrap());
    run("ffmpeg", &all);
}

fn codecs(input: &str) -> String {
    run(
        "ffprobe",
        &[
            "-v",
            "error",
            "-show_entries",
            "stream=codec_type,codec_name",
            "-of",
            "csv=p=0",
            input,
        ],
    )
}

fn packets(input: &str, stream: &str) -> usize {
    let args = [
        "-v",
        "error",
        "-select_streams",
        stream,
        "-count_packets",
        "-show_entries",
        "stream=nb_read_packets",
        "-of",
        "csv=p=0",
        input,
    ];
    run("ffprobe", &args).lines().next().unwrap().trim().parse().unwrap()
}

#[test]
fn mux_hls_and_resume() {
    if Command::new("ffmpeg").arg("-version").output().is_err() {
        eprintln!("ffmpeg not installed, skipping");
        return;
    }
    let dir: PathBuf = std::env::temp_dir().join(format!("tofu-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let video = dir.join("v.mp4");
    let audio_a = dir.join("a.m4a");
    let audio_b = dir.join("b.m4a");
    generate(
        &video,
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=640x360:rate=30:duration=8",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-g",
            "30",
        ],
    );
    generate(
        &audio_a,
        &["-f", "lavfi", "-i", "sine=frequency=440:duration=8", "-c:a", "aac"],
    );
    generate(
        &audio_b,
        &["-f", "lavfi", "-i", "sine=frequency=880:duration=8", "-c:a", "aac"],
    );

    // Merging keeps every packet of every track.
    let merged = dir.join("merged.mp4");
    mux::merge(&[&video, &audio_a, &audio_b], &merged, &|| false).unwrap();
    let merged = merged.to_str().unwrap().to_string();
    assert_eq!(codecs(&merged).lines().count(), 3);
    assert_eq!(packets(&merged, "v:0"), packets(video.to_str().unwrap(), "v:0"));
    assert_eq!(packets(&merged, "a:0"), packets(audio_a.to_str().unwrap(), "a:0"));
    assert_eq!(packets(&merged, "a:1"), packets(audio_b.to_str().unwrap(), "a:0"));
    run(
        "ffmpeg",
        &["-v", "error", "-i", &merged, "-map", "0", "-f", "null", "-"],
    );
    run(
        "ffmpeg",
        &["-v", "error", "-ss", "5", "-i", &merged, "-t", "1", "-f", "null", "-"],
    );
    assert!(mux::merge(&[&video, &audio_a], &dir.join("x.mp4"), &|| true).is_err());

    // The local HLS session is playable by ffmpeg, the engine behind mpv.
    let srt = dir.join("s.srt");
    std::fs::write(&srt, "1\n00:00:01,000 --> 00:00:02,000\nhello\n\n").unwrap();
    let http = Http::default();
    let server = Server::start(http.clone()).unwrap();
    let v = Stream {
        codecs: "avc1.4d401e".into(),
        has_video: true,
        width: 640,
        height: 360,
        fps: 30,
        bitrate: 500_000,
        ..Default::default()
    };
    let a = Stream {
        codecs: "mp4a.40.2".into(),
        has_audio: true,
        bitrate: 128_000,
        audio_id: "en.4".into(),
        audio_name: "English".into(),
        ..Default::default()
    };
    let b = Stream {
        audio_id: "ru.3".into(),
        audio_name: "Russian".into(),
        ..a.clone()
    };
    let subtitles = [SubtitleEntry {
        lang: "en".into(),
        name: "English".into(),
    }];
    let base = server.publish(Session {
        master: Some(hls::master(&[&v], &[&a, &b], &subtitles)),
        tracks: [&video, &audio_a, &audio_b]
            .iter()
            .map(|p| Track::file((*p).clone()).unwrap())
            .collect(),
        subtitles: vec![(
            SubtitleEntry {
                lang: "en".into(),
                name: "English".into(),
            },
            SubtitleSource::File(srt),
        )],
        duration: 8,
        relay: None,
    });
    let master = format!("{base}master.m3u8");
    let found = codecs(&master);
    assert!(found.contains("h264") && found.matches("aac").count() >= 2, "{found}");
    run(
        "ffmpeg",
        &[
            "-v", "error", "-i", &master, "-map", "0:v", "-map", "0:a", "-f", "null", "-",
        ],
    );
    let vtt = http.get_text(&format!("{base}s/0.vtt"), &[]).unwrap();
    assert!(
        vtt.starts_with("WEBVTT") && vtt.contains("00:00:01.000 --> 00:00:02.000"),
        "{vtt}"
    );
    assert!(http.get_text(&format!("{base}m/9.m3u8"), &[]).is_err());

    // Ranged download (served by the same server) reproduces the file byte for byte.
    let big = dir.join("big.mp4");
    generate(
        &big,
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=1280x720:rate=30:duration=20",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-qp",
            "8",
            "-g",
            "30",
        ],
    );
    let original = std::fs::read(&big).unwrap();
    assert!(
        original.len() as u64 > 2 * download::CHUNK,
        "test file too small: {}",
        original.len()
    );
    let base = server.publish(Session {
        master: None,
        tracks: vec![Track::file(big).unwrap()],
        subtitles: vec![],
        duration: 20,
        relay: None,
    });
    let url = format!("{base}f/0");
    let target = dir.join("copy.mp4");
    let (cancel, progress) = (AtomicBool::new(false), AtomicU64::new(0));

    // First attempt: the initial URL is dead (404) until it gets refreshed.
    let current = std::sync::Mutex::new(format!("{base}f/7"));
    let source = || (current.lock().unwrap().clone(), "test");
    let refresh = |_: &str| {
        *current.lock().unwrap() = url.clone();
        Ok(())
    };
    let size = original.len() as u64;
    assert!(download::fetch(&http, &source, &refresh, size, &target, &cancel, &progress).is_err());
    refresh("").unwrap();
    download::fetch(&http, &source, &refresh, size, &target, &cancel, &progress).unwrap();
    assert_eq!(std::fs::read(&target).unwrap(), original);
    assert_eq!(progress.load(Ordering::Relaxed), size);

    // Unknown size falls back to sequential ranges.
    let target = dir.join("copy2.mp4");
    let progress = AtomicU64::new(0);
    download::fetch(&http, &source, &refresh, 0, &target, &cancel, &progress).unwrap();
    assert_eq!(std::fs::read(&target).unwrap(), original);

    // Relay: a dead URL is renewed, and the stream comes through byte for byte.
    let upstream = format!("{url}.mp4");
    let dead = |codecs: &str, has_video: bool| Stream {
        url: format!("{base}f/7.mp4"),
        container: "mp4".into(),
        codecs: codecs.into(),
        has_video,
        has_audio: !has_video,
        size,
        ..Default::default()
    };
    let good = upstream.clone();
    let relayed = server.publish(Session {
        master: None,
        tracks: vec![Track::direct(&dead("avc1.4d401f", true), "test")],
        subtitles: vec![],
        duration: 20,
        relay: Some(Box::new(move |_| Ok((good.clone(), "test", size)))),
    });
    let file = format!("{relayed}r/0.mp4");
    let got = http.get_bytes_range(&file, "player", 0, size - 1).unwrap();
    assert!(got == original, "relayed {} of {} bytes", got.len(), original.len());
    let middle = http.get_bytes_range(&file, "player", 3_000_000, 5_500_000).unwrap();
    assert!(middle == original[3_000_000..=5_500_000]);
    assert!(http.get_bytes_range(&file, "player", size, size + 1).is_err());
    assert!(codecs(&file).contains("h264"));

    // A refreshed URL pointing at a different file must not be spliced in.
    let other = upstream.clone();
    let relayed = server.publish(Session {
        master: None,
        tracks: vec![Track::direct(&dead("avc1.4d401f", true), "test")],
        subtitles: vec![],
        duration: 20,
        relay: Some(Box::new(move |_| Ok((other.clone(), "test", size + 1)))),
    });
    assert!(http
        .get_bytes_range(&format!("{relayed}r/0.mp4"), "player", 0, 9)
        .is_err());

    // Relayed adaptive playback: every playlist entry points at this server.
    let sources = server.publish(Session {
        master: None,
        tracks: [&video, &audio_a]
            .iter()
            .map(|p| Track::file((*p).clone()).unwrap())
            .collect(),
        subtitles: vec![],
        duration: 8,
        relay: None,
    });
    let remote = |i: usize, path: &Path, codecs: &str, has_video: bool| {
        let local = Track::file(path.to_path_buf()).unwrap();
        Stream {
            url: format!("{sources}f/{i}.mp4"),
            size: std::fs::metadata(path).unwrap().len(),
            init: Some(local.init),
            index: Some(local.index),
            width: 640,
            height: 360,
            ..dead(codecs, has_video)
        }
    };
    let v = remote(0, &video, "avc1.4d401e", true);
    let a = remote(1, &audio_a, "mp4a.40.2", false);
    let relayed = server.publish(Session {
        master: Some(hls::master(&[&v], &[&a], &[])),
        tracks: [&v, &a].iter().map(|s| Track::remote(s, "test").unwrap()).collect(),
        subtitles: vec![],
        duration: 8,
        relay: Some(Box::new(|_| Err(tofu_core::error::Error::Cancelled))),
    });
    let playlist = http.get_text(&format!("{relayed}m/0.m3u8"), &[]).unwrap();
    assert!(
        playlist.contains(&format!("{relayed}r/0.mp4")) && !playlist.contains("/f/"),
        "{playlist}"
    );
    let master = format!("{relayed}master.m3u8");
    run(
        "ffmpeg",
        &[
            "-v", "error", "-i", &master, "-map", "0:v", "-map", "0:a", "-f", "null", "-",
        ],
    );

    std::fs::remove_dir_all(dir).unwrap();
}
