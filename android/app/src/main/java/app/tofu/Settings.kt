package app.tofu

import android.content.Context
import android.content.SharedPreferences
import org.json.JSONObject
import java.util.Locale

/** User preferences. Qualities are the short side in pixels, [AUTO] or [AUDIO]. */
object Settings {
    const val AUTO = 0
    const val AUDIO = -1
    private val heights = listOf(2160, 1440, 1080, 720, 480, 360)
    val watchQualities = listOf(AUTO) + heights + AUDIO
    val downloadQualities = heights + AUDIO

    private lateinit var prefs: SharedPreferences

    fun init(context: Context) {
        prefs = context.getSharedPreferences("settings", Context.MODE_PRIVATE)
    }

    private fun bool(key: String, fallback: Boolean) = prefs.getBoolean(key, fallback)
    private fun put(key: String, value: Any) = prefs.edit().apply {
        when (value) {
            is Boolean -> putBoolean(key, value)
            is Int -> putInt(key, value)
            else -> putString(key, value.toString())
        }
    }.apply()

    /** Package name of the default player; empty asks every time. */
    var player: String
        get() = prefs.getString("player", "").orEmpty()
        set(value) = put("player", value)
    var watchQuality: Int
        get() = prefs.getInt("watch_quality", AUTO)
        set(value) = put("watch_quality", value)
    var deviceAudio: Boolean
        get() = bool("device_audio", false)
        set(value) = put("device_audio", value)
    var downloadQuality: Int
        get() = prefs.getInt("download_quality", 1080)
        set(value) = put("download_quality", value)
    var oneTap: Boolean
        get() = bool("one_tap", false)
        set(value) = put("one_tap", value)
    var merge: Boolean
        get() = bool("merge", true)
        set(value) = put("merge", value)
    var subtitles: Boolean
        get() = bool("subtitles", false)
        set(value) = put("subtitles", value)
    var vtt: Boolean
        get() = bool("vtt", false)
        set(value) = put("vtt", value)
    var cover: Boolean
        get() = bool("cover", false)
        set(value) = put("cover", value)
    var description: Boolean
        get() = bool("description", false)
        set(value) = put("description", value)
    var warnMetered: Boolean
        get() = bool("warn_metered", true)
        set(value) = put("warn_metered", value)
    /** Media goes through the app: players need no special headers and URLs are renewed. */
    var relay: Boolean
        get() = bool("relay", true)
        set(value) = put("relay", value)
    /** Off by default; turned on only after the user confirms being an adult. */
    var ageBypass: Boolean
        get() = bool("age_bypass", false)
        set(value) = put("age_bypass", value)
    var searchFilter: String
        get() = prefs.getString("search_filter", "all").orEmpty()
        set(value) = put("search_filter", value)
    var suggestions: Boolean
        get() = bool("suggestions", true)
        set(value) = put("suggestions", value)

    /** Empty follows the system. */
    var language: String
        get() = prefs.getString("language", "").orEmpty()
        set(value) = put("language", value)
    var country: String
        get() = prefs.getString("country", "").orEmpty()
        set(value) = put("country", value)

    fun reset() = prefs.edit().clear().apply()

    fun applyLocale() {
        val locale = Locale.getDefault()
        Core.request(
            "configure",
            "language" to language.ifEmpty { locale.language },
            "country" to country.ifEmpty { locale.country.ifEmpty { "US" } },
            "age_bypass" to ageBypass,
        ) {}
    }

    fun qualityName(quality: Int): String = when (quality) {
        AUTO -> t("Авто", "Auto")
        AUDIO -> t("Только звук", "Audio only")
        2160 -> "4K (2160p)"
        else -> "${quality}p"
    }

    /** "1080p60" is 1080 whatever the aspect ratio. */
    private fun quality(stream: JSONObject): Int =
        stream.str("label").takeWhile { it.isDigit() }.toIntOrNull() ?: stream.optInt("height")

    /** The best MP4 video not above [limit], or the smallest one there is. */
    fun pickVideo(streams: List<JSONObject>, limit: Int): JSONObject? {
        if (limit == AUDIO) return null
        val mp4 = streams.filter { it.optBoolean("has_video") && it.str("container") == "mp4" }
        val videos = mp4.filter { !it.optBoolean("has_audio") }.ifEmpty { mp4 }
        val fitting = videos.filter { limit == AUTO || quality(it) <= limit }
        val best = compareBy<JSONObject> { quality(it) }
            .thenBy { !it.str("label").contains("HDR") }
            .thenBy { it.optInt("fps") }
            .thenBy { it.str("codecs").startsWith("avc1") }
        return fitting.maxWithOrNull(best) ?: videos.minByOrNull { quality(it) }
    }

    /** The device language if wanted and present, otherwise the original track. */
    fun pickAudio(streams: List<JSONObject>): JSONObject? {
        val tracks = streams.filter {
            !it.optBoolean("has_video") && it.str("container") == "mp4" && !it.optBoolean("drc")
        }
        val device = Locale.getDefault().language
        return (if (deviceAudio) tracks.firstOrNull { it.str("audio_id").startsWith(device) } else null)
            ?: tracks.firstOrNull { it.optBoolean("audio_default") }
            ?: tracks.firstOrNull()
    }

    /** Subtitles in the device language, hand written ones first. */
    fun pickSubtitle(subtitles: List<JSONObject>): JSONObject? = subtitles
        .filter { it.str("lang").startsWith(Locale.getDefault().language) }
        .minByOrNull { it.optBoolean("auto") }
}
