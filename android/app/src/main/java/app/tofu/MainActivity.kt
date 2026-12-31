package app.tofu

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.view.View
import android.view.WindowInsets
import android.widget.Button
import android.widget.FrameLayout

/** Three tabs, each with its own back stack of screens. */
class MainActivity : Activity() {
    private lateinit var content: FrameLayout
    private lateinit var tabs: List<Button>
    private lateinit var link: LinkScreen
    private lateinit var stacks: List<ArrayDeque<Screen>>
    private var tab = 0

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        Core.start(applicationContext)

        val root = column()
        content = FrameLayout(this)
        root.add(content, MATCH, 0, 1f, 0)
        val bar = row()
        tabs = listOf(t("Поиск", "Search"), t("Ссылка", "Link"), t("Загрузки", "Downloads")).mapIndexed { i, title ->
            button(title) { select(i) }.also { bar.add(it, 0, dp(48), 1f) }
        }
        root.add(bar, margin = 0)
        // Android 15 draws edge to edge: keep clear of system bars and the keyboard.
        if (Build.VERSION.SDK_INT >= 30) {
            root.setOnApplyWindowInsetsListener { view, insets ->
                val area = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.ime())
                view.setPadding(area.left, area.top, area.right, area.bottom)
                WindowInsets.CONSUMED
            }
        }
        setContentView(root)

        link = LinkScreen(this)
        stacks = listOf(SearchScreen(this), link, DownloadsScreen(this)).map { ArrayDeque(listOf(it)) }
        select(0)
        handle(intent)
        if (Build.VERSION.SDK_INT >= 33) requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 1)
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
        tabs.forEachIndexed { i, b -> b.setTextColor(if (i == index) ACCENT else MUTED) }
        show()
    }

    private var visible: Screen? = null

    private fun show() {
        val screen = stacks[tab].last()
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
            stacks[tab].removeLast()
            show()
        } else if (tab != 0) {
            select(0)
        } else {
            @Suppress("DEPRECATION")
            super.onBackPressed()
        }
    }
}
