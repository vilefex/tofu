//! Parser checks against trimmed copies of InnerTube responses.

use serde_json::json;
use tofu_core::{parse, video, Engine};

#[test]
fn parses_new_and_old_list_layouts() {
    let response = json!({ "contents": [
        { "videoRenderer": {
            "videoId": "aqz-KE-bpKQ",
            "title": { "runs": [{ "text": "Big Buck Bunny" }] },
            "ownerText": { "runs": [{ "text": "Blender", "navigationEndpoint": { "browseEndpoint": { "browseId": "UCSMOQeBJ2RAnuFungnQOxLg" } } }] },
            "lengthText": { "simpleText": "10:35" },
            "thumbnail": { "thumbnails": [{ "url": "//i/1.jpg", "width": 1 }, { "url": "//i/2.jpg", "width": 2 }] }
        } },
        { "lockupViewModel": {
            "contentId": "PL123", "contentType": "LOCKUP_CONTENT_TYPE_PLAYLIST",
            "contentImage": { "collectionThumbnailViewModel": { "primaryThumbnail": { "thumbnailViewModel": {
                "image": { "sources": [{ "url": "https://i/p.jpg", "width": 3 }] },
                "overlays": [{ "thumbnailOverlayBadgeViewModel": { "thumbnailBadges": [{ "thumbnailBadgeViewModel": { "text": "95 videos" } }] } }]
            } } } },
            "metadata": { "lockupMetadataViewModel": { "title": { "content": "Conference" } } }
        } },
        { "continuationItemRenderer": { "continuationEndpoint": { "continuationCommand": { "token": "NEXT" } } } }
    ] });
    let page = parse::page(&response);
    assert_eq!(page.continuation.as_deref(), Some("NEXT"));
    assert_eq!(page.items.len(), 2);
    let v = &page.items[0];
    assert_eq!(
        (v.kind, v.author.as_str(), v.duration.as_str()),
        ("video", "Blender", "10:35")
    );
    assert_eq!(v.thumbnail, "https://i/2.jpg");
    assert_eq!(
        (page.items[1].kind, page.items[1].details.as_str()),
        ("playlist", "95 videos")
    );
}

#[test]
fn parses_player_streams() {
    let player = json!({
        "playabilityStatus": { "status": "OK" },
        "videoDetails": { "title": "T", "lengthSeconds": "635", "viewCount": "7" },
        "streamingData": {
            "expiresInSeconds": "21540",
            "formats": [{ "itag": 18, "url": "https://v/18", "mimeType": "video/mp4; codecs=\"avc1.42001E, mp4a.40.2\"", "height": 360, "qualityLabel": "360p" }],
            "adaptiveFormats": [
                { "itag": 137, "url": "https://v/137", "mimeType": "video/mp4; codecs=\"avc1.640028\"", "height": 1080, "fps": 30, "qualityLabel": "1080p",
                  "initRange": { "start": "0", "end": "740" }, "indexRange": { "start": "741", "end": "2000" }, "contentLength": "1000" },
                { "itag": 140, "url": "https://v/140en", "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"", "averageBitrate": 129500,
                  "audioTrack": { "id": "en.4", "displayName": "English original", "audioIsDefault": true },
                  "initRange": { "start": "0", "end": "1" }, "indexRange": { "start": "2", "end": "3" } },
                { "itag": 140, "url": "https://v/140ru", "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"", "averageBitrate": 129000,
                  "audioTrack": { "id": "ru.3", "displayName": "Russian" },
                  "initRange": { "start": "0", "end": "1" }, "indexRange": { "start": "2", "end": "3" } },
                { "itag": 251, "mimeType": "audio/webm; codecs=\"opus\"", "signatureCipher": "s=1" }
            ]
        },
        "captions": { "playerCaptionsTracklistRenderer": { "captionTracks": [
            { "baseUrl": "https://c", "languageCode": "en", "name": { "simpleText": "English" }, "kind": "asr" } ] } }
    });
    assert_eq!(video::playability_error(&player), None);
    let playback = video::playback(&player, "ua");
    assert_eq!(playback.streams.len(), 4, "ciphered formats are dropped");
    assert_eq!(playback.streams[0].itag, 137);
    assert_eq!(playback.expires_in, 21540);
    assert!(playback.subtitles[0].auto);
    let audio = tofu_core::hls::audio_tracks(&playback.streams, Some("140:ru.3:0"));
    assert_eq!(
        audio.iter().map(|a| a.audio_name.as_str()).collect::<Vec<_>>(),
        ["Russian", "English original"]
    );
    let videos = tofu_core::hls::video_variants(&playback.streams, None);
    assert_eq!(videos.len(), 1, "muxed formats stay out of the adaptive playlist");
    let master = tofu_core::hls::master(&videos, &audio, &[]);
    assert!(master.contains("LANGUAGE=\"ru\",DEFAULT=YES"), "{master}");
}

