package com.winland.server.engine

import android.content.Context
import android.util.Log
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import java.io.*
import java.util.concurrent.TimeUnit
import com.winland.server.utils.*

class TerminalManager {
    private val TAG = "TerminalManager"
    private var process: Process? = null
    private var writer: PrintWriter? = null
    private var readerJob: Job? = null
    private var appContext: Context? = null
    private val scope = CoroutineScope(Dispatchers.IO + SupervisorJob())
    private val sessionMutex = Mutex()

    private val _outputFlow = MutableSharedFlow<String>(replay = 100)
    val outputFlow = _outputFlow.asSharedFlow()

    fun start() {
        scope.launch { ensureSession() }
    }

    private suspend fun ensureSession(): Process? {
        return sessionMutex.withLock {
            process?.let { if (it.isAlive) return it }

            try {
                val ctx = appContext
                val filesDir = ctx?.getUnifiedFilesDir() ?: "/data/user/0/com.winland.server/files"
                val active = runCatching {
                    File(filesDir, "active-distro").readText().trim()
                }.getOrDefault("").ifEmpty { "debian" }
                val rootfsDir = ctx?.getUnifiedRootfsDir(active) ?: "$filesDir/rootfs_$active"
                val tmpDir = ctx?.getUnifiedTmpDir() ?: "$filesDir/tmp"

                // Ensure fake DRM/sysfs trees exist (created by desktop session,
                // but terminal may start first).
                java.io.File("$filesDir/tmp/fake-dri").mkdirs()
                java.io.File("$filesDir/tmp/fake-pci").mkdirs()
                java.io.File("$filesDir/tmp/fake-sysfs/drm").mkdirs()
                java.io.File("$filesDir/tmp/fake-sysfs/class-drm/renderD128").mkdirs()
                java.io.File("$tmpDir/dev/shm").mkdirs()
                java.io.File("$rootfsDir/sys/.empty").mkdirs()
                java.io.File("$tmpDir/pulse-runtime").mkdirs()

                val prootBin = ProotManager.prootPath(ctx!!)

                val pb = ProcessBuilder().apply {
                    command(
                        prootBin,
                        "-0", "-r", rootfsDir, "-w", "/root", "--link2symlink",
                        "-b", "/proc",
                        "-b", "$filesDir/tmp/fake-pci/devices:/proc/bus/pci/devices",
                        "-b", "/sys",
                        "-b", "/dev",
                        "-b", "/dev/pts",
                        "-b", "$tmpDir/dev/shm:/dev/shm",
                        "-b", "$rootfsDir/sys/.empty:/sys/fs/selinux",
                        "-b", "/proc/self/fd:/dev/fd",
                        "-b", "/proc/self/fd/0:/dev/stdin",
                        "-b", "/proc/self/fd/1:/dev/stdout",
                        "-b", "/proc/self/fd/2:/dev/stderr",
                        "-b", "/dev/null:/dev/null",
                        "-b", "/dev/zero:/dev/zero",
                        "-b", "/dev/urandom:/dev/random",
                        "-b", "/dev/urandom:/dev/urandom",
                        "-b", "$filesDir/tmp/fake-dri:/dev/dri",
                        "-b", "$filesDir/tmp:/tmp",
                        "-b", "/storage/emulated/0:/external_storage",
                        "/usr/bin/env", "-i",
                        "HOME=/root",
                        "TERM=xterm",
                        "PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin",
                        "WAYLAND_DISPLAY=wayland-0",
                        "XDG_RUNTIME_DIR=/tmp/winland-runtime/root",
                        "WINLAND_SOCKET_DIR=/tmp",
                        "TMPDIR=/tmp",
                        "PULSE_SERVER=unix:/tmp/pulse-runtime/native",
                        "MOZ_ENABLE_WAYLAND=1",
                        "_JAVA_AWT_WM_NONREPARENTING=1",
                        "/bin/bash", "-c",
                        "runuser -u winland -- bash"
                    )
                    redirectErrorStream(true)
                }

                val p = pb.start()
                process = p
                writer = PrintWriter(OutputStreamWriter(p.outputStream), true)

                readerJob = scope.launch {
                    val reader = BufferedReader(InputStreamReader(p.inputStream))
                    var line: String?
                    while (reader.readLine().also { line = it } != null) {
                        _outputFlow.tryEmit(line!!)
                    }
                    _outputFlow.tryEmit("[Terminal exited]")
                    process = null
                    writer = null
                }

                Log.i(TAG, "proot terminal started (winland user)")
                p
            } catch (e: Exception) {
                Log.e(TAG, "Terminal failed to start", e)
                null
            }
        }
    }

    fun sendCommand(command: String) {
        scope.launch {
            val p = ensureSession() ?: return@launch
            writer?.println(command)
            writer?.flush()
        }
    }

    fun ensureChrootSession(context: Context, distroId: String = "debian") {
        appContext = context.applicationContext
        scope.launch { ensureSession() }
    }

    fun stop() {
        scope.launch {
            writer?.close()
            process?.destroyForcibly()
            process = null
            writer = null
            readerJob?.cancel()
        }
    }
}
