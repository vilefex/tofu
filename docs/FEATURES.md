<sub>[← README](../README.md) · [Features](FEATURES.md) · [Players](PLAYERS.md) · [Architecture](ARCHITECTURE.md) · [Building](BUILDING.md) · [Troubleshooting](TROUBLESHOOTING.md)</sub>

# ✨ Features

[Search](#-search) · [Links](#-links) · [Watching](#-watching) · [Downloads](#-downloads) · [Settings](#-settings)

The app has four tabs: **Search**, **Link**, **Downloads** and **Settings**.

## 🔎 Search

* Videos, channels and playlists, filtered by type.
* Suggestions while typing (can be turned off).
* Further pages load as you scroll.
* Channel pages with videos, Shorts, live streams and playlists.

## 🔗 Links

The Link tab accepts a full URL, a bare video id, an `@handle`, or text that contains a link.
Recognised: `youtu.be`, `youtube.com` (`watch`, `shorts`, `live`, `embed`, `playlist`, `channel`, `c`,
`user`), `music.youtube.com`, `gaming.youtube.com`, `youtube-nocookie.com` and `vnd.youtube:`.

* **Android:** share text to Tofu, or open a YouTube link with it. Android 12+ may require enabling the
  links in the system's app settings (*Open by default*).
* **iOS:** `tofu://open?url=<youtube link>` works from Shortcuts and share sheets.

## 🎬 Watching

A video page shows the cover, title, author, views, date and description. **Watch** starts with the quality
and audio track from Settings. From the same page you can pick another quality or player, open a single
stream, or copy a link. Playback modes are explained in [PLAYERS.md](PLAYERS.md).

## ⬇️ Downloads

* Choose video quality, one or several audio tracks, subtitles, cover and description.
* Optional merge into one MP4 (H.264 or AV1 video with AAC audio).
* Files are fetched in 4 MB chunks by 4 workers, two tasks at a time; interrupted downloads resume.
* Subtitles are saved as SRT or VTT.
* **One tap download** skips the dialog and uses your settings.
* **Android:** files can be saved to `Download/Tofu`. **iOS:** share them, or save to Files or Photos.
* If stream access is refused, the cover and description can still be saved.
* A live stream can be downloaded after it ends.

## ⚙️ Settings

| Group | Options |
|---|---|
| Player | Default player, or ask every time |
| Playback | Watch quality, audio in the device language |
| Compatibility (Android) | Stream through the app |
| Age restriction | Try 18+ videos through YouTube's embedded player (off by default, asks for confirmation) |
| Downloads | Quality, one tap, merge, subtitles and format, cover, description, warning on mobile data |
| Search | Default filter, suggestions |
| YouTube content | Language and country |
