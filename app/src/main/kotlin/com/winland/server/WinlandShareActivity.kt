package com.winland.server

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.OpenableColumns
import android.widget.Toast
import com.winland.server.utils.getInstalledDistros
import com.winland.server.utils.getUnifiedRootfsDir
import java.io.File

/**
 * Android share sheet target: "Save to Winland desktop".
 *
 * Copies shared text/files into the active guest's
 * ~/Downloads/Shared so they are waiting in Dolphin. No session needs
 * to be running; the files land in the rootfs directly. Adapted from
 * Portal's share handling (GPL-3.0, Retrorerr/Portal contributors).
 */
class WinlandShareActivity : Activity() {

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val incoming = intent
        Thread {
            val saved = runCatching { copyShared(incoming) }.getOrDefault(0)
            runOnUiThread {
                Toast.makeText(
                    this,
                    if (saved > 0) "Saved to desktop Downloads/Shared" else "Nothing to save",
                    Toast.LENGTH_SHORT,
                ).show()
                finish()
            }
        }.start()
    }

    private fun copyShared(intent: Intent?): Int {
        if (intent == null) return 0
        val destDir = sharedDir()
        destDir.mkdirs()
        var count = 0
        val stamp = System.currentTimeMillis()
        when (intent.action) {
            Intent.ACTION_SEND_MULTIPLE -> {
                val uris = streamUris(intent)
                uris.forEachIndexed { index, uri ->
                    if (copyUri(uri, destDir, stamp, index)) count++
                }
            }
            else -> {
                streamUris(intent).firstOrNull()?.let { uri ->
                    if (copyUri(uri, destDir, stamp, 0)) count++
                }
            }
        }
        val text = intent.getStringExtra(Intent.EXTRA_TEXT)
        if (!text.isNullOrBlank() && intent.type?.startsWith("text/") == true) {
            File(destDir, "shared-text-$stamp.txt").writeText(text)
            count++
        }
        return count
    }

    private fun sharedDir(): File {
        val distro = this.getInstalledDistros()
            .firstOrNull { it == "ubuntu" } ?: this.getInstalledDistros().firstOrNull()
            ?: "ubuntu"
        return File(this.getUnifiedRootfsDir(distro), "home/desktop/Downloads/Shared")
    }

    private fun streamUris(intent: Intent): List<Uri> {
        val raw: Any? = if (Build.VERSION.SDK_INT >= 33) {
            intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM, Uri::class.java)
                ?: intent.getParcelableExtra(Intent.EXTRA_STREAM, Uri::class.java)
        } else {
            @Suppress("DEPRECATION")
            intent.getParcelableArrayListExtra<Uri>(Intent.EXTRA_STREAM)
                ?: intent.getParcelableExtra(Intent.EXTRA_STREAM)
        }
        return when (raw) {
            is Uri -> listOf(raw)
            is ArrayList<*> -> raw.filterIsInstance<Uri>()
            else -> emptyList()
        }
    }

    private fun copyUri(uri: Uri, destDir: File, stamp: Long, index: Int): Boolean {
        val name = displayName(uri) ?: "shared-$stamp-$index.bin"
        val safe = name.replace(Regex("[^A-Za-z0-9._-]"), "_").ifBlank { "shared-$stamp-$index.bin" }
        val dest = File(destDir, safe)
        val input = contentResolver.openInputStream(uri) ?: return false
        input.use { ins -> dest.outputStream().use { out -> ins.copyTo(out) } }
        return true
    }

    private fun displayName(uri: Uri): String? {
        if (uri.scheme != "content") return uri.lastPathSegment
        return runCatching {
            contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
                ?.use { cursor ->
                    if (cursor.moveToFirst()) {
                        cursor.getString(0)
                    } else {
                        null
                    }
                }
        }.getOrNull()
    }
}
