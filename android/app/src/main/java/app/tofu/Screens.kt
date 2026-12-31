package app.tofu

import android.app.AlertDialog
import android.content.ClipboardManager
import android.graphics.drawable.ColorDrawable
import android.os.Handler
import android.os.Looper
import android.text.Editable
import android.text.InputType
import android.text.TextWatcher
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import android.widget.AbsListView
import android.widget.ArrayAdapter
import android.widget.BaseAdapter
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ListView
import android.widget.ProgressBar
import org.json.JSONArray
import org.json.JSONObject

abstract class Screen(val activity: MainActivity) {
    abstract val view: View
    open val title: String = ""
    open fun onShow() {}
    open fun onHide() {}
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
    private val status = activity.label("", 15f, MUTED).apply {
        gravity = Gravity.CENTER_HORIZONTAL
        setPadding(activity.dp(32), activity.dp(48), activity.dp(32), 0)
    }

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

    /** Text of the empty list before anything is loaded. */
    fun hint(text: String) {
        status.text = text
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
    private val badge = activity.label("", 11f, bold = true, lines = 1).apply {
        background = rounded(activity, 0xCC000000.toInt(), 6)
        setPadding(activity.dp(5), activity.dp(1), activity.dp(5), activity.dp(1))
    }
    private val picture = FrameLayout(activity).apply {
        addView(image, FrameLayout.LayoutParams(MATCH, MATCH))
        addView(badge, FrameLayout.LayoutParams(WRAP, WRAP, Gravity.BOTTOM or Gravity.END).apply {
            setMargins(0, 0, activity.dp(5), activity.dp(5))
        })
    }
    private val title = activity.label("", 15f, bold = true, lines = 2)
    private val author = activity.label("", 13f, MUTED, lines = 1)
    private val details = activity.label("", 12f, MUTED, lines = 2)

    init {
        orientation = HORIZONTAL
        setPadding(activity.dp(10), activity.dp(6), activity.dp(10), activity.dp(6))
        add(picture, activity.dp(142), activity.dp(80), margin = 2)
        val text = activity.column()
        listOf(title, author, details).forEach { text.add(it, margin = 0) }
        add(text, 0, WRAP, 1f, 6)
    }

    fun bind(item: JSONObject) {
        val kind = item.str("kind")
        val channel = kind == "channel"
        picture.layoutParams.width = context.dp(if (channel) 80 else 142)
        image.background = rounded(context, SURFACE, if (channel) 40 else 12)
        Images.load(image, item.str("thumbnail"), 360)
        title.text = item.str("title")
        author.text = item.str("author")
        author.visibility = if (item.str("author").isEmpty()) View.GONE else View.VISIBLE
        badge.text = when {
            item.optBoolean("is_live") -> "● LIVE"
            kind == "playlist" -> t("Плейлист", "Playlist")
            channel -> ""
            else -> item.str("duration")
        }
        badge.setTextColor(if (item.optBoolean("is_live")) DANGER else -1)
        badge.visibility = if (badge.text.isEmpty()) View.GONE else View.VISIBLE
        details.text = listOf(if (channel) t("Канал", "Channel") else "", item.str("details"))
            .filter { it.isNotEmpty() }.joinToString(" • ")
    }
}

class SearchScreen(activity: MainActivity) : Screen(activity) {
    override val view = activity.column()
    override val title = t("Поиск", "Search")
    private val results = PagedList(activity)
    private val suggestions = ListView(activity).apply {
        visibility = View.GONE
        divider = ColorDrawable(SEPARATOR)
        dividerHeight = 1
    }
    private val handler = Handler(Looper.getMainLooper())
    private var filter = Settings.searchFilter
    private var query = ""
    private var typing = true

    private val input = EditText(activity).apply {
        hint = t("Поиск видео и каналов", "Search videos and channels")
        setHintTextColor(MUTED)
        setTextColor(-1)
        textSize = 16f
        isSingleLine = true
        imeOptions = EditorInfo.IME_ACTION_SEARCH
        inputType = InputType.TYPE_CLASS_TEXT
        background = null
    }
    private val segments = Segmented(activity, listOf(
        "all" to t("Все", "All"),
        "videos" to t("Видео", "Videos"),
        "channels" to t("Каналы", "Channels"),
        "playlists" to t("Плейлисты", "Playlists"),
    ), filter) {
        filter = it
        if (query.isNotEmpty()) search(query)
    }

