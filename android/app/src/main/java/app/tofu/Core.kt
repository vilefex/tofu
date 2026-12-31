package app.tofu

import android.content.Context
import android.os.Handler
import android.os.Looper
import org.json.JSONArray
import org.json.JSONObject
import java.util.Locale
import java.util.concurrent.Executors

/** Bridge to the Rust core: JSON in, JSON out. */
object Core {
    private external fun init(dataDir: String): Boolean
    private external fun call(request: String): String

    private val pool = Executors.newFixedThreadPool(4)
    private val main = Handler(Looper.getMainLooper())

    fun start(context: Context) {
        System.loadLibrary("tofu")
        init(context.filesDir.absolutePath)
        val locale = Locale.getDefault()
        run("configure", "language" to locale.language, "country" to locale.country.ifEmpty { "US" })
    }

    /** Blocking call; returns the `ok` value or throws with the core's message. */
    fun run(method: String, vararg args: Pair<String, Any?>): Any {
        val request = JSONObject().put("method", method)
        for ((key, value) in args) request.put(key, value ?: JSONObject.NULL)
        val response = JSONObject(call(request.toString()))
        if (response.has("error")) throw RuntimeException(response.getString("error"))
        return response.get("ok")
    }

    /** Runs off the UI thread and delivers the result on it. */
    fun request(method: String, vararg args: Pair<String, Any?>, done: (Result<Any>) -> Unit) {
        pool.execute {
            val result = runCatching { run(method, *args) }
            main.post { done(result) }
        }
    }
}

fun JSONArray.objects(): List<JSONObject> = List(length()) { getJSONObject(it) }

/** `optString` that does not turn JSON null into "null". */
fun JSONObject.str(name: String): String = if (isNull(name)) "" else optString(name)
