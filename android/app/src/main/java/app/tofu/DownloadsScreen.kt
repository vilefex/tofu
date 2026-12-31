package app.tofu

import android.Manifest
import android.app.AlertDialog
import android.content.ClipData
import android.content.ContentValues
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.os.Handler
import android.os.Looper
import android.provider.MediaStore
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.BaseAdapter
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ListView
import android.widget.ProgressBar
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import kotlin.concurrent.thread

class DownloadsScreen(activity: MainActivity) : Screen(activity) {
    override val view = FrameLayout(activity)
    override val title = t("Загрузки", "Downloads")
    private var records = listOf<JSONObject>()
    private val handler = Handler(Looper.getMainLooper())
    private var shown = false
    private val empty = activity.column(32).apply {
        gravity = Gravity.CENTER
        addView(activity.icon(R.drawable.ic_download, SEPARATOR), LinearLayout.LayoutParams(activity.dp(72), activity.dp(72)))
        add(activity.label(t("Здесь появятся загрузки", "Downloads will appear here"), 16f, MUTED).apply {
            gravity = Gravity.CENTER
        }, margin = 12)
    }

    private val adapter = object : BaseAdapter() {
        override fun getCount() = records.size
        override fun getItem(position: Int) = records[position]
        override fun getItemId(position: Int) = position.toLong()
        override fun getView(position: Int, convertView: View?, parent: ViewGroup): View {
            val row = convertView as? DownloadRow ?: DownloadRow(activity)
            row.bind(records[position])
            return row
        }
    }

    private val tick = Runnable { refresh() }

    init {
        val list = ListView(activity).apply { divider = null }
        list.adapter = adapter
        list.setOnItemClickListener { _, _, i, _ -> records.getOrNull(i)?.let(::actions) }
        view.addView(list)
        view.addView(empty)
    }

    override fun onShow() {
        shown = true
        refresh()
    }

    override fun onHide() {
        shown = false
        handler.removeCallbacks(tick)
    }

    private fun refresh() {
        handler.removeCallbacks(tick)
        Core.request("downloads") { result ->
            records = (result.getOrNull() as? JSONArray)?.objects().orEmpty()
            empty.visibility = if (records.isEmpty()) View.VISIBLE else View.GONE
            adapter.notifyDataSetChanged()
            // Poll only while something is moving.
            if (shown && records.any { it.str("state") == "running" || it.str("state") == "queued" }) {
                handler.removeCallbacks(tick)
                handler.postDelayed(tick, 700)
            }
        }
    }

    private fun command(method: String, id: String) {
        Core.request(method, "download_id" to id) { result ->
            result.onFailure { activity.toast(it.message) }
            if (method == "retry") KeepAliveService.start(activity)
            refresh()
        }
    }

    private fun files(record: JSONObject): List<File> =
        record.getJSONArray("files").objects().map { File(record.str("dir"), it.str("name")) }.filter { it.isFile }

    private fun actions(record: JSONObject) {
        val id = record.str("id")
        val choices = mutableListOf<Choice>()
        fun add(label: String, icon: Int, danger: Boolean = false, action: () -> Unit) {
            choices.add(Choice(label, icon, danger = danger, action = action))
        }
        val state = record.str("state")
        if (state == "done") {
            add(t("Открыть в плеере", "Open in player"), R.drawable.ic_play) { play(record) }
            add(t("Открыть отдельный файл…", "Open a single file…"), R.drawable.ic_list) { openFile(record) }
            add(t("Сохранить на устройство", "Save to device"), R.drawable.ic_download) { save(files(record)) }
            add(t("Поделиться файлами", "Share files"), R.drawable.ic_copy) { share(files(record)) }
        }
        if (state == "running" || state == "queued") {
            add(t("Отменить", "Cancel"), R.drawable.ic_close) { command("cancel", id) }
        }
        if (state == "failed" || state == "cancelled") {
            add(t("Повторить", "Retry"), R.drawable.ic_refresh) { command("retry", id) }
        }
        add(t("Открыть страницу видео", "Open video page"), R.drawable.ic_player) {
            activity.open("video", record.str("video_id"), "")
        }
        add(t("Удалить", "Delete"), R.drawable.ic_close, danger = true) {
            AlertDialog.Builder(activity).setMessage(t("Удалить загрузку и файлы?", "Delete this download and its files?"))
                .setNegativeButton(t("Отмена", "Cancel"), null)
                .setPositiveButton(t("Удалить", "Delete")) { _, _ -> command("delete", id) }.show()
        }
        activity.choose(record.str("title"), choices)
    }

    private fun subtitleLinks(record: JSONObject) = record.getJSONArray("files").objects()
        .filter { it.str("role") == "subtitle" }
        .map { SubtitleLink(FilesProvider.uri(activity, File(record.str("dir"), it.str("name"))), it.str("label")) }

