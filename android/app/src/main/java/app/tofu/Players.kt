package app.tofu

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Intent
import android.net.Uri

class SubtitleLink(val uri: Uri, val name: String)

/** Hands a stream or file to mpv-android, VLC, MX Player, Just Player and friends. */
object Players {
    fun open(
        activity: Activity,
        uri: Uri,
        title: String,
        mime: String = "video/*",
        subtitles: List<SubtitleLink> = emptyList(),
        userAgent: String = "",
        durationSeconds: Long = 0,
    ) {
        val intent = Intent(Intent.ACTION_VIEW)
            .setDataAndType(uri, mime)
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            .putExtra("title", title) // mpv-android, VLC, MX Player, Just Player
        val clip = ClipData.newRawUri(title, uri)
        if (subtitles.isNotEmpty()) {
            val uris = subtitles.map { it.uri }.toTypedArray()
            intent.putExtra("subs", uris) // mpv-android, MX Player, Just Player
            intent.putExtra("subs.name", subtitles.map { it.name }.toTypedArray())
            intent.putExtra("subtitles_location", uris[0].toString()) // VLC
            uris.filter { it.scheme == "content" }.forEach { clip.addItem(ClipData.Item(it)) }
        }
        if (userAgent.isNotEmpty()) intent.putExtra("headers", arrayOf("User-Agent", userAgent))
        intent.clipData = clip

        // The local playlist server lives in this process.
        if (uri.host == "127.0.0.1") KeepAliveService.start(activity, maxOf(durationSeconds, 600) + 1800)
        try {
            activity.startActivity(Intent.createChooser(intent, t("Открыть в плеере", "Open with player")))
        } catch (_: ActivityNotFoundException) {
            activity.toast(t("Установите mpv-android или VLC", "Install mpv-android or VLC"))
        }
    }

    fun copy(activity: Activity, label: String, text: String) {
        activity.getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText(label, text))
        activity.toast(t("Скопировано", "Copied"))
    }
}
