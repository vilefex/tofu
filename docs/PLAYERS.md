<sub>[← README](../README.md) · [Features](FEATURES.md) · [Players](PLAYERS.md) · [Architecture](ARCHITECTURE.md) · [Building](BUILDING.md) · [Troubleshooting](TROUBLESHOOTING.md)</sub>

# 🎬 Players

## Playback modes

| Mode | What the player receives | When to use it |
|---|---|---|
| **Adaptive** | A local HLS playlist with video, audio tracks and subtitles | The usual choice |
| **Direct** | One stream as a single file | Players that dislike HLS |
| **Manifest** | YouTube's own HLS manifest | Live streams, or when offered in the quality list |

If YouTube only serves part of the streams, Tofu falls back to the manifest when one exists.

## 🤖 Android

Any app that accepts `video/*` is listed. Tofu passes the title, subtitles and, when needed, the
`User-Agent` header.

* **Watch** sends a lighter playlist: the best H.264 video (when there is one) and at most two audio
  tracks. FFmpeg-based phone players do not adapt between qualities, and many phones cannot decode AV1.
* **Quality → Auto** sends every quality and track.
* **Stream through the app** (on by default) relays media through Tofu: players need no special headers
  and expired URLs are renewed during playback. A notification keeps the app alive meanwhile.

## 🍏 iOS

| Player | Title passed | Subtitle passed |
|---|:---:|:---:|
| Outplayer | ✅ | |
| VLC | | ✅ |
| Infuse | ✅ | ✅ |
| SenPlayer | ✅ | ✅ |
| nPlayer, VidHub, Fileball, iPlay, SVPlayer, Tracy | | |

The table describes the launch link. Subtitles listed inside an adaptive playlist are available to any
player that reads them. There is also **Copy URL** and **Share…**.

iOS suspends Tofu about 30 seconds after you switch to the player. Playback goes on, but a quality or
track that was not loaded by then may need reopening from Tofu.
