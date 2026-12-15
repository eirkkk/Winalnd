package com.winland.server

import android.Manifest
import android.app.Activity
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.Settings
import android.util.Log
import androidx.activity.result.ActivityResultLauncher
import androidx.core.content.ContextCompat

/**
 * How much of the phone's shared storage the Linux guest will actually see.
 *
 * The guest reads a raw path (bind source `/storage/emulated/0`), so a
 * content:// grant from the Storage Access Framework cannot feed it: the
 * level below is decided by runtime permissions only.
 */
enum class StorageAccess {
    /** Everything readable, including Download/Documents. */
    FULL,

    /** Media collections only (the API 33+ fallback, or API 29 best effort). */
    MEDIA_ONLY,

    /** Nothing: shared storage is redacted to empty folders. */
    NONE;

    val canStartSession: Boolean get() = this != NONE
}

object StorageAccessPolicy {
    private const val TAG = "StorageAccess"

    fun current(context: Context): StorageAccess {
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            if (Environment.isExternalStorageManager()) StorageAccess.FULL else mediaOnly(context)
        } else {
            val read = granted(context, Manifest.permission.READ_EXTERNAL_STORAGE)
            when {
                !read -> StorageAccess.NONE
                // API 29 enforces scoped storage for targetSdk 30+, so even a
                // granted READ cannot expose Download/Documents: best effort.
                Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q -> StorageAccess.MEDIA_ONLY
                // API 26-28: no scoped storage, READ (+WRITE) is full access.
                granted(context, Manifest.permission.WRITE_EXTERNAL_STORAGE) -> StorageAccess.FULL
                else -> StorageAccess.MEDIA_ONLY
            }
        }
    }

    private fun mediaOnly(context: Context): StorageAccess {
        val ok = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            granted(context, Manifest.permission.READ_MEDIA_IMAGES) &&
                granted(context, Manifest.permission.READ_MEDIA_VIDEO) &&
                granted(context, Manifest.permission.READ_MEDIA_AUDIO)
        } else {
            granted(context, Manifest.permission.READ_EXTERNAL_STORAGE)
        }
        return if (ok) StorageAccess.MEDIA_ONLY else StorageAccess.NONE
    }

    fun runtimePermissions(): Array<String> = when {
        Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU -> arrayOf(
            Manifest.permission.READ_MEDIA_IMAGES,
            Manifest.permission.READ_MEDIA_VIDEO,
            Manifest.permission.READ_MEDIA_AUDIO
        )

        Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q -> arrayOf(
            Manifest.permission.READ_EXTERNAL_STORAGE
        )

        else -> arrayOf(
            Manifest.permission.READ_EXTERNAL_STORAGE,
            Manifest.permission.WRITE_EXTERNAL_STORAGE
        )
    }

    /**
     * Sends the user to the right grant surface. Returns true when the
     * permission dialog was launched (API <= 29); false when the settings
     * screen was opened instead, since its result only comes back via
     * [Activity.onResume] and must be re-checked there.
     */
    fun request(activity: Activity, launcher: ActivityResultLauncher<Array<String>>): Boolean {
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            val intent = allFilesAccessIntent(activity)
            try {
                activity.startActivity(intent)
            } catch (e: Exception) {
                Log.w(TAG, "All-files access screen unavailable, falling back", e)
                activity.startActivity(Intent(Settings.ACTION_SETTINGS))
            }
            false
        } else {
            launcher.launch(runtimePermissions())
            true
        }
    }

    private fun allFilesAccessIntent(activity: Activity): Intent {
        val specific = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            Intent(
                Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION,
                Uri.parse("package:${activity.packageName}")
            )
        } else {
            null
        }
        val resolvable = specific?.resolveActivity(activity.packageManager) != null
        return if (resolvable && specific != null) {
            specific
        } else {
            Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION)
        }
    }

    private fun granted(context: Context, permission: String): Boolean =
        ContextCompat.checkSelfPermission(context, permission) == PackageManager.PERMISSION_GRANTED
}
