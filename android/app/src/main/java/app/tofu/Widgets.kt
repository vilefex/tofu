package app.tofu

import android.app.Activity
import android.app.Dialog
import android.content.Context
import android.content.res.ColorStateList
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.InsetDrawable
import android.graphics.drawable.StateListDrawable
import android.view.Gravity
import android.view.View
import android.view.WindowManager
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.Switch
import android.widget.TextView

/** iOS style segmented control. */
class Segmented(
    context: Context,
    options: List<Pair<String, String>>,
    initial: String,
    private val onSelect: (String) -> Unit,
) {
    val view = context.row().apply {
        background = rounded(context, SURFACE, 10)
        setPadding(context.dp(2), context.dp(2), context.dp(2), context.dp(2))
    }
    private val keys = options.map { it.first }
    private val items: List<TextView> = options.map { (key, title) ->
        context.label(title, 13f, bold = true, lines = 1).apply {
            gravity = Gravity.CENTER
            isClickable = true
            isFocusable = true
            setOnClickListener {
                select(key)
                onSelect(key)
            }
        }.also { view.add(it, 0, context.dp(34), 1f, 0) }
    }

    init {
        select(initial)
    }

    fun select(key: String) = items.forEachIndexed { i, item ->
        item.isSelected = keys[i] == key
        item.background = if (item.isSelected) rounded(item.context, SELECTED, 8) else null
    }
}

/** A switch drawn like the iOS one. */
@Suppress("UseSwitchCompatOrMaterialCode")
fun Context.toggle(checked: Boolean, changed: (Boolean) -> Unit) = Switch(this).apply {
    fun track(color: Int) = rounded(context, color, 16).apply { setSize(dp(51), dp(31)) }
    trackDrawable = StateListDrawable().apply {
        addState(intArrayOf(android.R.attr.state_checked), track(GREEN))
        addState(intArrayOf(), track(0xFF39393D.toInt()))
    }
    val knob = GradientDrawable().apply {
        shape = GradientDrawable.OVAL
        setColor(-1)
        setSize(dp(27), dp(27))
    }
    thumbDrawable = InsetDrawable(knob, dp(2))
    trackTintList = null
    thumbTintList = null
    switchMinWidth = dp(51)
    showText = false
    isChecked = checked
    setOnCheckedChangeListener { _, value -> changed(value) }
}

/** Grouped inset list, like the iOS Settings app. */
class Group(private val context: Context, parent: LinearLayout, header: String = "") {
    private val card = context.column().apply {
        background = rounded(context, SURFACE, 14)
        clipToOutline = true
    }

    init {
        if (header.isNotEmpty()) {
            val caption = context.label(header.uppercase(), 12f, MUTED)
            caption.setPadding(context.dp(16), context.dp(14), context.dp(16), context.dp(2))
            parent.add(caption, margin = 0)
        }
        parent.add(card, margin = 6)
    }

    fun row(
        title: String,
        value: String = "",
        subtitle: String = "",
        icon: Int = 0,
        color: Int = -1,
        accessory: View? = null,
        action: ((View) -> Unit)? = null,
    ): LinearLayout {
        if (card.childCount > 0) {
            val line = View(context).apply { setBackgroundColor(SEPARATOR) }
            card.addView(line, LinearLayout.LayoutParams(MATCH, 1).apply { marginStart = context.dp(16) })
        }
        val row = context.row().apply {
            minimumHeight = context.dp(52)
            setPadding(context.dp(16), context.dp(8), context.dp(12), context.dp(8))
        }
        if (icon != 0) {
            row.addView(context.icon(icon, ACCENT), LinearLayout.LayoutParams(context.dp(22), context.dp(22)).apply {
                marginEnd = context.dp(14)
            })
        }
        val text = context.column()
        text.add(context.label(title, 16f, color), margin = 0)
        if (subtitle.isNotEmpty()) text.add(context.label(subtitle, 12f, MUTED), margin = 0)
        row.addView(text, LinearLayout.LayoutParams(0, WRAP, 1f))
        if (value.isNotEmpty()) {
            row.addView(context.label(value, 15f, MUTED, lines = 1).apply {
                gravity = Gravity.END
                maxWidth = context.dp(150)
                setPadding(context.dp(8), 0, context.dp(2), 0)
            })
        }
        accessory?.let { row.addView(it) }
        if (action != null) {
            row.background = pressable(context, 0, 0)
            row.isClickable = true
            row.isFocusable = true
            row.setOnClickListener(action)
        }
        card.addView(row)
        return row
    }

    fun switch(title: String, checked: Boolean, subtitle: String = "", changed: (Boolean) -> Unit) {
        val switch = context.toggle(checked, changed)
        row(title, subtitle = subtitle, accessory = switch) { switch.toggle() }
    }
}

/** A row with a checkmark that can be turned on and off. */
class CheckRow(context: Context, group: Group, title: String, checked: Boolean, onClick: () -> Unit) {
    private val mark = context.icon(R.drawable.ic_check, ACCENT)

    var checked = checked
        set(value) {
            field = value
            mark.visibility = if (value) View.VISIBLE else View.INVISIBLE
        }

    init {
        mark.visibility = if (checked) View.VISIBLE else View.INVISIBLE
        group.row(title, accessory = mark) { onClick() }
    }
}

private class CappedScrollView(context: Context) : ScrollView(context) {
    override fun onMeasure(width: Int, height: Int) {
        val limit = (resources.displayMetrics.heightPixels * 0.68f).toInt()
        super.onMeasure(width, MeasureSpec.makeMeasureSpec(limit, MeasureSpec.AT_MOST))
    }
}

/** A bottom sheet: title, scrollable content and a Cancel button. */
class Sheet(activity: Activity, title: String) {
    private val dialog = Dialog(activity, R.style.Sheet)
    val content = activity.column()
    private val panel = activity.column(8).apply {
        background = rounded(activity, 0xFF121214.toInt(), 22)
    }

    init {
        if (title.isNotEmpty()) {
            panel.add(activity.label(title, 14f, MUTED, bold = true, lines = 3).apply { gravity = Gravity.CENTER }, margin = 10)
        }
        panel.add(CappedScrollView(activity).apply { addView(content) }, margin = 0)
    }

    /** A pinned button under the content. */
    fun footer(view: View) {
        panel.add(view, margin = 6)
    }

    fun dismiss() = dialog.dismiss()

    fun show() {
        val cancel = dialog.context.button(t("Отмена", "Cancel")) { dismiss() }
        panel.add(cancel, margin = 6)
        dialog.setContentView(panel)
        dialog.window?.apply {
            setGravity(Gravity.BOTTOM)
            setLayout(WindowManager.LayoutParams.MATCH_PARENT, WindowManager.LayoutParams.WRAP_CONTENT)
        }
        dialog.show()
    }
}

class Choice(
    val label: String,
    val icon: Int = 0,
    val checked: Boolean = false,
    val danger: Boolean = false,
    val subtitle: String = "",
    val action: () -> Unit,
)

fun Activity.choose(title: String, choices: List<Choice>) {
    val sheet = Sheet(this, title)
    val group = Group(this, sheet.content)
    for (choice in choices) {
        val mark = if (choice.checked) {
            icon(R.drawable.ic_check, ACCENT)
        } else {
            null
        }
        group.row(
            choice.label,
            subtitle = choice.subtitle,
            icon = choice.icon,
            color = if (choice.danger) DANGER else -1,
            accessory = mark,
        ) {
            sheet.dismiss()
            choice.action()
        }
    }
    sheet.show()
}

fun tint(color: Int): ColorStateList = ColorStateList.valueOf(color)