    /** A merged file opens directly; separate tracks are combined through a local playlist. */
    private fun play(record: JSONObject) {
        val entries = record.getJSONArray("files").objects()
        val muxed = entries.firstOrNull { it.str("role") == "video" }
        if (muxed != null) return openEntry(record, muxed)
        Core.request("export_download", "download_id" to record.str("id")) { result ->
            val playlist = (result.getOrNull() as? JSONObject)?.str("playlist").orEmpty()
            if (playlist.isNotEmpty()) {
                Players.open(
                    activity, Uri.parse(playlist), record.str("title"),
                    durationSeconds = record.optLong("duration_seconds"),
                )
            } else {
                openFile(record)
            }
        }
    }

    private fun openEntry(record: JSONObject, entry: JSONObject) {
        val file = File(record.str("dir"), entry.str("name"))
        val role = entry.str("role")
        val video = role == "video" || role == "video_only"
        Players.open(
            activity, FilesProvider.uri(activity, file), record.str("title"),
            mime = FilesProvider.mime(file.name),
            subtitles = if (video) subtitleLinks(record) else emptyList(),
        )
    }

    private fun openFile(record: JSONObject) {
        val entries = record.getJSONArray("files").objects()
        activity.choose(t("Файл", "File"), entries.map { entry -> Choice(entry.str("name")) { openEntry(record, entry) } })
    }

    private fun share(files: List<File>) {
        if (files.isEmpty()) return
        val uris = ArrayList(files.map { FilesProvider.uri(activity, it) })
        val intent = Intent(Intent.ACTION_SEND_MULTIPLE)
            .setType("*/*")
            .putParcelableArrayListExtra(Intent.EXTRA_STREAM, uris)
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        intent.clipData = ClipData.newRawUri(null, uris[0]).apply { uris.drop(1).forEach { addItem(ClipData.Item(it)) } }
        activity.startActivity(Intent.createChooser(intent, t("Поделиться", "Share")))
    }

    /** Copies into the public Download/Tofu folder. */
    private fun save(files: List<File>) {
        if (Build.VERSION.SDK_INT < 29 &&
            activity.checkSelfPermission(Manifest.permission.WRITE_EXTERNAL_STORAGE) != PackageManager.PERMISSION_GRANTED
        ) {
            activity.requestPermissions(arrayOf(Manifest.permission.WRITE_EXTERNAL_STORAGE), 2)
            activity.toast(t("Разрешите доступ и повторите", "Grant access and try again"))
            return
        }
        activity.toast(t("Сохраняю…", "Saving…"))
        val context = activity.applicationContext
        thread {
            val result = runCatching {
                for (file in files) {
                    if (Build.VERSION.SDK_INT >= 29) {
                        val values = ContentValues().apply {
                            put(MediaStore.MediaColumns.DISPLAY_NAME, file.name)
                            put(MediaStore.MediaColumns.MIME_TYPE, FilesProvider.mime(file.name))
                            put(MediaStore.MediaColumns.RELATIVE_PATH, Environment.DIRECTORY_DOWNLOADS + "/Tofu")
                        }
                        val resolver = context.contentResolver
                        val target = resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values)
                            ?: error("MediaStore")
                        try {
                            resolver.openOutputStream(target)!!.use { out -> file.inputStream().use { it.copyTo(out) } }
                        } catch (e: Exception) {
                            resolver.delete(target, null, null)
                            throw e
                        }
                    } else {
                        @Suppress("DEPRECATION")
                        val downloads = Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS)
                        file.copyTo(File(File(downloads, "Tofu"), file.name), overwrite = true)
                    }
                }
            }
            handler.post {
                context.toast(
                    result.fold({ t("Сохранено в Download/Tofu", "Saved to Download/Tofu") }, { it.message }),
                )
            }
        }
    }
}

private class DownloadRow(activity: MainActivity) : LinearLayout(activity) {
    private val title = activity.label("", 15f, bold = true, lines = 2)
    private val status = activity.label("", 12f, MUTED, lines = 3)
    private val progress = ProgressBar(activity, null, android.R.attr.progressBarStyleHorizontal).apply {
        max = 1000
        progressTintList = tint(ACCENT)
        indeterminateTintList = tint(ACCENT)
    }

    init {
        orientation = VERTICAL
        setPadding(activity.dp(12), activity.dp(5), activity.dp(12), activity.dp(5))
        val card = activity.column(14).apply { background = rounded(activity, SURFACE, 14) }
        card.add(title, margin = 0)
        card.add(status, margin = 0)
        card.add(progress, margin = 0)
        add(card, margin = 0)
    }

    fun bind(record: JSONObject) {
        title.text = record.str("title")
        val done = record.optLong("downloaded")
        val total = record.optLong("total")
        val state = record.str("state")
        status.text = when (state) {
            "queued" -> t("В очереди", "Queued")
            "running" -> "${formatSize(done)} / ${formatSize(total)}"
            "done" -> {
                val kinds = record.getJSONArray("files").objects().map { it.str("label") }.joinToString(", ")
                "${formatSize(done)} • $kinds"
            }
            "cancelled" -> t("Отменено", "Cancelled")
            else -> t("Ошибка: ", "Error: ") + record.str("error")
        }
        progress.visibility = if (state == "running") View.VISIBLE else View.GONE
        progress.isIndeterminate = total <= 0
        progress.progress = if (total > 0) (done * 1000 / total).toInt() else 0
    }
}
