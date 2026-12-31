package app.tofu

import android.net.ConnectivityManager
import android.net.Uri
import android.view.View
import android.widget.ImageView
import android.widget.ProgressBar
import android.widget.ScrollView
import org.json.JSONArray
import org.json.JSONObject

class VideoScreen(activity: MainActivity, private val id: String) : Screen(activity) {
    override val view = ScrollView(activity)
    private val body = activity.column(8)
    private val watchUrl = "https://www.youtube.com/watch?v=$id"

    private var loaded: JSONObject? = null
    private var rendered = ""

    /** The settings that change what this screen shows. */
    private fun appearance() = "${Settings.watchQuality} ${Settings.oneTap} ${Settings.ageBypass}"

    override fun onShow() {
        val video = loaded ?: return
        if (rendered == appearance()) return
        // The age option changes which streams YouTube hands out.
        if (rendered.substringAfterLast(' ') != Settings.ageBypass.toString()) return load(true)
        body.removeAllViews()
        render(video)
    }

    init {
        view.addView(body)
        load(false)
    }

    private fun load(refresh: Boolean) {
        loaded = null
        body.removeAllViews()
        body.add(ProgressBar(activity).apply { indeterminateTintList = tint(ACCENT) }, margin = 32)
        Core.request("video", "id" to id, "refresh" to refresh) { result ->
            body.removeAllViews()
            result.onSuccess { render(it as JSONObject) }.onFailure {
                body.add(activity.label(it.message.orEmpty(), color = MUTED), margin = 16)
                body.add(activity.button(t("Повторить", "Retry"), icon = R.drawable.ic_refresh) { load(true) })
            }
        }
    }

    private fun render(video: JSONObject) {
        loaded = video
        rendered = appearance()
        val info = video.getJSONObject("info")
        val streams = video.getJSONArray("streams").objects()
        val subtitles = video.getJSONArray("subtitles").objects()
        val title = info.str("title")

        val cover = ImageView(activity).apply {
            scaleType = ImageView.ScaleType.CENTER_CROP
            background = rounded(activity, SURFACE, 16)
            clipToOutline = true
        }
        val screenWidth = activity.resources.displayMetrics.widthPixels
        body.add(cover, MATCH, (screenWidth - activity.dp(24)) * 9 / 16)
        Images.load(cover, info.str("thumbnail"), 720)

        body.add(activity.label(title, 20f, bold = true).apply { setTextIsSelectable(true) })
        val facts = listOf(
            if (info.optBoolean("is_live")) "● LIVE" else formatDuration(info.optLong("duration_seconds")),
            views(info.str("views")),
            info.str("published").substringBefore('T'),
        ).filter { it.isNotEmpty() }
        body.add(activity.label(facts.joinToString(" • "), 13f, MUTED))
        if (info.str("author").isNotEmpty()) {
            Group(activity, body).row(info.str("author"), accessory = activity.icon(R.drawable.ic_chevron, MUTED)) {
                if (info.str("author_id").isNotEmpty()) activity.open("channel", info.str("author_id"), info.str("author"))
            }
        }

        val error = video.str("error")
        val tiles = mutableListOf<View>()
        if (error.isNotEmpty()) {
            body.add(activity.label(t("Потоки недоступны: ", "Streams unavailable: ") + error, color = DANGER), margin = 8)
            body.add(activity.button(t("Повторить", "Retry"), icon = R.drawable.ic_refresh) { load(true) })
        } else {
            if (video.optBoolean("partial")) {
                body.add(activity.label(
                    t("YouTube отдаёт только начало этого видео. Нажмите «Повторить» или смените сеть.",
                        "YouTube only serves the beginning of this video. Retry or switch networks."),
                    color = DANGER), margin = 8)
                body.add(activity.button(t("Повторить", "Retry"), icon = R.drawable.ic_refresh) { load(true) })
            }
            val quality = Settings.qualityName(Settings.watchQuality)
            body.add(activity.button(t("Смотреть · ", "Watch · ") + quality, primary = true, icon = R.drawable.ic_play) {
                watch(title, streams)
            })
            tiles.add(activity.tile(t("Качество", "Quality"), R.drawable.ic_tune) {
                chooseQuality(title, streams, video.optBoolean("has_manifest"))
            })
            tiles.add(activity.tile(t("Другой плеер", "Other player"), R.drawable.ic_player) {
                watch(title, streams, ask = true)
            })
        }
        if (error.isEmpty() || subtitles.isNotEmpty()) {
            body.add(activity.button(t("Скачать", "Download"), icon = R.drawable.ic_download) {
                if (Settings.oneTap && error.isEmpty()) quickDownload(streams, subtitles)
                else chooseDownload(streams, subtitles)
            })
        } else {
            // The cover and description do not depend on stream access.
            body.add(activity.button(t("Сохранить обложку и описание", "Save cover and description"), icon = R.drawable.ic_download) {
                startDownload("thumbnail" to true, "description" to true)
            })
        }
        if (error.isEmpty() && Settings.oneTap) {
            tiles.add(activity.tile(t("Параметры загрузки", "Download options"), R.drawable.ic_download) {
                chooseDownload(streams, subtitles)
            })
        }
        if (streams.isNotEmpty()) {
            tiles.add(activity.tile(t("Потоки", "Streams"), R.drawable.ic_list) { streamLinks(title, streams) })
        }
        tiles.add(activity.tile(t("Копировать", "Copy link"), R.drawable.ic_copy) {
            Players.copy(activity, title, watchUrl)
        })
        // At most three in a row, so the captions fit on narrow phones.
        tiles.chunked(if (tiles.size == 4) 2 else 3).forEach { line ->
            val actions = activity.row()
            line.forEach { actions.add(it, 0, MATCH, 1f, 4) }
            body.add(actions, margin = 0)
        }

        val description = info.str("description")
        if (description.isNotEmpty()) {
            body.add(activity.label(description, 14f).apply {
                setTextIsSelectable(true)
                background = rounded(activity, SURFACE, 14)
                setPadding(activity.dp(14), activity.dp(12), activity.dp(14), activity.dp(12))
            }, margin = 6)
        }
    }

