package com.winland.server.engine.usecase

import android.content.Context
import com.winland.server.LinuxDistro
import com.winland.server.engine.DownloadManager
import com.winland.server.utils.getUnifiedFilesDir
import java.io.File

class DownloadAndExtractRootfsUseCase(
    private val extractRootfsUseCase: ExtractRootfsUseCase = ExtractRootfsUseCase()
) {

    enum class FailurePhase {
        DOWNLOAD,
        EXTRACT
    }

    data class Result(
        val success: Boolean,
        val failurePhase: FailurePhase? = null
    )

    suspend operator fun invoke(
        context: Context,
        distro: LinuxDistro,
        onProgress: (DownloadManager.DownloadProgress) -> Unit
    ): Result {
        val extension = when {
            distro.url.endsWith(".tar.gz") -> ".tar.gz"
            distro.url.endsWith(".tar.zst") -> ".tar.zst"
            else -> ".tar.xz"
        }
        val targetFile = File(context.getUnifiedFilesDir(), "downloads/rootfs-${distro.id}$extension")

        // A completed archive is kept in downloads/. Reuse it instead of
        // fetching almost a gigabyte again when only extraction/setup needs a
        // retry. A stale .part is never reused (DownloadManager deletes it).
        val reusable = targetFile.isFile &&
            targetFile.length() > 100L * 1024 * 1024 &&
            hasArchiveMagic(targetFile)

        val downloaded = if (reusable) {
            android.util.Log.i("WinlandDownloader", "Reusing downloaded archive: ${targetFile.absolutePath}")
            true
        } else {
            DownloadManager.downloadRootfs(distro.url, targetFile, onProgress)
        }
        if (!downloaded) {
            return Result(success = false, failurePhase = FailurePhase.DOWNLOAD)
        }

        val extracted = extractRootfsUseCase(context, targetFile.name, distro.id)
        if (extracted.isFailure) {
            return Result(success = false, failurePhase = FailurePhase.EXTRACT)
        }

        return Result(success = true)
    }

    private fun hasArchiveMagic(file: File): Boolean {
        return try {
            val head = ByteArray(4)
            file.inputStream().use { input ->
                if (input.read(head) < 4) return false
            }
            val gzip = head[0] == 0x1f.toByte() && head[1] == 0x8b.toByte()
            val xz = head[0] == 0xFD.toByte() && head[1] == 0x37.toByte() &&
                head[2] == 0x7A.toByte()
            val zstd = head[0] == 0x28.toByte() && head[1] == 0xB5.toByte() &&
                head[2] == 0x2F.toByte() && head[3] == 0xFD.toByte()
            gzip || xz || zstd
        } catch (_: Exception) {
            false
        }
    }
}