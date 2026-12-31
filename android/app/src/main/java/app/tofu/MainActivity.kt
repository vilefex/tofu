package app.tofu

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.view.Gravity
import android.view.View
import android.view.WindowInsets
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView

/** Four tabs, each with its own back stack of screens. */
class MainActivity : Activity() {
    private lateinit var content: FrameLayout
    private lateinit var navigation: LinearLayout
    private lateinit var tabs: List<LinearLayout>
    private lateinit var link: LinkScreen
    private lateinit var stacks: List<ArrayDeque<Screen>>
    private var tab = 0

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        Core.start(applicationContext)

        val root = column().apply { setBackgroundColor(BG) }
        navigation = row()
        root.add(navigation, margin = 0)
        content = FrameLayout(this)
        root.add(content, MATCH, 0, 1f, 0)

        val bar = column()
        bar.add(View(this).apply { setBackgroundColor(SEPARATOR) }, MATCH, 1, 0f, 0)
        val items = row()
        tabs = listOf(
            t("Поиск", "Search") to R.drawable.ic_search,
            t("Ссылка", "Link") to R.drawable.ic_link,
            t("Загрузки", "Downloads") to R.drawable.ic_download,
            t("Настройки", "Settings") to R.drawable.ic_settings,
        ).mapIndexed { i, (title, image) -> tabItem(title, image) { select(i) }.also { items.add(it, 0, dp(58), 1f, 0) } }
        bar.add(items, margin = 0)
        root.add(bar, margin = 0)

        // Android 15 draws edge to edge: keep clear of system bars and the keyboard.
        if (Build.VERSION.SDK_INT >= 30) {
            root.setOnApplyWindowInsetsListener { view, insets ->
                val area = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.ime())
                view.setPadding(area.left, area.top, area.right, area.bottom)
                bar.visibility = if (insets.isVisible(WindowInsets.Type.ime())) View.GONE else View.VISIBLE
                WindowInsets.CONSUMED
            }
        }
        setContentView(root)

        link = LinkScreen(this)
        stacks = listOf(SearchScreen(this), link, DownloadsScreen(this), SettingsScreen(this))
            .map { ArrayDeque(listOf(it)) }
        select(0)
        handle(intent)
        if (Build.VERSION.SDK_INT >= 33) requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 1)
    }

    private fun tabItem(title: String, image: Int, action: () -> Unit) = column().apply {
        gravity = Gravity.CENTER
        addView(icon(image), LinearLayout.LayoutParams(dp(26), dp(26)))
        addView(label(title, 11f, lines = 1).apply { gravity = Gravity.CENTER })
        background = pressable(context, 0)
        contentDescription = title
        isClickable = true
        isFocusable = true
        setOnClickListener { action() }
    }

    /** Large title on root screens, back button and small title on pushed ones. */
    private fun header(screen: Screen) {
        navigation.removeAllViews()
        navigation.setPadding(dp(8), dp(4), dp(8), dp(4))
        if (stacks[tab].size > 1) {
            val back = row().apply {
                background = pressable(context, 0)
                minimumHeight = dp(44)
                addView(icon(R.drawable.ic_back, ACCENT), LinearLayout.LayoutParams(dp(28), dp(28)))
                addView(label(t("Назад", "Back"), 16f, ACCENT).apply { setPadding(0, 0, dp(8), 0) })
                contentDescription = t("Назад", "Back")
                isClickable = true
                isFocusable = true
                setOnClickListener { pop() }
            }
            navigation.addView(back)
            navigation.add(label(screen.title, 17f, bold = true, lines = 1).apply {
                gravity = Gravity.CENTER
                setPadding(0, 0, dp(64), 0)
            }, 0, WRAP, 1f)
        } else {
            navigation.add(label(screen.title, 32f, bold = true, lines = 1), 0, WRAP, 1f, 6)
        }
    }

    private fun pop() {
        stacks[tab].removeLast()
        show()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handle(intent)
    }

    /** Links opened or shared from other apps go straight to the link tab. */
    private fun handle(intent: Intent?) {
        val text = when (intent?.action) {
            Intent.ACTION_SEND -> intent.getStringExtra(Intent.EXTRA_TEXT)
            Intent.ACTION_VIEW -> intent.dataString
            else -> null
        } ?: return
        select(1)
        while (stacks[1].size > 1) stacks[1].removeLast()
        show()
        link.submit(text)
    }

    private fun select(index: Int) {
        // Tapping the active tab returns to its root.
        if (index == tab && content.childCount > 0) while (stacks[index].size > 1) stacks[index].removeLast()
        tab = index
        tabs.forEachIndexed { i, item ->
            val color = if (i == index) ACCENT else MUTED
            item.isSelected = i == index
            (item.getChildAt(0) as ImageView).imageTintList = tint(color)
            (item.getChildAt(1) as TextView).setTextColor(color)
        }
        show()
    }

    private var visible: Screen? = null

    private fun show() {
        val screen = stacks[tab].last()
        header(screen)
        if (visible === screen) return
        visible?.onHide()
        content.removeAllViews()
        (screen.view.parent as? FrameLayout)?.removeView(screen.view)
        content.addView(screen.view, FrameLayout.LayoutParams(MATCH, MATCH))
        visible = screen
        screen.onShow()
    }

    fun push(screen: Screen) {
        stacks[tab].addLast(screen)
        currentFocus?.let(View::clearFocus)
        show()
    }

    fun open(kind: String, id: String, title: String) = push(
        when (kind) {
            "channel" -> ChannelScreen(this, id, title)
            "playlist" -> PlaylistScreen(this, id, title)
            else -> VideoScreen(this, id)
        },
    )

    override fun onResume() {
        super.onResume()
        visible?.onShow()
    }

    override fun onPause() {
        super.onPause()
        visible?.onHide()
    }

    @Deprecated("Deprecated in Java")
    override fun onBackPressed() {
        if (stacks[tab].size > 1) {
            pop()
        } else if (tab != 0) {
            select(0)
        } else {
            @Suppress("DEPRECATION")
            super.onBackPressed()
        }
    }
}
