package app.tofu

import android.app.AlertDialog
import android.net.Uri
import android.widget.ArrayAdapter
import android.widget.CheckBox
import android.widget.ImageView
import android.widget.ProgressBar
import android.widget.ScrollView
import android.widget.Spinner
import org.json.JSONArray
import org.json.JSONObject

class VideoScreen(activity: MainActivity, private val id: String) : Screen(activity) {
    override val view = ScrollView(activity)
    private val body = activity.column(8)
    private val watchUrl = "https://www.youtube.com/watch?v=$id"

    init {
        view.addView(body)
        load(false)
    }

    private fun load(refresh: Boolean) {
        body.removeAllViews()
        body.add(ProgressBar(activity))
        Core.request("video", "id" to id, "refresh" to refresh) { result ->
            body.removeAllViews()
            result.onSuccess { render(it as JSONObject) }.onFailure {
                body.add(activity.label(it.message.orEmpty(), color = MUTED), margin = 16)
                body.add(activity.button(t("Повторить", "Retry")) { load(true) })
            }
        }
    }

    private fun render(video: JSONObject) {
        val info = video.getJSONObject("info")
        val streams = video.getJSONArray("streams").objects()
        val subtitles = video.getJSONArray("subtitles").objects()
        val title = info.str("title")

        val cover = ImageView(activity).apply {
            scaleType = ImageView.ScaleType.CENTER_CROP
            adjustViewBounds = true
            background = rounded(activity, SURFACE)
        }
        val screenWidth = activity.resources.displayMetrics.widthPixels
        body.add(cover, MATCH, (screenWidth - activity.dp(24)) * 9 / 16)
        Images.load(cover, info.str("thumbnail"), 720)

        body.add(activity.label(title, 18f, bold = true).apply { setTextIsSelectable(true) })
        val facts = listOf(
            if (info.optBoolean("is_live")) "● LIVE" else formatDuration(info.optLong("duration_seconds")),
            views(info.str("views")),
            info.str("published").substringBefore('T'),
        ).filter { it.isNotEmpty() }
        body.add(activity.label(facts.joinToString(" • "), 13f, MUTED))
        if (info.str("author").isNotEmpty()) {
            body.add(activity.button(info.str("author")) {
                if (info.str("author_id").isNotEmpty()) activity.open("channel", info.str("author_id"), info.str("author"))
            })
        }

        val error = video.str("error")
        if (error.isNotEmpty()) {
            body.add(activity.label(t("Потоки недоступны: ", "Streams unavailable: ") + error, color = 0xFFFF8A80.toInt()), margin = 8)
            body.add(activity.button(t("Повторить", "Retry")) { load(true) })
        } else {
            body.add(activity.button(t("▶  Смотреть (все качества)", "▶  Watch (all qualities)"), primary = true) {
                export(title, "mode" to "adaptive")
            })
            body.add(activity.button(t("Выбрать качество и дорожку", "Choose quality and audio")) {
                chooseQuality(title, streams, video.optBoolean("has_manifest"))
            })
        }
        if (error.isEmpty() || subtitles.isNotEmpty()) {
            body.add(activity.button(t("⬇  Скачать", "⬇  Download"), primary = error.isEmpty()) {
                chooseDownload(streams, subtitles)
            })
        } else {
            // The cover and description do not depend on stream access.
            body.add(activity.button(t("Сохранить обложку и описание", "Save cover and description")) {
                startDownload("thumbnail" to true, "description" to true)
            })
        }
        if (streams.isNotEmpty()) {
            body.add(activity.button(t("Ссылки на потоки", "Stream links")) { streamLinks(title, streams) })
        }
        body.add(activity.button(t("Копировать ссылку на видео", "Copy video link")) {
            Players.copy(activity, title, watchUrl)
        })
        body.add(activity.label(info.str("description"), 14f).apply { setTextIsSelectable(true) }, margin = 8)
    }

