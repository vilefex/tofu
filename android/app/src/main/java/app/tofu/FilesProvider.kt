package app.tofu

import android.content.ContentProvider
import android.content.ContentValues
import android.content.Context
import android.database.Cursor
import android.database.MatrixCursor
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.OpenableColumns
import java.io.File
import java.io.FileNotFoundException

/** Read-only access to downloaded files for the players the user picks. */
class FilesProvider : ContentProvider() {
    companion object {
        fun uri(context: Context, file: File): Uri {
            val relative = file.relativeTo(File(context.filesDir, "downloads")).path
            return Uri.Builder().scheme("content").authority("app.tofu.files").path(relative).build()
        }

        fun mime(name: String) = when (name.substringAfterLast('.').lowercase()) {
            "mp4" -> "video/mp4"
            "webm" -> "video/webm"
            "m4a" -> "audio/mp4"
            "opus" -> "audio/webm"
            "jpg" -> "image/jpeg"
            "srt" -> "application/x-subrip"
            "vtt" -> "text/vtt"
            "txt" -> "text/plain"
            else -> "application/octet-stream"
        }
    }

    private fun file(uri: Uri): File {
        val root = File(context!!.filesDir, "downloads").canonicalFile
        val file = File(root, uri.path.orEmpty().trimStart('/')).canonicalFile
        if (!file.path.startsWith(root.path + File.separator) || !file.isFile) throw FileNotFoundException()
        return file
    }

    override fun onCreate() = true

    override fun openFile(uri: Uri, mode: String): ParcelFileDescriptor =
        ParcelFileDescriptor.open(file(uri), ParcelFileDescriptor.MODE_READ_ONLY)

    override fun query(uri: Uri, projection: Array<out String>?, s: String?, a: Array<out String>?, o: String?): Cursor {
        val file = file(uri)
        val columns = projection ?: arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE)
        val cursor = MatrixCursor(columns)
        cursor.addRow(columns.map {
            when (it) {
                OpenableColumns.DISPLAY_NAME -> file.name
                OpenableColumns.SIZE -> file.length()
                else -> null
            }
        })
        return cursor
    }

    override fun getType(uri: Uri) = mime(uri.lastPathSegment.orEmpty())
    override fun insert(uri: Uri, values: ContentValues?): Uri? = null
    override fun delete(uri: Uri, selection: String?, args: Array<out String>?) = 0
    override fun update(uri: Uri, values: ContentValues?, selection: String?, args: Array<out String>?) = 0
}
