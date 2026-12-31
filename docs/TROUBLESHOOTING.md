<sub>[← README](../README.md) · [Features](FEATURES.md) · [Players](PLAYERS.md) · [Architecture](ARCHITECTURE.md) · [Building](BUILDING.md) · [Troubleshooting](TROUBLESHOOTING.md)</sub>

# 🩺 Troubleshooting

## Streams do not open

| Symptom | Cause and fix |
|---|---|
| "Sign in to confirm you're not a bot" | Common for VPN and data centre addresses. Switch networks. Signing in is not supported |
| Only the beginning of a video plays | YouTube gated the URLs. Retry or switch networks |
| Streams stopped resolving for every video | YouTube changed its private API. Update [`core/src/clients.rs`](../core/src/clients.rs) |
| Private or members-only video | Not available |
| Age-restricted video | Try the 18+ option. Most such videos still need an account |

## Player problems

* **Android:** keep *Stream through the app* on. If a player still fails, pick a lower quality or a single
  stream, or try mpv-android or VLC.
* **iOS:** if a track will not load after a pause, return to Tofu and open the video again.
* **iOS:** "Could not open …" means the player is not installed or did not accept the link. Use *Copy URL*.

## Downloads

* Merging needs MP4 video (H.264/AV1) with AAC audio. WebM tracks are saved separately.
* iOS pauses downloads in the background. They resume when you return.