    /** Plays with the quality and audio track from the settings. */
    private fun watch(title: String, streams: List<JSONObject>, ask: Boolean = false) {
        val audio = Settings.pickAudio(streams)?.str("key")
        val quality = Settings.watchQuality
        if (quality == Settings.AUDIO) {
            return export(
                title, "mode" to "adaptive", "audio_only" to true, "audio_key" to audio,
                "compatible" to true, ask = ask,
            )
        }
        val video = if (quality == Settings.AUTO) null else Settings.pickVideo(streams, quality)
        if (video?.optBoolean("has_audio") == true) {
            export(title, "mode" to "direct", "video_key" to video.str("key"), ask = ask)
        } else {
            export(
                title, "mode" to "adaptive", "video_key" to video?.str("key"), "audio_key" to audio,
                "compatible" to true, ask = ask,
            )
        }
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
        activity.choose(title, labels.mapIndexed { i, label -> Choice(label) { chosen(i) } })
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

    private fun export(title: String, vararg args: Pair<String, Any?>, copy: Boolean = false, ask: Boolean = false) {
        activity.toast(t("Готовлю поток…", "Preparing stream…"))
        // A copied link must keep working without the app, so it is never relayed.
        Core.request("export", "id" to id, "relay" to (Settings.relay && !copy), *args) { result ->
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
                    ask = ask,
                )
            }.onFailure { activity.toast(it.message) }
        }
    }

    private fun subtitleRequest(picked: List<JSONObject>) = JSONArray().apply {
        picked.forEach { put(JSONObject().put("lang", it.str("lang")).put("auto", it.optBoolean("auto"))) }
    }

    /** Everything comes from the settings. */
    private fun quickDownload(streams: List<JSONObject>, subtitles: List<JSONObject>) {
        val subtitle = if (Settings.subtitles) Settings.pickSubtitle(subtitles) else null
        startDownload(
            "video_key" to Settings.pickVideo(streams, Settings.downloadQuality)?.str("key"),
            "audio_keys" to JSONArray(listOfNotNull(Settings.pickAudio(streams)?.str("key"))),
            "subtitles" to subtitleRequest(listOfNotNull(subtitle)),
            "sub_format" to if (Settings.vtt) "vtt" else "srt",
            "thumbnail" to Settings.cover,
            "description" to Settings.description,
            "merge" to Settings.merge,
        )
    }

    private fun chooseDownload(streams: List<JSONObject>, subtitles: List<JSONObject>) {
        val videos = streams.filter { it.optBoolean("has_video") }
        val audios = streams.filter { !it.optBoolean("has_video") }
        val sheet = Sheet(activity, t("Скачать", "Download"))
        val panel = sheet.content

        var video = Settings.pickVideo(streams, Settings.downloadQuality)
        val videoRows = mutableListOf<CheckRow>()
        if (videos.isNotEmpty()) {
            val group = Group(activity, panel, t("Видео (нажмите ещё раз, чтобы не скачивать)", "Video (tap again to skip)"))
            videos.forEach { stream ->
                videoRows.add(CheckRow(activity, group, describe(stream), stream === video) {
                    video = if (video === stream) null else stream
                    videoRows.forEachIndexed { i, row -> row.checked = videos[i] === video }
                })
            }
        }
        fun checks(header: String, items: List<JSONObject>, selected: JSONObject?, name: (JSONObject) -> String): List<CheckRow> {
            if (items.isEmpty()) return emptyList()
            val group = Group(activity, panel, header)
            val rows = mutableListOf<CheckRow>()
            items.forEachIndexed { i, item ->
                rows.add(CheckRow(activity, group, name(item), item === selected) { rows[i].checked = !rows[i].checked })
            }
            return rows
        }
        val audioRows = checks(t("Аудиодорожки", "Audio tracks"), audios, Settings.pickAudio(streams), ::describe)
        val subtitleRows = checks(
            t("Субтитры", "Subtitles"), subtitles,
            if (Settings.subtitles) Settings.pickSubtitle(subtitles) else null,
        ) { it.str("name") }

        var merge = Settings.merge
        var vtt = Settings.vtt
        var thumbnail = Settings.cover
        var description = Settings.description
        Group(activity, panel, t("Дополнительно", "Extras")).apply {
            switch(t("Объединить видео и звук (MP4)", "Merge video and audio (MP4)"), merge) { merge = it }
            switch(t("Субтитры в VTT вместо SRT", "Subtitles as VTT instead of SRT"), vtt) { vtt = it }
            switch(t("Обложка", "Cover image"), thumbnail) { thumbnail = it }
            switch(t("Описание", "Description"), description) { description = it }
        }

        sheet.footer(activity.button(t("Скачать", "Download"), primary = true, icon = R.drawable.ic_download) {
            sheet.dismiss()
            val keys = JSONArray()
            audios.filterIndexed { i, _ -> audioRows[i].checked }.forEach { keys.put(it.str("key")) }
            startDownload(
                "video_key" to video?.str("key"),
                "audio_keys" to keys,
                "subtitles" to subtitleRequest(subtitles.filterIndexed { i, _ -> subtitleRows[i].checked }),
                "sub_format" to if (vtt) "vtt" else "srt",
                "thumbnail" to thumbnail,
                "description" to description,
                "merge" to merge,
            )
        })
        sheet.show()
    }

    private fun startDownload(vararg args: Pair<String, Any?>) {
        val start = {
            Core.request("download", "id" to id, *args) { result ->
                result.onSuccess {
                    KeepAliveService.start(activity)
                    activity.toast(t("Добавлено в загрузки", "Added to downloads"))
                }.onFailure { activity.toast(it.message) }
            }
        }
        val metered = activity.getSystemService(ConnectivityManager::class.java).isActiveNetworkMetered
        if (Settings.warnMetered && metered) {
            activity.choose(
                t("Вы в мобильной или лимитной сети", "You are on a mobile or metered network"),
                listOf(Choice(t("Всё равно скачать", "Download anyway"), R.drawable.ic_download) { start() }),
            )
        } else {
            start()
        }
    }
}
