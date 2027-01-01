package com.winland.server.engine

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import okhttp3.Call
import okhttp3.OkHttpClient
import okhttp3.Request
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.security.MessageDigest
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicReference

/**
 * Rootfs archive downloader with HTTP Range resume.
 *
 * A download interrupted at e.g. 85% (network drop, CDN reset, process
 * death) used to be discarded: the next attempt deleted the `.part`
 * file and restarted the ~1.2 GB transfer from zero. Now an existing
 * partial is resumed with `Range: bytes=<size>-` (206 = append, 200 =
 * server ignored the range, restart from scratch), retried a few times
 * with backoff inside the same call, guarded by a `.part.meta` sidecar
 * (url + expected size + SHA-256) so bytes from a different asset are
 * never spliced together. The caller still verifies the pinned
 * SHA-256 after download as the final integrity gate.
 */
object DownloadManager {

    private const val TAG = "WinlandDownloader"
    private const val MAX_ATTEMPTS = 5
    private val isDownloading = AtomicBoolean(false)
    private val client = OkHttpClient.Builder()
        .connectTimeout(30, TimeUnit.SECONDS)
        .readTimeout(60, TimeUnit.SECONDS)
        .build()

    fun isDownloadInProgress(): Boolean = isDownloading.get()

    // The in-flight OkHttp call and the user-cancel flag. Cancelling the
    // call interrupts the blocking body read immediately (the coroutine
    // job check in the read loop is only noticed between reads), so the
    // download-service Stop action takes effect within a read, not after
    // the 60s read timeout.
    private val activeCall = AtomicReference<Call?>(null)

    @Volatile
    private var cancellationRequested = false

    fun isCancellationRequested(): Boolean = cancellationRequested

    fun cancelDownload() {
        cancellationRequested = true
        val call = activeCall.get()
        android.util.Log.i(TAG, "cancelDownload requested (call=${call != null})")
        runCatching { call?.cancel() }
    }

    private fun looksLikeSupportedArchive(file: File): Boolean {
        if (!file.exists() || file.length() < 1024L) return false
        return try {
            val header = ByteArray(6)
            file.inputStream().use { input ->
                val read = input.read(header)
                if (read < 4) return false
            }

            val isGzip = header[0] == 0x1f.toByte() && header[1] == 0x8b.toByte()
            val isXz = header[0] == 0xfd.toByte() && header[1] == 0x37.toByte() &&
                header[2] == 0x7a.toByte()
            // Portal's Debian runtime ships as .tar.zst (28 B5 2F FD). Without
            // this check the download is deleted as "invalid" right after the
            // full ~945 MB transfer, so extraction never even starts.
            val isZstd = header[0] == 0x28.toByte() && header[1] == 0xB5.toByte() &&
                header[2] == 0x2F.toByte() && header[3] == 0xFD.toByte()
            isGzip || isXz || isZstd
        } catch (e: Exception) {
            android.util.Log.e(TAG, "Failed to inspect archive signature", e)
            false
        }
    }

    private fun sha256File(file: File): String {
        val digest = MessageDigest.getInstance("SHA-256")
        file.inputStream().use { input ->
            val buffer = ByteArray(256 * 1024)
            while (true) {
                val read = input.read(buffer)
                if (read < 0) break
                digest.update(buffer, 0, read)
            }
        }
        return digest.digest().joinToString("") { "%02x".format(it) }
    }

    /** Rich download progress: fraction 0..1 (-1 when total unknown). */
    data class DownloadProgress(
        val fraction: Float,
        val bytesRead: Long,
        val totalBytes: Long,
        val bytesPerSec: Long
    )

    private enum class AttemptOutcome { DONE, RETRY, FAIL, CANCELLED }