    init {
        val field = activity.row().apply {
            background = rounded(activity, SURFACE)
            setPadding(activity.dp(12), 0, 0, 0)
        }
        field.addView(activity.icon(R.drawable.ic_search, MUTED), LinearLayout.LayoutParams(activity.dp(20), activity.dp(20)))
        field.add(input, 0, activity.dp(46), 1f, 2)
        val clear = activity.icon(R.drawable.ic_close, MUTED).apply {
            visibility = View.INVISIBLE
            contentDescription = t("Очистить", "Clear")
            setPadding(activity.dp(12), activity.dp(12), activity.dp(12), activity.dp(12))
            setOnClickListener {
                input.setText("")
                input.requestFocus()
                activity.getSystemService(InputMethodManager::class.java).showSoftInput(input, 0)
            }
        }
        field.add(clear, activity.dp(44), activity.dp(44), margin = 0)
        view.add(field, margin = 10)
        view.add(segments.view, margin = 10)
        results.hint(t("Найдите видео, канал или плейлист", "Find a video, channel or playlist"))
        val stack = FrameLayout(activity)
        stack.addView(results.view)
        stack.addView(suggestions.apply { setBackgroundColor(BG) })
        view.add(stack, MATCH, 0, 1f, 0)

        input.setOnEditorActionListener { _, _, _ ->
            search(input.text.toString())
            true
        }
        val suggest = Runnable {
            val typed = input.text.toString().trim()
            if (typed.length < 2 || !Settings.suggestions) {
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
                clear.visibility = if (s.isNullOrEmpty()) View.INVISIBLE else View.VISIBLE
                handler.removeCallbacks(suggest)
                if (typing) handler.postDelayed(suggest, 250)
            }
            override fun beforeTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {}
            override fun onTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) { typing = true }
        })
        suggestions.setOnItemClickListener { parent, _, position, _ -> search(parent.getItemAtPosition(position) as String) }
    }

    /** A changed default filter applies until something has been searched. */
    override fun onShow() {
        if (query.isEmpty()) {
            filter = Settings.searchFilter
            segments.select(filter)
        }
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
    override val title = t("Канал", "Channel")

    init {
        val avatar = ImageView(activity).apply {
            scaleType = ImageView.ScaleType.CENTER_CROP
            background = rounded(activity, SURFACE, 32)
            clipToOutline = true
        }
        val channelName = activity.label(name, 20f, bold = true, lines = 2)
        val details = activity.label("", 13f, MUTED, lines = 2)
        val header = activity.row().apply { background = pressable(activity, 0) }
        header.add(avatar, activity.dp(64), activity.dp(64))
        val text = activity.column()
        text.add(channelName, margin = 0)
        text.add(details, margin = 0)
        header.add(text, 0, WRAP, 1f, 8)
        view.add(header, margin = 8)

        val list = PagedList(activity)
        list.onFirstPage = { page ->
            page.optJSONObject("header")?.let { h ->
                channelName.text = h.str("title")
                details.text = h.str("details")
                Images.load(avatar, h.str("avatar"), 160)
                val about = h.str("description")
                header.setOnClickListener {
                    AlertDialog.Builder(activity).setTitle(h.str("title")).setMessage(about)
                        .setPositiveButton("OK", null).show()
                }
            }
        }
        view.add(Segmented(activity, listOf(
            "videos" to t("Видео", "Videos"),
            "shorts" to "Shorts",
            "streams" to t("Трансляции", "Live"),
            "playlists" to t("Плейлисты", "Playlists"),
        ), "videos") { list.load("channel", "id" to id, "tab" to it) }.view, margin = 10)
        view.add(list.view, MATCH, 0, 1f, 0)
        list.load("channel", "id" to id, "tab" to "videos")
    }
}

class PlaylistScreen(activity: MainActivity, id: String, name: String) : Screen(activity) {
    override val view = activity.column()
    override val title = t("Плейлист", "Playlist")

    init {
        if (name.isNotEmpty()) view.add(activity.label(name, 20f, bold = true, lines = 2), margin = 12)
        val list = PagedList(activity)
        view.add(list.view, MATCH, 0, 1f, 0)
        list.load("playlist", "id" to id)
    }
}

class LinkScreen(activity: MainActivity) : Screen(activity) {
    override val view = activity.column(12)
    override val title = t("Ссылка", "Link")
    private val input = EditText(activity).apply {
        hint = "https://youtu.be/…"
        setHintTextColor(MUTED)
        setTextColor(-1)
        textSize = 16f
        inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI or InputType.TYPE_TEXT_FLAG_MULTI_LINE
        background = rounded(activity, SURFACE)
        setPadding(activity.dp(14), activity.dp(14), activity.dp(14), activity.dp(14))
    }
    private val progress = ProgressBar(activity).apply {
        visibility = View.GONE
        indeterminateTintList = tint(ACCENT)
    }

    init {
        view.add(activity.label(t(
            "Вставьте ссылку на видео, Shorts, трансляцию, канал или плейлист",
            "Paste a link to a video, Short, live stream, channel or playlist",
        ), 15f, MUTED), margin = 4)
        view.add(input, margin = 6)
        view.add(activity.button(t("Открыть", "Open"), primary = true, icon = R.drawable.ic_play) {
            submit(input.text.toString())
        }, margin = 6)
        view.add(activity.button(t("Вставить из буфера", "Paste from clipboard"), icon = R.drawable.ic_paste) {
            val clip = activity.getSystemService(ClipboardManager::class.java).primaryClip
            val text = clip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(activity)?.toString().orEmpty()
            if (text.isNotBlank()) submit(text)
        }, margin = 6)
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