    private fun views(raw: String): String =
        if (raw.isNotEmpty() && raw.all { it.isDigit() }) "$raw ${t("просмотров", "views")}" else raw

    private fun describe(s: JSONObject): String {
        val codec = s.str("codecs").substringBefore('.')
        val kind = when {
            !s.optBoolean("has_video") -> listOf(s.str("audio_name"), if (s.optBoolean("drc")) "DRC" else "")
                .filter { it.isNotEmpty() }.joinToString(" ")
            s.optBoolean("has_audio") -> t("со звуком", "with audio")
            else -> t("без звука", "no audio")
        }
        return listOf(s.str("label"), s.str("extension"), codec, kind, formatSize(s.optLong("size")))
            .filter { it.isNotEmpty() }.joinToString(" · ")
    }

    private fun pick(title: String, labels: List<String>, chosen: (Int) -> Unit) {
        AlertDialog.Builder(activity).setTitle(title)
            .setItems(labels.toTypedArray()) { _, i -> chosen(i) }.show()
    }

    /** Audio language is only asked when there is more than one. */
    private fun chooseAudio(streams: List<JSONObject>, chosen: (String?) -> Unit) {
        val tracks = streams.filter { !it.optBoolean("has_video") && it.str("container") == "mp4" }
        if (tracks.map { it.str("audio_id") }.distinct().size < 2) return chosen(null)
        pick(t("Аудиодорожка", "Audio track"), tracks.map(::describe)) { chosen(tracks[it].str("key")) }
    }

    private fun chooseQuality(title: String, streams: List<JSONObject>, hasManifest: Boolean) {
        val labels = mutableListOf(t("Авто — все качества и дорожки", "Auto — all qualities and tracks"))
        val actions = mutableListOf({ export(title, "mode" to "adaptive") })
        // Adaptive MP4 gets the audio attached through a local playlist, muxed streams play as is.
        streams.filter { it.optBoolean("has_video") && (it.str("container") == "mp4") }.forEach { s ->
            labels.add(describe(s).replace(t("без звука", "no audio"), t("+ звук", "+ audio")))
            actions.add {
                if (s.optBoolean("has_audio")) {
                    export(title, "mode" to "direct", "video_key" to s.str("key"))
                } else {
                    chooseAudio(streams) { audio ->
                        export(title, "mode" to "adaptive", "video_key" to s.str("key"), "audio_key" to audio)
                    }
                }
            }
        }
        labels.add(t("Только звук", "Audio only"))
        actions.add { chooseAudio(streams) { export(title, "mode" to "adaptive", "audio_only" to true, "audio_key" to it) } }
        if (hasManifest) {
            labels.add(t("HLS-манифест YouTube", "YouTube HLS manifest"))
            actions.add { export(title, "mode" to "manifest") }
        }
        pick(t("Качество", "Quality"), labels) { actions[it]() }
    }

    private fun streamLinks(title: String, streams: List<JSONObject>) {
        pick(t("Отдельный поток", "Single stream"), streams.map(::describe)) { i ->
            val stream = streams[i]
            val key = if (stream.optBoolean("has_video")) "video_key" else "audio_key"
            pick(stream.str("label"), listOf(t("Открыть в плеере", "Open in player"), t("Копировать URL", "Copy URL"))) { action ->
                export(title, "mode" to "direct", key to stream.str("key"), copy = action == 1)
            }
        }
    }

    private fun export(title: String, vararg args: Pair<String, Any?>, copy: Boolean = false) {
        activity.toast(t("Готовлю поток…", "Preparing stream…"))
        Core.request("export", "id" to id, *args) { result ->
            result.onSuccess {
                val export = it as JSONObject
                if (copy) {
                    Players.copy(activity, title, export.str("url"))
                    return@request
                }
                val subtitles = export.getJSONArray("subtitles").objects()
                    .map { s -> SubtitleLink(Uri.parse(s.str("url")), s.str("name")) }
                Players.open(
                    activity, Uri.parse(export.str("url")), title,
                    subtitles = subtitles,
                    userAgent = export.str("user_agent"),
                    durationSeconds = export.optLong("duration_seconds"),
                )
            }.onFailure { activity.toast(it.message) }
        }
    }