    suspend fun downloadRootfs(
        urlString: String,
        targetFile: File,
        onProgress: (DownloadProgress) -> Unit,
        expectedSize: Long = -1L,
        expectedSha256: String? = null
    ): Boolean = withContext(Dispatchers.IO) {
        if (!isDownloading.compareAndSet(false, true)) {
            android.util.Log.w(TAG, "Download already in progress; skipping duplicate request")
            return@withContext false
        }
        cancellationRequested = false
        val expectedSha = expectedSha256?.trim()?.lowercase()?.takeIf { it.isNotEmpty() }

        try {
            if (targetFile.parentFile?.exists() == false) {
                targetFile.parentFile?.mkdirs()
            }
            val tempFile = File(targetFile.parentFile, "${targetFile.name}.part")
            val metaFile = File(targetFile.parentFile, "${targetFile.name}.part.meta")

            fun deletePartAndMeta() {
                tempFile.delete()
                metaFile.delete()
            }

            fun writeMeta() {
                runCatching {
                    metaFile.writeText(
                        listOf(urlString, expectedSize.toString(), expectedSha.orEmpty())
                            .joinToString("\n")
                    )
                }
            }

            // Adopt an existing partial only when it belongs to this exact
            // asset: sidecar must match when present; a meta-less part is
            // adopted when its size is a strict prefix of the expected
            // total (the pre-resume upgrade case) with a valid signature.
            // The final SHA-256 check in finalizePart() is the backstop.
            fun isAdoptable(): Boolean {
                if (!tempFile.isFile || tempFile.length() == 0L) return false
                if (!looksLikeSupportedArchive(tempFile)) return false
                if (metaFile.isFile) {
                    val lines = runCatching { metaFile.readLines() }.getOrDefault(emptyList())
                    if (lines.getOrNull(0) != urlString) return false
                    val metaSize = lines.getOrNull(1)?.toLongOrNull() ?: -1L
                    if (expectedSize > 0 && metaSize > 0 && metaSize != expectedSize) return false
                    val metaSha = lines.getOrNull(2)?.trim()?.lowercase().orEmpty()
                    if (expectedSha != null && metaSha.isNotEmpty() && metaSha != expectedSha) return false
                    return true
                }
                return expectedSize <= 0 || tempFile.length() < expectedSize
            }

            // Validate a completed .part and rename it into place.
            // Deletes part+meta on signature/SHA mismatch (never spliced).
            fun finalizePart(): Boolean {
                if (!looksLikeSupportedArchive(tempFile)) {
                    android.util.Log.e(TAG, "Downloaded file is not a valid gzip/xz/zstd archive: ${tempFile.absolutePath}")
                    deletePartAndMeta()
                    return false
                }
                if (expectedSha != null && sha256File(tempFile) != expectedSha) {
                    android.util.Log.e(TAG, "Downloaded ${targetFile.name} SHA-256 mismatch; discarding partial")
                    deletePartAndMeta()
                    return false
                }
                if (targetFile.exists() && !targetFile.delete()) {
                    android.util.Log.e(TAG, "Failed to replace old target file: ${targetFile.absolutePath}")
                    return false
                }
                if (!tempFile.renameTo(targetFile)) {
                    android.util.Log.e(TAG, "Failed to move temp file into place: ${targetFile.absolutePath}")
                    return false
                }
                metaFile.delete()
                return true
            }

            if (!isAdoptable()) {
                deletePartAndMeta()
            } else {
                android.util.Log.i(
                    TAG,
                    "Resuming download from ${tempFile.length()} bytes: ${tempFile.absolutePath}"
                )
            }
            writeMeta()

            // Already-complete partial (data finished, rename never ran):
            // finalize without touching the network.
            if (expectedSize > 0 && tempFile.isFile && tempFile.length() == expectedSize && isAdoptable()) {
                if (finalizePart()) {
                    android.util.Log.d(TAG, "Completed partial finalized without network: ${targetFile.absolutePath}")
                    return@withContext true
                }
                // finalizePart deleted the invalid part; fall through to a fresh download.
            }

            var attempt = 0
            while (attempt < MAX_ATTEMPTS) {
                if (cancellationRequested) {
                    android.util.Log.i(TAG, "Download cancelled by user; keeping partial for resume")
                    return@withContext false
                }
                attempt++
                val resumeFrom = if (tempFile.isFile && looksLikeSupportedArchive(tempFile)) {
                    tempFile.length()
                } else {
                    if (tempFile.exists()) deletePartAndMeta()
                    0L
                }
                try {
                    val requestBuilder = Request.Builder().url(urlString)
                    if (resumeFrom > 0) {
                        requestBuilder.header("Range", "bytes=$resumeFrom-")
                    }
                    var outcome = AttemptOutcome.RETRY
                    val call = client.newCall(requestBuilder.build())
                    activeCall.set(call)
                    call.execute().use { response ->
                        when {
                            response.code == 416 && resumeFrom > 0 -> {
                                // Server confirms the range is unsatisfiable:
                                // the partial already has every byte.
                                outcome = if (finalizePart()) AttemptOutcome.DONE else AttemptOutcome.FAIL
                            }
                            !response.isSuccessful -> {
                                android.util.Log.e(TAG, "Download failed with response code: ${response.code} (attempt $attempt/$MAX_ATTEMPTS)")
                                outcome = if (response.code == 404 || response.code == 410) {
                                    AttemptOutcome.FAIL
                                } else {
                                    AttemptOutcome.RETRY
                                }
                            }
                            else -> {
                                val append = response.code == 206 && resumeFrom > 0
                                val contentLength = response.body?.contentLength() ?: -1L
                                var rangeMismatch = false
                                if (append) {
                                    val rangeStart = response.header("Content-Range")
                                        ?.removePrefix("bytes ")
                                        ?.substringBefore("-")
                                        ?.trim()
                                        ?.toLongOrNull()
                                    if (rangeStart != null && rangeStart != resumeFrom) {
                                        android.util.Log.w(
                                            TAG,
                                            "Content-Range start $rangeStart != resume offset $resumeFrom; restarting fresh"
                                        )
                                        rangeMismatch = true
                                    }
                                }
                                val contentType = response.header("Content-Type")?.lowercase() ?: ""
                                val looksLikeErrorPage = !append &&
                                    (contentType.contains("text/html") || contentType.contains("application/json"))
                                when {
                                    rangeMismatch -> {
                                        deletePartAndMeta()
                                        outcome = AttemptOutcome.RETRY
                                    }
                                    looksLikeErrorPage -> {
                                        android.util.Log.e(TAG, "Unexpected content type for rootfs archive: $contentType")
                                        outcome = AttemptOutcome.FAIL
                                    }
                                    response.body == null -> {
                                        outcome = AttemptOutcome.RETRY
                                    }
                                    else -> {
                                        val totalExpected = when {
                                            expectedSize > 0 -> expectedSize
                                            append && contentLength > 0 -> resumeFrom + contentLength
                                            else -> contentLength
                                        }
                                        val base = if (append) resumeFrom else 0L
                                        var totalBytesRead = base
                                        var sessionRead = 0L
                                        val startNs = System.nanoTime()
                                        var lastEmitNs = 0L
                                        fun emit(force: Boolean = false) {
                                            val now = System.nanoTime()
                                            if (!force && now - lastEmitNs < 250_000_000L) return
                                            lastEmitNs = now
                                            val elapsedSec = ((now - startNs).coerceAtLeast(1L)) / 1_000_000_000.0
                                            val bps = (sessionRead / elapsedSec).toLong()
                                            val fraction = if (totalExpected > 0) {
                                                (totalBytesRead.toFloat() / totalExpected.toFloat()).coerceIn(0f, 1f)
                                            } else {
                                                -1f
                                            }
                                            onProgress(DownloadProgress(fraction, totalBytesRead, totalExpected, bps))
                                        }
                                        emit(force = true)
                                        val inputStream = response.body!!.byteStream()
                                        // The block reads the body through a blocking
                                        // InputStream, so a cancelled parent (e.g.
                                        // Activity destroy) is only noticed at a
                                        // suspension point. Check the job each
                                        // iteration so the download stops with
                                        // the Activity instead of continuing as
                                        // an orphan.
                                        val downloadJob = coroutineContext[Job]
                                        FileOutputStream(tempFile, append).use { output ->
                                            val buffer = ByteArray(8192)
                                            var bytesRead: Int
                                            while (true) {
                                                if (cancellationRequested) break
                                                if (downloadJob != null && !downloadJob.isActive) break
                                                bytesRead = inputStream.read(buffer)
                                                if (bytesRead == -1) break
                                                output.write(buffer, 0, bytesRead)
                                                sessionRead += bytesRead
                                                totalBytesRead += bytesRead
                                                emit()
                                            }
                                            output.flush()
                                        }
                                        emit(force = true)
                                        val lengthOk = when {
                                            totalExpected > 0 -> totalBytesRead == totalExpected
                                            contentLength > 0 -> sessionRead == contentLength
                                            else -> true
                                        }
                                        outcome = when {
                                            cancellationRequested -> AttemptOutcome.CANCELLED
                                            !lengthOk -> {
                                                android.util.Log.w(
                                                    TAG,
                                                    "Download incomplete on attempt $attempt: have=$totalBytesRead expected=$totalExpected; keeping partial for resume"
                                                )
                                                AttemptOutcome.RETRY
                                            }
                                            finalizePart() -> AttemptOutcome.DONE
                                            else -> AttemptOutcome.FAIL
                                        }
                                    }
                                }
                            }
                        }
                    }
                    when (outcome) {
                        AttemptOutcome.DONE -> {
                            android.util.Log.d(TAG, "Download completed successfully")
                            return@withContext true
                        }
                        AttemptOutcome.CANCELLED -> {
                            android.util.Log.i(TAG, "Download cancelled by user; keeping partial for resume")
                            return@withContext false
                        }
                        AttemptOutcome.FAIL -> return@withContext false
                        AttemptOutcome.RETRY -> {
                            if (attempt >= MAX_ATTEMPTS) return@withContext false
                            val backoffMs = minOf(30_000L, 2_000L shl (attempt - 1))
                            android.util.Log.w(TAG, "Download retry ${attempt + 1}/$MAX_ATTEMPTS in ${backoffMs}ms (partial kept)")
                            delay(backoffMs)
                        }
                    }
                } catch (e: CancellationException) {
                    android.util.Log.i(TAG, "Download cancelled (attempt $attempt); keeping partial for resume")
                    return@withContext false
                } catch (e: IOException) {
                    if (cancellationRequested || activeCall.get()?.isCanceled() == true) {
                        android.util.Log.i(TAG, "Download cancelled by user (attempt $attempt): ${e.message}; keeping partial for resume")
                        return@withContext false
                    }
                    android.util.Log.w(TAG, "Network error during download (attempt $attempt/$MAX_ATTEMPTS): ${e.message}; keeping partial for resume")
                    if (attempt >= MAX_ATTEMPTS) return@withContext false
                    val backoffMs = minOf(30_000L, 2_000L shl (attempt - 1))
                    delay(backoffMs)
                } catch (e: Exception) {
                    if (cancellationRequested) {
                        android.util.Log.i(TAG, "Download cancelled by user (attempt $attempt); keeping partial for resume")
                        return@withContext false
                    }
                    android.util.Log.e(TAG, "Unexpected error during download", e)
                    return@withContext false
                }
            }
            false
        } finally {
            activeCall.set(null)
            isDownloading.set(false)
        }
    }
}
