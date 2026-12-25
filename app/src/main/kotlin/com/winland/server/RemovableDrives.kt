package com.winland.server

import android.annotation.SuppressLint
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.os.Build
import android.os.Environment
import android.os.Handler
import android.os.storage.StorageManager
import android.os.storage.StorageVolume
import android.util.Log
import com.winland.server.utils.getInstalledDistros
import com.winland.server.utils.getUnifiedRootfsDir
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

/**
 * USB drives and SD cards Android has mounted, written to each guest's
 * run/portal/drives.json where portal-udisks.py publishes them to the
 * file managers. Adapted from Portal's RemovableDrives (GPL-3.0,
 * Retrorerr/Portal contributors); Winland writes the file directly
 * instead of going through a native call.
 */
internal object RemovableDrives {
    private const val TAG = "WinlandDrives"

    private var started = false

    /** Follow the drives for the life of the app process. */
    fun start(context: Context, handler: Handler) {
        if (started) return
        val app = context.applicationContext
        val manager = app.getSystemService(StorageManager::class.java) ?: return
        val publish = Runnable { publish(app, manager) }
        runCatching {
            // The broadcasts leave out USB drives, which Android hides from
            // most apps; the callback has them.
            if (Build.VERSION.SDK_INT >= 30) {
                manager.registerStorageVolumeCallback(
                    { handler.post(it) },
                    object : StorageManager.StorageVolumeCallback() {
                        override fun onStateChanged(volume: StorageVolume) = publish.run()
                    },
                )
            } else {
                val filter = IntentFilter().apply {
                    addAction(Intent.ACTION_MEDIA_MOUNTED)
                    addAction(Intent.ACTION_MEDIA_EJECT)
                    addAction(Intent.ACTION_MEDIA_UNMOUNTED)
                    addAction(Intent.ACTION_MEDIA_REMOVED)
                    addAction(Intent.ACTION_MEDIA_BAD_REMOVAL)
                    addDataScheme("file")
                }
                app.registerReceiver(
                    object : BroadcastReceiver() {
                        override fun onReceive(context: Context, intent: Intent) = publish.run()
                    },
                    filter,
                    null,
                    handler,
                )
            }
            started = true
        }.onFailure { Log.w(TAG, "Android does not report drives", it) }
        handler.post(publish)
    }

    private fun publish(context: Context, manager: StorageManager) {
        val json = runCatching { describe(context, manager) }.getOrDefault("[]")
        val distros = context.getInstalledDistros().ifEmpty { listOf("ubuntu") }
        for (distro in distros) {
            val dest = File(context.getUnifiedRootfsDir(distro), "run/portal/drives.json")
            runCatching {
                dest.parentFile?.mkdirs()
                dest.writeText(json)
            }.onFailure { Log.w(TAG, "drives.json write failed: $it") }
        }
    }

    private fun describe(context: Context, manager: StorageManager): String {
        val drives = JSONArray()
        // A drive nobody can open is better left out.
        if (Build.VERSION.SDK_INT >= 30 && !Environment.isExternalStorageManager()) return drives.toString()
        for (volume in manager.storageVolumes) {
            val id = volume.uuid
            val readOnly = volume.state == Environment.MEDIA_MOUNTED_READ_ONLY
            if (!volume.isRemovable || id == null || !(readOnly || volume.state == Environment.MEDIA_MOUNTED)) continue
            val path = directory(volume) ?: continue
            drives.put(
                JSONObject()
                    .put("id", id)
                    .put("path", path.path)
                    .put("label", volume.getDescription(context))
                    .put("read_only", readOnly),
            )
        }
        return drives.toString()
    }

    @SuppressLint("DiscouragedPrivateApi")
    private fun directory(volume: StorageVolume): File? =
        if (Build.VERSION.SDK_INT >= 30) {
            volume.directory
        } else {
            runCatching { StorageVolume::class.java.getDeclaredMethod("getPathFile").invoke(volume) as? File }.getOrNull()
        }
}
