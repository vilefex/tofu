<p align="center">
  <img src="docs/icon.png" width="128" height="128" alt="Tofu app icon">
</p>

<h1 align="center">Tofu</h1>

<p align="center">
  A YouTube video parser for external players, on Android and iOS.<br>
  Find a video, pull out its streams, watch them in the player you already like.
</p>

<p align="center">
  <a href="https://github.com/vilefex/tofu/actions/workflows/ci.yml"><img src="https://github.com/vilefex/tofu/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <img src="https://img.shields.io/badge/Android-8.0%2B-3DDC84?logo=android&logoColor=white" alt="Android 8.0+">
  <img src="https://img.shields.io/badge/iOS-15%2B-black?logo=apple" alt="iOS 15+">
  <img src="https://img.shields.io/badge/core-Rust-000000?logo=rust" alt="Rust core">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="MIT license"></a>
</p>

<p align="center">
  <b>English</b> · <a href="README.ru.md">Русский</a>
</p>

<p align="center">
  <a href="#-features">Features</a> ·
  <a href="#-how-it-works">How it works</a> ·
  <a href="#-players">Players</a> ·
  <a href="#-install">Install</a> ·
  <a href="#-build-from-source">Build</a> ·
  <a href="#-documentation">Docs</a>
</p>

---

Tofu does not play video itself. It reads YouTube, turns a page into plain stream URLs and playlists,
and hands them over. No WebView, no Google API key, no account.

## ✨ Features

| | |
|---|---|
| 🔎 **Search** | Videos, channels and playlists, with suggestions and paging as you scroll |
| 🔗 **Links** | Videos, Shorts, live streams, channels, `@handles` and playlists, pasted or shared |
| 🎞 **Streams** | Every quality and audio track behind one local HLS URL, a single stream, or YouTube's own manifest |
| 🎬 **Players** | One tap into mpv-android, VLC, Outplayer, Infuse and others |
| ⬇️ **Downloads** | Video, audio tracks, subtitles (SRT/VTT), cover and description; parallel and resumable |
| 🧵 **Muxing** | Video and audio merged into one MP4 by a built-in Rust muxer, no ffmpeg |
| 🌍 **Locale** | Russian or English interface; YouTube content language and country are configurable |

More detail in [FEATURES.md](docs/FEATURES.md).

## 🔗 How it works

```text
 link or search  ──▶  Rust core (parser)  ──▶  playlist on 127.0.0.1  ──▶  your player
                        │                       or a direct URL
                        └──▶  download manager  ──▶  files on your device
```

YouTube serves high qualities as separate video and audio files. Tofu reads the index of each one and
writes an HLS master playlist over their byte ranges, so the player sees all of them at once.

## 🎬 Players

| Platform | Players |
|---|---|
| 🤖 **Android** | mpv-android · VLC · MX Player · Just Player · any app that accepts `video/*` |
| 🍏 **iOS** | Outplayer · VLC · nPlayer · Infuse · SenPlayer · VidHub · Fileball · iPlay · SVPlayer · Tracy |

On iOS you can also copy or share the URL. Differences between players are covered in
[PLAYERS.md](docs/PLAYERS.md).

## 📲 Install

Get the files from [Releases](https://github.com/vilefex/tofu/releases) (published for every `v*` tag):

| File | How to install |
|---|---|
| `tofu-universal.apk` | Open it on the phone and allow installing from this source |
| `tofu.ipa` | Sideload with AltStore, SideStore, Sideloadly or TrollStore |
| `SHA256SUMS` | Checksums of both files |

If there is no release yet, [build from source](#-build-from-source) or take the artifacts of a
[CI run](https://github.com/vilefex/tofu/actions).

> The IPA is **unsigned** unless the repository has Apple signing secrets.

## 🛠 Build from source

Requires [rustup](https://rustup.rs). Android needs JDK 17, the Android SDK with NDK 27 and Gradle 8.10;
iOS needs macOS, Xcode and XcodeGen.

```bash
cargo test --workspace                            # core, on any OS
scripts/build-android.sh                          # dist/tofu-universal.apk
scripts/build-ios.sh && scripts/package-ipa.sh    # dist/tofu.ipa
```

Signing keys and releases are described in [BUILDING.md](docs/BUILDING.md).

## 📚 Documentation

| Document | About |
|---|---|
| [Features](docs/FEATURES.md) | Search, links, watching, downloads, settings |
| [Players](docs/PLAYERS.md) | Supported players and playback modes |
| [Architecture](docs/ARCHITECTURE.md) | Core modules, the bridge and its API |
| [Building](docs/BUILDING.md) | Local builds, CI, signing, releases |
| [Troubleshooting](docs/TROUBLESHOOTING.md) | Known limitations and what to do about them |

## 🤝 Feedback

Found a bug? [Open an issue](https://github.com/vilefex/tofu/issues/new).

## ⚖️ License and disclaimer

[MIT](LICENSE) © 2026 vilefex.

Tofu is an independent project, not affiliated with YouTube or Google. Download only what you have the
right to, and respect YouTube's terms.
