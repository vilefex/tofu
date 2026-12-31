# Tofu

[Русская версия](README.ru.md)

A small, fast YouTube client for Android and iOS: search, channels, video details, external
players and downloads. The core and the parser are Rust; the interfaces are native Kotlin and
Swift. No WebView, no Google API key, no account.

## Features

- Search videos, channels and playlists, with suggestions and on-demand paging.
- Channel pages (videos, Shorts, live, playlists).
- Link field for videos, Shorts, live streams, channels, `@handles` and playlists.
- External players: every quality and audio track behind one local HLS URL, single streams,
  or YouTube's own manifest. Android: mpv-android, VLC, MX Player, Just Player and anything
  accepting `video/*`. iOS: Outplayer, VLC, nPlayer, Infuse, SenPlayer, VidHub.
- Downloads: video, separate audio tracks, subtitles (SRT/VTT), cover, description.
  Optional merge of video and audio into one MP4 by a built-in Rust muxer (no ffmpeg).
- Resumable, parallel, chunked transfers.

## Install

Take `tofu-universal.apk` or `tofu.ipa` from the Releases page. The IPA is unsigned unless the
repository has Apple signing secrets: sideload it with AltStore, SideStore, Sideloadly or
TrollStore.

## Build

    cargo test --workspace                 # core; ffmpeg enables the media tests
    scripts/build-android.sh               # JDK 17, Android SDK + NDK 27, Gradle 8.10
    scripts/build-ios.sh && scripts/package-ipa.sh   # macOS, Xcode, XcodeGen

## CI and signing

`.github/workflows/ci.yml` checks the core, builds both apps and publishes them on `v*` tags.

Android release key (required for tags; keep it, updates must use the same key):

    keytool -genkeypair -v -keystore tofu.jks -alias tofu -keyalg RSA -keysize 4096 -validity 10000
    base64 -w0 tofu.jks      # secret TOFU_KEYSTORE_BASE64

Also set `TOFU_KEYSTORE_PASSWORD`, `TOFU_KEY_ALIAS` and, if different, `TOFU_KEY_PASSWORD`.

Optional iOS signing: `IOS_CERTIFICATE_BASE64`, `IOS_CERTIFICATE_PASSWORD`, `IOS_PROFILE_BASE64`,
`IOS_SIGN_IDENTITY`, `IOS_PROFILE_NAME`, `IOS_TEAM_ID` (variable `IOS_EXPORT_METHOD`).

## Limitations

- YouTube changes its private API without notice. Player identities live in one file,
  `core/src/clients.rs`; update it when streams stop resolving.
- YouTube may answer "Sign in to confirm you're not a bot" (common for VPN and data centre
  addresses). Details remain visible; streams do not. Signing in is not supported.
- Private and members-only videos are not available.
- Merging needs MP4 video (H.264/AV1) with AAC audio; WebM tracks are saved separately.
- Android relays media through the app by default (Settings → Compatibility), so players need
  no special headers and expired URLs are renewed mid-playback. iOS cannot: it suspends the app.
- The "18+" option (off by default) retries refused videos as YouTube's embedded player. Most
  age-restricted videos still require a signed-in account, which is not supported.
- The local playlist lives inside the app. iOS suspends it about 30 s after you switch to the
  player: playback continues, but a rendition not loaded by then may need a re-open.
- iOS pauses downloads in the background; interrupted ones resume when you return.

Use Tofu only for content you are allowed to download, and respect YouTube's terms.

## Licence

MIT