#[test]
fn engine_reports_errors_as_json() {
    let dir = std::env::temp_dir().join(format!("tofu-engine-{}", std::process::id()));
    let engine = Engine::new(&dir).unwrap();
    for request in [
        "nonsense",
        r#"{"method":"nope"}"#,
        r#"{"method":"video","id":"../x"}"#,
        r#"{"method":"download","id":"aqz-KE-bpKQ"}"#,
    ] {
        assert!(engine.handle(request).starts_with(r#"{"error":"#), "{request}");
    }
    assert_eq!(engine.handle(r#"{"method":"downloads"}"#), r#"{"ok":[]}"#);
    assert_eq!(
        engine.handle(r#"{"method":"resolve_link","text":"youtu.be/aqz-KE-bpKQ"}"#),
        r#"{"ok":{"id":"aqz-KE-bpKQ","kind":"video"}}"#
    );
    std::fs::remove_dir_all(dir).unwrap();
}

/// `cargo test -p tofu-core -- --ignored` talks to the real YouTube.
#[test]
#[ignore = "needs network access to youtube.com"]
fn live_browsing() {
    let dir = std::env::temp_dir().join(format!("tofu-live-{}", std::process::id()));
    let engine = Engine::new(&dir).unwrap();
    let call = |request: &str| -> serde_json::Value {
        let v: serde_json::Value = serde_json::from_str(&engine.handle(request)).unwrap();
        assert!(v["error"].is_null(), "{request}: {}", v["error"]);
        v["ok"].clone()
    };
    // Russian interface texts exercise the locale independent parts of the parser.
    call(r#"{"method":"configure","language":"ru","country":"RU"}"#);
    for filter in ["all", "videos", "channels", "playlists"] {
        let page = call(&format!(
            r#"{{"method":"search","query":"blender","filter":"{filter}"}}"#
        ));
        let items = page["items"].as_array().unwrap();
        assert!(items.len() > 5, "{filter}: {}", items.len());
        assert!(
            items.iter().all(|i| !i["title"].as_str().unwrap().is_empty()),
            "{filter}: {items:?}"
        );
        let token = page["continuation"].as_str().expect("continuation");
        let more = call(&format!(
            r#"{{"method":"search","filter":"{filter}","continuation":"{token}"}}"#
        ));
        assert!(!more["items"].as_array().unwrap().is_empty(), "{filter} page 2");
        println!(
            "{filter}: {} + {} e.g. {}",
            items.len(),
            more["items"].as_array().unwrap().len(),
            items[0]
        );
    }
    let channel = call(r#"{"method":"resolve_link","text":"@BlenderOfficial"}"#);
    assert_eq!(channel["id"], "UCSMOQeBJ2RAnuFungnQOxLg");
    for tab in ["videos", "shorts", "streams", "playlists"] {
        let page = call(&format!(
            r#"{{"method":"channel","id":"UCSMOQeBJ2RAnuFungnQOxLg","tab":"{tab}"}}"#
        ));
        let items = page["items"].as_array().unwrap();
        println!(
            "{tab}: {} {}",
            items.len(),
            items.first().map(ToString::to_string).unwrap_or_default()
        );
        println!("  header {}", page["header"]["details"]);
        assert!(!items.is_empty(), "{tab}");
        if tab == "playlists" {
            let id = items[0]["id"].as_str().unwrap();
            let list = call(&format!(r#"{{"method":"playlist","id":"{id}"}}"#));
            println!(
                "playlist: {} {}",
                list["items"].as_array().unwrap().len(),
                list["items"][0]
            );
            assert!(!list["items"].as_array().unwrap().is_empty());
        }
    }
    let suggestions = call(r#"{"method":"suggest","query":"rust"}"#);
    assert!(!suggestions.as_array().unwrap().is_empty());
    let video = call(r#"{"method":"video","id":"aqz-KE-bpKQ"}"#);
    println!(
        "{}\nstreams: {} error: {}",
        video["info"],
        video["streams"].as_array().unwrap().len(),
        video["error"]
    );
    std::fs::remove_dir_all(dir).unwrap();
}
