package app.tofu

import android.app.AlertDialog
import android.content.ClipboardManager
import android.os.Handler
import android.os.Looper
import android.text.Editable
import android.text.InputType
import android.text.TextWatcher
import android.view.View
import android.view.ViewGroup
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import android.widget.AbsListView
import android.widget.ArrayAdapter
import android.widget.BaseAdapter
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.HorizontalScrollView
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ListView
import android.widget.ProgressBar
import org.json.JSONArray
import org.json.JSONObject

abstract class Screen(val activity: MainActivity) {
    abstract val view: View
    open fun onShow() {}
    open fun onHide() {}
}

/** Row of mutually exclusive buttons. */
class Chips(activity: MainActivity, options: List<Pair<String, String>>, onSelect: (String) -> Unit) {
    val view = HorizontalScrollView(activity).apply { isHorizontalScrollBarEnabled = false }

    init {
        val row = activity.row()
        val buttons = mutableListOf<android.widget.Button>()
        fun mark(selected: Int) = buttons.forEachIndexed { i, b ->
            b.background = rounded(activity, if (i == selected) ACCENT else SURFACE)
            b.setTextColor(if (i == selected) 0xFF111214.toInt() else -1)
        }
        options.forEachIndexed { index, (key, title) ->
            val button = activity.button(title) {
                mark(index)
                onSelect(key)
            }
            buttons.add(button)
            row.add(button, WRAP, activity.dp(40), margin = 3)
        }
        mark(0)
        view.addView(row)
    }
}

/** Endless list of videos, channels and playlists; the next page is loaded on demand. */
class PagedList(private val activity: MainActivity) {
    private val items = mutableListOf<JSONObject>()
    private var method = ""
    private var args: Array<Pair<String, Any?>> = emptyArray()
    private var continuation = ""
    private var loading = false
    private var generation = 0
    var onFirstPage: (JSONObject) -> Unit = {}

    val view = FrameLayout(activity)
    private val list = ListView(activity).apply { divider = null }
    private val status = activity.label("", color = MUTED).apply { setPadding(activity.dp(24), activity.dp(24), activity.dp(24), 0) }

    private val adapter = object : BaseAdapter() {
        override fun getCount() = items.size
        override fun getItem(position: Int) = items[position]
        override fun getItemId(position: Int) = position.toLong()
        override fun getView(position: Int, convertView: View?, parent: ViewGroup): View {
            val row = convertView as? ItemRow ?: ItemRow(activity)
            row.bind(items[position])
            return row
        }
    }

    init {
        list.adapter = adapter
        view.addView(list)
        view.addView(status)
        list.setOnItemClickListener { _, _, position, _ ->
            val item = items.getOrNull(position) ?: return@setOnItemClickListener
            activity.open(item.str("kind"), item.str("id"), item.str("title"))
        }
        list.setOnScrollListener(object : AbsListView.OnScrollListener {
            override fun onScrollStateChanged(v: AbsListView?, state: Int) {}
            override fun onScroll(v: AbsListView?, first: Int, visible: Int, total: Int) {
                if (total > 0 && first + visible >= total - 4 && continuation.isNotEmpty()) fetch()
            }
        })
    }

    fun load(method: String, vararg args: Pair<String, Any?>) {
        this.method = method
        this.args = arrayOf(*args)
        generation++
        loading = false
        continuation = ""
        items.clear()
        adapter.notifyDataSetChanged()
        fetch()
    }

    private fun fetch() {
        if (loading) return
        loading = true
        val first = items.isEmpty()
        if (first) status.text = t("Загрузка…", "Loading…")
        val request = generation
        Core.request(method, *args, "continuation" to continuation) { result ->
            if (request != generation) return@request
            loading = false
            result.onSuccess {
                val page = it as JSONObject
                val more = page.getJSONArray("items").objects()
                items.addAll(more)
                continuation = if (more.isEmpty()) "" else page.str("continuation")
                if (first) onFirstPage(page)
                adapter.notifyDataSetChanged()
                status.text = if (items.isEmpty()) t("Ничего не найдено", "Nothing found") else ""
            }.onFailure {
                if (first) {
                    status.text = "${it.message}\n\n${t("Нажмите, чтобы повторить", "Tap to retry")}"
                    status.setOnClickListener { _ -> fetch() }
                } else {
                    activity.toast(it.message)
                    continuation = ""
                }
            }
        }
    }
}

