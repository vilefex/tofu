package app.tofu

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.SystemClock
import org.json.JSONArray

/**
 * Keeps the process alive while downloads run, or while an external player
 * may still ask the local playlist server for another quality.
 */
class KeepAliveService : Service() {
    companion object {
        private const val CHANNEL = "tasks"
        private const val ID = 1
        private const val STOP = "app.tofu.STOP"
        private var streamUntil = 0L

        fun start(context: Context, streamSeconds: Long = 0) {
            if (streamSeconds > 0) streamUntil = SystemClock.elapsedRealtime() + streamSeconds * 1000
            // Android may refuse when called from the background; playback still starts then.
            runCatching { context.startForegroundService(Intent(context, KeepAliveService::class.java)) }
        }
    }

    private val handler = Handler(Looper.getMainLooper())
    private val tick = object : Runnable {
        override fun run() {
            Core.request("downloads") { result ->
                val active = (result.getOrNull() as? JSONArray)?.objects().orEmpty()
                    .filter { it.str("state") == "running" || it.str("state") == "queued" }
                if (active.isEmpty() && SystemClock.elapsedRealtime() > streamUntil) {
                    stopForeground(STOP_FOREGROUND_REMOVE)
                    stopSelf()
                    return@request
                }
                val total = active.sumOf { it.optLong("total") }
                val done = active.sumOf { it.optLong("downloaded") }
                getSystemService(NotificationManager::class.java).notify(ID, notification(active.size, done, total))
                handler.removeCallbacks(this)
                handler.postDelayed(this, 1000)
            }
        }
    }

    private fun notification(count: Int, done: Long, total: Long): Notification {
        val open = PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        val stop = PendingIntent.getService(
            this, 1, Intent(this, KeepAliveService::class.java).setAction(STOP), PendingIntent.FLAG_IMMUTABLE,
        )
        val builder = Notification.Builder(this, CHANNEL)
            .setSmallIcon(R.drawable.ic_stat)
            .setContentIntent(open)
            .setOnlyAlertOnce(true)
            .setOngoing(true)
        if (count > 0) {
            builder.setContentTitle(t("Загрузка: $count", "Downloading: $count"))
                .setContentText("${formatSize(done)} / ${formatSize(total)}")
                .setProgress(1000, if (total > 0) (done * 1000 / total).toInt() else 0, total <= 0)
        } else {
            builder.setContentTitle(t("Поток открыт во внешнем плеере", "Streaming to an external player"))
                .addAction(Notification.Action.Builder(null, t("Остановить", "Stop"), stop).build())
        }
        return builder.build()
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        getSystemService(NotificationManager::class.java).createNotificationChannel(
            NotificationChannel(CHANNEL, t("Задачи", "Tasks"), NotificationManager.IMPORTANCE_LOW),
        )
        val first = notification(0, 0, 0)
        if (Build.VERSION.SDK_INT >= 29) {
            startForeground(ID, first, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
        } else {
            startForeground(ID, first)
        }
        if (intent?.action == STOP) streamUntil = 0
        handler.removeCallbacks(tick)
        handler.post(tick)
        return START_NOT_STICKY
    }

    /** Android 15 limits the daily run time of data sync services. */
    override fun onTimeout(startId: Int, fgsType: Int) = stopSelf()

    override fun onDestroy() = handler.removeCallbacks(tick)

    override fun onBind(intent: Intent?): IBinder? = null
}