    private fun chooseDownload(streams: List<JSONObject>, subtitles: List<JSONObject>) {
        val videos = streams.filter { it.optBoolean("has_video") }
        val audios = streams.filter { !it.optBoolean("has_video") }
        val panel = activity.column(16)
        fun heading(text: String) = panel.add(activity.label(text, 13f, ACCENT, bold = true))
        fun check(text: String, checked: Boolean = false) = CheckBox(activity).apply {
            this.text = text
            isChecked = checked
        }.also { panel.add(it, margin = 0) }

        heading(t("Видео", "Video"))
        val names = listOf(t("Не скачивать", "None")) + videos.map(::describe)
        val spinner = Spinner(activity).apply {
            adapter = ArrayAdapter(activity, android.R.layout.simple_spinner_dropdown_item, names)
            // Streams are sorted best first: default to the best MP4 up to 1080p.
            val best = videos.indexOfFirst {
                !it.optBoolean("has_audio") && it.str("container") == "mp4" && it.optInt("height") <= 1080
            }
            setSelection(if (best >= 0) best + 1 else minOf(1, names.size - 1))
        }
        panel.add(spinner)

        if (audios.isNotEmpty()) heading(t("Аудиодорожки", "Audio tracks"))
        val preferred = audios.firstOrNull { it.str("container") == "mp4" && it.optBoolean("audio_default") && !it.optBoolean("drc") }
            ?: audios.firstOrNull { it.str("container") == "mp4" && !it.optBoolean("drc") }
        val audioChecks = audios.map { check(describe(it), it === preferred) }

        if (subtitles.isNotEmpty()) heading(t("Субтитры", "Subtitles"))
        val subtitleChecks = subtitles.map { check(it.str("name")) }

        heading(t("Дополнительно", "Extras"))
        val merge = check(t("Объединить видео и звук (MP4)", "Merge video and audio (MP4)"), true)
        val vtt = check(t("Субтитры в VTT вместо SRT", "Subtitles as VTT instead of SRT"))
        val thumbnail = check(t("Обложка", "Cover image"))
        val description = check(t("Описание", "Description"))

        AlertDialog.Builder(activity)
            .setTitle(t("Скачать", "Download"))
            .setView(ScrollView(activity).apply { addView(panel) })
            .setNegativeButton(t("Отмена", "Cancel"), null)
            .setPositiveButton(t("Скачать", "Download")) { _, _ ->
                val picked = JSONArray()
                subtitles.filterIndexed { i, _ -> subtitleChecks[i].isChecked }.forEach {
                    picked.put(JSONObject().put("lang", it.str("lang")).put("auto", it.optBoolean("auto")))
                }
                val keys = JSONArray()
                audios.filterIndexed { i, _ -> audioChecks[i].isChecked }.forEach { keys.put(it.str("key")) }
                startDownload(
                    "video_key" to videos.getOrNull(spinner.selectedItemPosition - 1)?.str("key"),
                    "audio_keys" to keys,
                    "subtitles" to picked,
                    "sub_format" to if (vtt.isChecked) "vtt" else "srt",
                    "thumbnail" to thumbnail.isChecked,
                    "description" to description.isChecked,
                    "merge" to merge.isChecked,
                )
            }
            .show()
    }

    private fun startDownload(vararg args: Pair<String, Any?>) {
        Core.request("download", "id" to id, *args) { result ->
            result.onSuccess {
                KeepAliveService.start(activity)
                activity.toast(t("Добавлено в загрузки", "Added to downloads"))
            }.onFailure { activity.toast(it.message) }
        }
    }
}
