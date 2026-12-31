package app.tofu

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.os.Handler
import android.os.Looper
import android.text.TextUtils
import android.util.LruCache
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.Button
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import android.widget.Toast
import java.net.URL
import java.util.Locale
import java.util.concurrent.Executors

private val russian = Locale.getDefault().language in setOf("ru", "uk", "be", "kk")

/** Two languages do not justify resource plumbing. */
fun t(ru: String, en: String): String = if (russian) ru else en

const val ACCENT = 0xFFF2C94C.toInt()
const val SURFACE = 0xFF1D1F23.toInt()
const val MUTED = 0xFF9AA0A6.toInt()
const val MATCH = ViewGroup.LayoutParams.MATCH_PARENT
const val WRAP = ViewGroup.LayoutParams.WRAP_CONTENT

fun Context.dp(value: Int): Int = (value * resources.displayMetrics.density).toInt()

fun Context.toast(message: String?) = Toast.makeText(this, message ?: "", Toast.LENGTH_LONG).show()

fun Context.column(padding: Int = 0) = LinearLayout(this).apply {
    orientation = LinearLayout.VERTICAL
    setPadding(dp(padding), dp(padding), dp(padding), dp(padding))
}

fun Context.row() = LinearLayout(this).apply {
    orientation = LinearLayout.HORIZONTAL
    gravity = Gravity.CENTER_VERTICAL
}

fun Context.label(text: CharSequence, size: Float = 14f, color: Int = -1, bold: Boolean = false, lines: Int = 0) =
    TextView(this).apply {
        this.text = text
        textSize = size
        setTextColor(color)
        if (bold) typeface = Typeface.DEFAULT_BOLD
        if (lines > 0) {
            maxLines = lines
            ellipsize = TextUtils.TruncateAt.END
        }
    }

fun rounded(context: Context, color: Int) = GradientDrawable().apply {
    setColor(color)
    cornerRadius = context.dp(10).toFloat()
}

fun Context.button(text: String, primary: Boolean = false, action: (View) -> Unit) = Button(this).apply {
    this.text = text
    isAllCaps = false
    background = rounded(context, if (primary) ACCENT else SURFACE)
    setTextColor(if (primary) 0xFF111214.toInt() else -1)
    setOnClickListener(action)
}

fun LinearLayout.add(view: View, width: Int = MATCH, height: Int = WRAP, weight: Float = 0f, margin: Int = 4): View {
    val params = LinearLayout.LayoutParams(width, height, weight)
    val m = context.dp(margin)
    params.setMargins(m, m, m, m)
    addView(view, params)
    return view
}

fun formatSize(bytes: Long): String = when {
    bytes <= 0 -> ""
    bytes < 1 shl 20 -> "${bytes / 1024} KB"
    bytes < 1 shl 30 -> String.format(Locale.US, "%.1f MB", bytes / 1048576.0)
    else -> String.format(Locale.US, "%.2f GB", bytes / 1073741824.0)
}

fun formatDuration(seconds: Long): String {
    if (seconds <= 0) return ""
    val h = seconds / 3600
    val m = seconds / 60 % 60
    val s = seconds % 60
    return if (h > 0) String.format(Locale.US, "%d:%02d:%02d", h, m, s) else String.format(Locale.US, "%d:%02d", m, s)
}

/** Tiny thumbnail loader: memory cache bounded to 1/16 of the heap, downsampled decoding. */
object Images {
    private val cache = object : LruCache<String, Bitmap>((Runtime.getRuntime().maxMemory() / 16).toInt()) {
        override fun sizeOf(key: String, value: Bitmap) = value.byteCount
    }
    private val pool = Executors.newFixedThreadPool(3)
    private val main = Handler(Looper.getMainLooper())

    fun load(view: ImageView, url: String, width: Int = 480) {
        view.tag = url
        val hit = cache.get(url)
        view.setImageBitmap(hit)
        if (hit != null || url.isEmpty()) return
        pool.execute {
            // Skip requests for rows that have been recycled meanwhile.
            if (view.tag != url) return@execute
            val bitmap = runCatching { fetch(url, width) }.getOrNull() ?: return@execute
            cache.put(url, bitmap)
            main.post { if (view.tag == url) view.setImageBitmap(bitmap) }
        }
    }

    private fun fetch(url: String, width: Int): Bitmap? {
        val connection = URL(url).openConnection().apply {
            connectTimeout = 10000
            readTimeout = 15000
        }
        val data = connection.getInputStream().use { it.readBytes() }
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(data, 0, data.size, bounds)
        val options = BitmapFactory.Options().apply {
            inSampleSize = 1
            while (bounds.outWidth / (inSampleSize * 2) >= width) inSampleSize *= 2
            inPreferredConfig = Bitmap.Config.RGB_565
        }
        return BitmapFactory.decodeByteArray(data, 0, data.size, options)
    }
}