private class ItemRow(activity: MainActivity) : LinearLayout(activity) {
    private val image = ImageView(activity).apply {
        scaleType = ImageView.ScaleType.CENTER_CROP
        background = rounded(activity, SURFACE)
        clipToOutline = true
    }
    private val title = activity.label("", 15f, bold = true, lines = 2)
    private val author = activity.label("", 13f, MUTED, lines = 1)
    private val details = activity.label("", 12f, MUTED, lines = 2)

    init {
        orientation = HORIZONTAL
        setPadding(activity.dp(8), activity.dp(4), activity.dp(8), activity.dp(4))
        add(image, activity.dp(136), activity.dp(77))
        val text = activity.column()
        listOf(title, author, details).forEach { text.add(it, margin = 0) }
        add(text, 0, WRAP, 1f)
    }

    fun bind(item: JSONObject) {
        val kind = item.str("kind")
        image.layoutParams.width = context.dp(if (kind == "channel") 77 else 136)
        Images.load(image, item.str("thumbnail"), 360)
        title.text = item.str("title")
        author.text = item.str("author")
        author.visibility = if (item.str("author").isEmpty()) View.GONE else View.VISIBLE
        val badge = when {
            item.optBoolean("is_live") -> "● LIVE"
            kind == "playlist" -> t("Плейлист", "Playlist")
            kind == "channel" -> t("Канал", "Channel")
            else -> item.str("duration")
        }
        details.text = listOf(badge, item.str("details")).filter { it.isNotEmpty() }.joinToString(" • ")
    }
}

class SearchScreen(activity: MainActivity) : Screen(activity) {
    override val view = activity.column()
    private val results = PagedList(activity)
    private val suggestions = ListView(activity).apply { visibility = View.GONE }
    private val handler = Handler(Looper.getMainLooper())
    private var filter = "all"
    private var query = ""
    private var typing = true

    private val input = EditText(activity).apply {
        hint = t("Поиск видео и каналов", "Search videos and channels")
        isSingleLine = true
        imeOptions = EditorInfo.IME_ACTION_SEARCH
        inputType = InputType.TYPE_CLASS_TEXT
    }

    init {
        view.add(input)
        view.add(Chips(activity, listOf(
            "all" to t("Все", "All"),
            "videos" to t("Видео", "Videos"),
            "channels" to t("Каналы", "Channels"),
            "playlists" to t("Плейлисты", "Playlists"),
        )) {
            filter = it
            if (query.isNotEmpty()) search(query)
        }.view)
        val stack = FrameLayout(activity)
        stack.addView(results.view)
        stack.addView(suggestions.apply { setBackgroundColor(0xFF111214.toInt()) })
        view.add(stack, MATCH, 0, 1f, 0)

        input.setOnEditorActionListener { _, _, _ ->
            search(input.text.toString())
            true
        }
        val suggest = Runnable {
            val typed = input.text.toString().trim()
            if (typed.length < 2) {
                suggestions.visibility = View.GONE
                return@Runnable
            }
            Core.request("suggest", "query" to typed) { result ->
                val list = result.getOrNull() as? JSONArray ?: return@request
                if (!typing || input.text.toString().trim() != typed) return@request
                val words = List(list.length()) { list.getString(it) }
                suggestions.adapter = ArrayAdapter(activity, android.R.layout.simple_list_item_1, words)
                suggestions.visibility = View.VISIBLE
            }
        }
        input.addTextChangedListener(object : TextWatcher {
            override fun afterTextChanged(s: Editable?) {
                handler.removeCallbacks(suggest)
                if (typing) handler.postDelayed(suggest, 250)
            }
            override fun beforeTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {}
            override fun onTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) { typing = true }
        })
        suggestions.setOnItemClickListener { parent, _, position, _ -> search(parent.getItemAtPosition(position) as String) }
    }

    private fun search(text: String) {
        val trimmed = text.trim()
        if (trimmed.isEmpty()) return
        query = trimmed
        if (input.text.toString() != trimmed) input.setText(trimmed)
        typing = false
        suggestions.visibility = View.GONE
        activity.getSystemService(InputMethodManager::class.java).hideSoftInputFromWindow(input.windowToken, 0)
        input.clearFocus()
        results.load("search", "query" to trimmed, "filter" to filter)
    }
}

class ChannelScreen(activity: MainActivity, private val id: String, name: String) : Screen(activity) {
    override val view = activity.column()

    init {
        val avatar = ImageView(activity)
        val title = activity.label(name, 18f, bold = true, lines = 2)
        val details = activity.label("", 13f, MUTED, lines = 2)
        val header = activity.row()
        header.add(avatar, activity.dp(56), activity.dp(56))
        val text = activity.column()
        text.add(title, margin = 0)
        text.add(details, margin = 0)
        header.add(text, 0, WRAP, 1f)
        view.add(header)

        val list = PagedList(activity)
        list.onFirstPage = { page ->
            page.optJSONObject("header")?.let { h ->
                title.text = h.str("title")
                details.text = h.str("details")
                Images.load(avatar, h.str("avatar"), 160)
                val about = h.str("description")
                header.setOnClickListener {
                    AlertDialog.Builder(activity).setTitle(h.str("title")).setMessage(about)
                        .setPositiveButton("OK", null).show()
                }
            }
        }
        view.add(Chips(activity, listOf(
            "videos" to t("Видео", "Videos"),
            "shorts" to "Shorts",
            "streams" to t("Трансляции", "Live"),
            "playlists" to t("Плейлисты", "Playlists"),
        )) { list.load("channel", "id" to id, "tab" to it) }.view)
        view.add(list.view, MATCH, 0, 1f, 0)
        list.load("channel", "id" to id, "tab" to "videos")
    }
}

class PlaylistScreen(activity: MainActivity, id: String, name: String) : Screen(activity) {
    override val view = activity.column()

    init {
        view.add(activity.label(name.ifEmpty { t("Плейлист", "Playlist") }, 18f, bold = true, lines = 2), margin = 8)
        val list = PagedList(activity)
        view.add(list.view, MATCH, 0, 1f, 0)
        list.load("playlist", "id" to id)
    }
}

class LinkScreen(activity: MainActivity) : Screen(activity) {
    override val view = activity.column(12)
    private val input = EditText(activity).apply {
        hint = "https://youtu.be/…"
        inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI or InputType.TYPE_TEXT_FLAG_MULTI_LINE
    }
    private val progress = ProgressBar(activity).apply { visibility = View.GONE }

    init {
        view.add(activity.label(t("Ссылка YouTube", "YouTube link"), 20f, bold = true))
        view.add(activity.label(t(
            "Видео, Shorts, трансляция, канал или плейлист",
            "Video, Short, live stream, channel or playlist",
        ), color = MUTED))
        view.add(input)
        view.add(activity.button(t("Вставить из буфера", "Paste from clipboard")) {
            val clip = activity.getSystemService(ClipboardManager::class.java).primaryClip
            val text = clip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(activity)?.toString().orEmpty()
            if (text.isNotBlank()) submit(text)
        })
        view.add(activity.button(t("Открыть", "Open"), primary = true) { submit(input.text.toString()) })
        view.add(progress)
    }

    fun submit(text: String) {
        input.setText(text)
        progress.visibility = View.VISIBLE
        Core.request("resolve_link", "text" to text) { result ->
            progress.visibility = View.GONE
            result.onSuccess {
                val link = it as JSONObject
                activity.open(link.str("kind"), link.str("id"), "")
            }.onFailure { activity.toast(it.message) }
        }
    }
}
