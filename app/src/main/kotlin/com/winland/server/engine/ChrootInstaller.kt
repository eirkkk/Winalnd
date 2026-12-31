package com.winland.server.engine

import android.content.Context
import android.os.Environment
import android.util.Log
import android.view.WindowManager
import com.winland.server.utils.getUnifiedFilesDir
import com.winland.server.utils.getUnifiedRootfsDir
import com.winland.server.utils.getUnifiedTmpDir
import com.winland.server.utils.RootUtils
import java.io.File
import java.util.concurrent.TimeUnit
import java.util.concurrent.TimeoutException
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger
import com.winland.server.ExecutionModeManager
import com.winland.server.NativeBridge
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

object ChrootInstaller {

    private const val TAG = "ChrootInstaller"
    private val isBootingOrRunning = AtomicBoolean(false)
    private val isInstalling = AtomicBoolean(false)
    // Boot generation: startChroot owns the flag only while its generation
    // is current. stopChroot revokes ownership first, so a mid-boot stop
    // can't be undone by the boot's finally block clearing the flag from
    // under a second start.
    private val bootGeneration = AtomicInteger(0)
    private val rootCommandMutex = Mutex()
    // Direct (sh) and root (su) runners serialize separately: a 30-minute
    // direct boot must not block a root stop (and vice versa). Cross-mode
    // races are still guarded by isBootingOrRunning/bootGeneration.
    private val directCommandMutex = Mutex()

    private val _logFlow = MutableSharedFlow<String>(replay = 100)
    val logFlow = _logFlow.asSharedFlow()

    private fun getMarkerExtracted(distroId: String) = "rootfs_extracted_$distroId"
    private fun getMarkerInstalled(distroId: String) = "rootfs_installed_$distroId"

    fun setupVersionStampFile(context: Context, distroId: String): File =
        File(context.filesDir, "winland-setup-version-$distroId.txt")

    fun currentVersionName(context: Context): String =
        runCatching {
            context.packageManager.getPackageInfo(context.packageName, 0).versionName ?: ""
        }.getOrDefault("")

    /**
     * True when the APK version changed since this rootfs last completed
     * Setup and the rootfs is already installed: the launch path should
     * re-run the idempotent Setup pass once so new links/tools reach the
     * existing rootfs. A missing stamp (pre-stamp installs) counts pending.
     */
    fun isSetupUpdatePending(context: Context, distroId: String): Boolean {
        val filesDir = context.getUnifiedFilesDir()
        val installedMarker = File("$filesDir/profileInstalled/${getMarkerInstalled(distroId)}")
        if (!installedMarker.exists()) return false
        val stamped = runCatching { setupVersionStampFile(context, distroId).readText().trim() }.getOrDefault("")
        return stamped != currentVersionName(context)
    }

    fun stampSetupVersion(context: Context, distroId: String) {
        runCatching {
            val current = currentVersionName(context)
            if (current.isNotEmpty()) setupVersionStampFile(context, distroId).writeText(current)
        }
    }

    /**
     * True when [rootfsDir] is a sealed prebuilt image (built by
     * scripts/build-distro-image.sh): the Portal completion/version
     * markers, the Winland image manifest, and the desktop binaries are
     * all baked in, so the first-run on-device setup pass is unnecessary.
     */
    fun isPrebuiltSealedImage(rootfsDir: File): Boolean {
        val versionMarker = File(rootfsDir, "etc/portal-runtime-version")
        return File(rootfsDir, ".portal-runtime-complete").isFile &&
            File(rootfsDir, "etc/winland-image.json").isFile &&
            versionMarker.isFile && versionMarker.length() > 0 &&
            File(rootfsDir, "usr/bin/kwin_wayland").exists() &&
            File(rootfsDir, "usr/bin/startplasma-wayland").exists()
    }

    /**
     * Marks a freshly extracted sealed image as installed (host-side
     * marker + setup version stamp) so the dashboard offers Run directly.
     * Returns false for bare/base rootfs downloads, which still need the
     * classic Setup pass. Idempotent.
     */
    fun promotePrebuiltImage(context: Context, distroId: String): Boolean {
        val rootfsDir = File(context.getUnifiedRootfsDir(distroId))
        if (!isPrebuiltSealedImage(rootfsDir)) return false
        val filesDir = context.getUnifiedFilesDir()
        val installedMarker = File("$filesDir/profileInstalled/${getMarkerInstalled(distroId)}")
        return try {
            installedMarker.parentFile?.mkdirs()
            if (!installedMarker.exists()) installedMarker.writeText("prebuilt")
            stampSetupVersion(context, distroId)
            _logFlow.tryEmit("INFO: prebuilt sealed $distroId image detected; skipping on-device setup")
            true
        } catch (error: Exception) {
            _logFlow.tryEmit("ERROR: failed to promote prebuilt $distroId image: ${error.message}")
            false
        }
    }

    data class ChrootStatus(
        val installed: Boolean,
        val ready: Boolean,
        val reason: String,
        val extracted: Boolean
    )

    private fun hasExtractedRootfsLayout(rootfsDir: String): Boolean {
        val rootDir = File(rootfsDir)
        val etcDir = File(rootDir, "etc")
        val usrDir = File(rootDir, "usr")
        return rootDir.isDirectory && etcDir.isDirectory && usrDir.isDirectory
    }

    private fun ensureDirectory(path: String, label: String): File {
        val dir = File(path)
        if (dir.exists() && !dir.isDirectory) {
            _logFlow.tryEmit("WARN: replacing stale file at $label: $path")
            if (!dir.delete()) {
                throw IllegalStateException("failed to remove stale file at $label: $path")
            }
        }

        if (!dir.exists() && !dir.mkdirs()) {
            throw IllegalStateException("failed to create $label directory: $path")
        }

        return dir
    }


    private fun ensureRootfsDirectory(path: String): File {
        val dir = File(path)
        if (dir.exists() && !dir.isDirectory) {
            throw IllegalStateException("rootfs path is not a directory: $path")
        }
        if (!dir.exists() && !dir.mkdirs()) {
            throw IllegalStateException("failed to create rootfs directory: $path")
        }
        return dir
    }

    fun isInstallInProgress(): Boolean = isInstalling.get()

    fun isStartOrRunInProgress(): Boolean = isBootingOrRunning.get()

    private fun hasRecordAudioPermission(context: Context): Boolean {
        return try {
            androidx.core.content.ContextCompat.checkSelfPermission(
                context,
                android.Manifest.permission.RECORD_AUDIO
            ) == android.content.pm.PackageManager.PERMISSION_GRANTED
        } catch (_: Exception) {
            false
        }
    }

    fun getChrootStatus(context: Context, distroId: String): ChrootStatus {
        val filesDir = context.getUnifiedFilesDir()
        val rootfsDir = context.getUnifiedRootfsDir(distroId)
        try {
            ensureDirectory("$filesDir/profileInstalled", "profileInstalled")
        } catch (_: Exception) {
            return ChrootStatus(
                installed = false,
                ready = false,
                reason = "Runtime marker directory is broken",
                extracted = false
            )
        }
        val extractedMarker = File("$filesDir/profileInstalled/${getMarkerExtracted(distroId)}")
        val installedMarker = File("$filesDir/profileInstalled/${getMarkerInstalled(distroId)}")
        val extractedLayoutPresent = hasExtractedRootfsLayout(rootfsDir)

        if (!extractedMarker.exists() && !extractedLayoutPresent) {
            return ChrootStatus(
                installed = false,
                ready = false,
                reason = "Not installed or incomplete rootfs",
                extracted = false
            )
        }

        if (!extractedMarker.exists() && extractedLayoutPresent) {
            try {
                extractedMarker.parentFile?.mkdirs()
                extractedMarker.writeText("ok")
            } catch (_: Exception) {
                // If marker write fails, still report based on actual rootfs contents.
            }
        }

        if (!hasExtractedRootfsLayout(rootfsDir)) {
            return ChrootStatus(
                installed = false,
                ready = false,
                reason = "Rootfs layout is missing or broken",
                extracted = false
            )
        }

        if (!installedMarker.exists()) {
            return ChrootStatus(
                installed = false,
                ready = false,
                reason = "Rootfs extracted. Setup required",
                extracted = true
            )
        }

        // Self-heal runtime tmp directory if user manually deletes it.
        try {
            ensureDirectory(context.getUnifiedTmpDir(), "tmp")
        } catch (_: Exception) {
            return ChrootStatus(
                installed = true,
                ready = false,
                reason = "Environment missing (tmp dir) and recreation failed",
                extracted = true
            )
        }

        return ChrootStatus(
            installed = true,
            ready = true,
            reason = "Ready",
            extracted = true
        )
    }

    suspend fun extractRootfs(context: Context, filename: String, distroId: String): Result<Unit> {
        val filesDir = context.getUnifiedFilesDir()
        val downloadsDir = "$filesDir/downloads"
        val rootfsDir = context.getUnifiedRootfsDir(distroId)
        val stagedRootfsDir = "$filesDir/rootfs_${distroId}.new"
        val backupRootfsDir = "$filesDir/rootfs_${distroId}_prev"
        val tmpDir = context.getUnifiedTmpDir()
        val profileInstalledDir = "$filesDir/profileInstalled"

        try {
            ensureDirectory(downloadsDir, "downloads")
            ensureRootfsDirectory(rootfsDir)
            ensureDirectory(tmpDir, "tmp")
            ensureDirectory(profileInstalledDir, "profileInstalled")
        } catch (error: Exception) {
            _logFlow.tryEmit("ERROR: ${error.message}")
            return Result.failure(error)
        }

        val rootfsArchive = File(downloadsDir, filename)
        if (!rootfsArchive.exists()) {
            _logFlow.tryEmit("ERROR: Rootfs file not found: ${rootfsArchive.absolutePath}")
            return Result.failure(IllegalStateException("rootfs archive not found"))
        }

        if (rootfsArchive.length() < 10L * 1024L * 1024L) {
            _logFlow.tryEmit("ERROR: Rootfs archive is too small/corrupted: ${rootfsArchive.length()} bytes")
            return Result.failure(IllegalStateException("rootfs archive is invalid or incomplete; please re-download"))
        }
        
        // --- [Winland OS: Proot (rootless) extraction path] ---
        // Pure-Java extraction: the shell script depends on
        // $filesDir/bin/busybox, which is not executable on targetSdk 29+
        // devices (W^X). Everything here is app-private storage owned by the
        // app UID, so no privilege — and no busybox — is needed.
        if (ExecutionModeManager.isProot(context)) {
            return extractRootfsProot(
                context = context,
                rootfsArchive = rootfsArchive,
                stagedRootfsDir = stagedRootfsDir,
                rootfsDir = rootfsDir,
                backupRootfsDir = backupRootfsDir,
                profileInstalledDir = profileInstalledDir,
                distroId = distroId
            )
        }

        // --- [Winland OS: Deploy Internal Busybox BEFORE extraction] ---
        deployInternalBusybox(context, filesDir)

        val scriptFile = File(context.cacheDir, "extract_rootfs.sh")
        val script = ChrootScriptBuilder.buildExtractScript(
            filesDir = filesDir,
            nativeLibDir = context.applicationInfo.nativeLibraryDir,
            downloadsDir = downloadsDir,
            rootfsDir = rootfsDir,
            stagedRootfsDir = stagedRootfsDir,
            backupRootfsDir = backupRootfsDir,
            tmpDir = tmpDir,
            profileInstalledDir = profileInstalledDir,
            filename = filename,
            extractedMarker = getMarkerExtracted(distroId),
            installedMarker = getMarkerInstalled(distroId)
        )

        scriptFile.writeText(script)
        return dispatchCommand(
            context = context,
            command = "sh ${scriptFile.absolutePath}",
            timeoutMinutes = 120,
            operation = "extractRootfs"
        )
    }

    /**
     * Rootless extraction: decode the archive with the built-in Java
     * decoder, then unwrap/validate/swap exactly like the shell script.
     * No busybox, no mounts, no privileges required.
     */
    private suspend fun extractRootfsProot(
        context: Context,
        rootfsArchive: File,
        stagedRootfsDir: String,
        rootfsDir: String,
        backupRootfsDir: String,
        profileInstalledDir: String,
        distroId: String
    ): Result<Unit> {
        val log: (String) -> Unit = { _logFlow.tryEmit(it) }
        log("INFO: preparing directory layout...")
        val staged = File(stagedRootfsDir)
        if (staged.exists()) staged.deleteRecursively()
        if (!staged.mkdirs()) {
            val error = "failed to create staging directory: $stagedRootfsDir"
            log("ERROR: $error")
            return Result.failure(IllegalStateException(error))
        }

        log("INFO: extracting rootfs with built-in decoder...")
        val extractResult = ProotRootfsExtractor.extract(rootfsArchive, staged, log)
        if (extractResult.isFailure) {
            val error = extractResult.exceptionOrNull()
            log("ERROR: rootfs extraction failed: ${error?.message}")
            log("ERROR: removed invalid archive; please download again")
            staged.deleteRecursively()
            rootfsArchive.delete()
            return Result.failure(
                IllegalStateException("rootfs extraction failed; archive may be incomplete or invalid", error)
            )
        }

        val finalizeResult = ProotRootfsExtractor.finalizeStagedRootfs(
            stagedRootfsDir = staged,
            rootfsDir = File(rootfsDir),
            backupRootfsDir = File(backupRootfsDir),
            profileInstalledDir = File(profileInstalledDir),
            extractedMarker = getMarkerExtracted(distroId),
            onLog = log
        )
        if (finalizeResult.isFailure) {
            val error = finalizeResult.exceptionOrNull()
            log("ERROR: ${error?.message}")
            staged.deleteRecursively()
            return Result.failure(error ?: IllegalStateException("rootfs finalization failed"))
        }
        return Result.success(Unit)
    }

    suspend fun setupRootfs(context: Context, distroId: String): Result<Unit> {
        if (!isInstalling.compareAndSet(false, true)) {
            return Result.failure(IllegalStateException("setup already in progress"))
        }

        try {
            val filesDir = context.getUnifiedFilesDir()
            val rootfsDir = context.getUnifiedRootfsDir(distroId)
            val tmpDir = context.getUnifiedTmpDir()
            val profileInstalledDir = "$filesDir/profileInstalled"
            val extractedMarker = File("$profileInstalledDir/${getMarkerExtracted(distroId)}")
            val installedMarker = File("$profileInstalledDir/${getMarkerInstalled(distroId)}")
            val appUid = android.os.Process.myUid()

            try {
                ensureRootfsDirectory(rootfsDir)
                ensureDirectory(tmpDir, "tmp")
                ensureDirectory(profileInstalledDir, "profileInstalled")
            } catch (error: Exception) {
                _logFlow.tryEmit("ERROR: ${error.message}")
                return Result.failure(error)
            }

            // Setup runs entirely under proot (fake root): no host-side
            // real-root writes. The tree is app-owned by construction
            // (extraction as app uid); only os-release readability is
            // normalized, as the app uid, without su. (Kali's tarball
            // os-release can be 0700 root-owned inside the archive;
            // proot's fakeown view may still hide it, and the engine
            // reads it host-side as app uid.)
            try {
                runCatching {
                    java.nio.file.Files.setPosixFilePermissions(
                        java.nio.file.Paths.get("$rootfsDir/usr/lib/os-release"),
                        setOf(
                            java.nio.file.attribute.PosixFilePermission.OWNER_READ,
                            java.nio.file.attribute.PosixFilePermission.OWNER_WRITE,
                            java.nio.file.attribute.PosixFilePermission.GROUP_READ,
                            java.nio.file.attribute.PosixFilePermission.OTHERS_READ
                        )
                    )
                }
            } catch (_: Exception) {
            }

            if (!extractedMarker.exists() || !hasExtractedRootfsLayout(rootfsDir)) {
                return Result.failure(IllegalStateException("rootfs is not extracted; press Install first"))
            }

            // Fresh sealed prebuilt image (no host install marker yet):
            // everything setup would do is already baked in, so promote
            // and return instead of running the multi-hour guest setup.
            // Existing installs keep the full pass: the APK-update flow
            // (isSetupUpdatePending) relies on it to land new fixes.
            if (!installedMarker.exists() && promotePrebuiltImage(context, distroId)) {
                return Result.success(Unit)
            }

            val setupName = "setup_${distroId}.sh"
            val setupTarget = File(tmpDir, setupName)
            setupTarget.parentFile?.mkdirs()
            context.assets.open(setupName).use { input ->
                setupTarget.outputStream().use { output ->
                    input.copyTo(output)
                }
            }

            // Ship the Anland Mesa runtime from the APK so setup never depends
            // on GitHub being reachable for the GPU driver. setup_debian.sh
            // extracts /tmp/anland-mesa.tar.gz when present before trying the
            // network.
            try {
                var copied = false
                // .bin first: it is the pinned Mesa tarball (SHA-256
                // matches LAYER_SHA256 / setup scripts). The legacy
                // .tar.gz asset is an older build whose SHA never
                // matches the pin, so setup discarded it and skipped
                // the GPU overlay entirely.
                for (assetName in listOf("mesa/anland-mesa.bin", "mesa/anland-mesa.tar.gz", "mesa/anland-mesa.tar")) {
                    try {
                        context.assets.open(assetName).use { input ->
                            File(tmpDir, "anland-mesa.tar.gz").outputStream().use { output ->
                                input.copyTo(output)
                            }
                        }
                        copied = true
                        break
                    } catch (_: java.io.FileNotFoundException) {
                        // Try the next packaged name (AGP may store the gzip
                        // asset under its uncompressed .tar name).
                    }
                }
                if (!copied) {
                    // Asset absent (e.g. another distro build); setup falls back to download.
                }
            } catch (_: Exception) {
                // Ignore; setup falls back to downloading the runtime.
            }

            // Ship the Kali-native Anland KWin .deb set from the APK so the
            // Kali setup installs exactly the Anland build validated in the
            // build chroot (Kali Qt 6.11/KDE 6.7) instead of downloading the
            // Debian Anland build. Assets live in assets/anland-kali/ and are
            // staged as guest /tmp/anland-kali/*.deb (tmpDir is the guest /tmp).
            if (distroId == "kali") {
                try {
                    val debDir = File(tmpDir, "anland-kali")
                    debDir.mkdirs()
                    for (assetName in context.assets.list("anland-kali").orEmpty()) {
                        if (!assetName.endsWith(".deb")) continue
                        context.assets.open("anland-kali/$assetName").use { input ->
                            File(debDir, assetName).outputStream().use { output ->
                                input.copyTo(output)
                            }
                        }
                    }
                } catch (_: Exception) {
                    // Ignore; setup falls back to the stock Kali KWin.
                }
            }

            // --- Setup always runs entirely under proot (fake root) ---
            // Real-root chroot setup (winland-setup mounts + busybox
            // chroot) bypassed syscall translation: tar hit ENOSYS
            // (openat2, kernel 4.14) and real-root ownership broke
            // fakeown/meta consistency. Setup is proot-only now.
            run {
                _logFlow.tryEmit("INFO: Deploying proot backend (rootless mode)...")
                try {
                    ProotManager.deployProot(context)
                    ProotManager.prepareGuestDirs(rootfsDir, filesDir, tmpDir)
                } catch (error: Exception) {
                    _logFlow.tryEmit("ERROR: proot deploy failed: ${error.message}")
                    return Result.failure(error)
                }

                // Stage the distro setup script INSIDE the guest (the root
                // path does this via the winland-setup native binary, which
                // performs mounts and is therefore root-only). Pure file copy
                // as the app UID — no privilege needed.
                try {
                    val guestSetupDir = File("$rootfsDir/tmp")
                    if (!guestSetupDir.exists()) guestSetupDir.mkdirs()
                    val guestSetup = File(guestSetupDir, setupName)
                    setupTarget.copyTo(guestSetup, overwrite = true)
                    guestSetup.setExecutable(true, false)
                    _logFlow.tryEmit("INFO: staged $setupName into guest /tmp")
                } catch (error: Exception) {
                    _logFlow.tryEmit("ERROR: failed to stage setup script into guest: ${error.message}")
                    return Result.failure(error)
                }

                _logFlow.tryEmit("INFO: Executing rootless (proot) environment setup...")
                val externalStoragePath = Environment.getExternalStorageDirectory().path
                val prootScriptFile = File(context.cacheDir, "post_setup_rootfs_proot.sh")
                val prootScript = ProotScriptBuilder.buildProotPostSetupScript(
                    filesDir = filesDir,
                    rootfsDir = rootfsDir,
                    tmpDir = tmpDir,
                    nativeLibDir = context.applicationInfo.nativeLibraryDir,
                    profileInstalledDir = profileInstalledDir,
                    externalStoragePath = externalStoragePath,
                    distroId = distroId,
                    installedMarker = getMarkerInstalled(distroId),
                    noSeccomp = ProotManager.noSeccomp(context)
                )
                prootScriptFile.writeText(prootScript)
                val prootResult = dispatchCommand(
                    context = context,
                    command = "sh ${prootScriptFile.absolutePath}",
                    timeoutMinutes = 240,
                    operation = "postSetupRootfsProot"
                )

                return if (prootResult.isSuccess && installedMarker.exists()) {
                    stampSetupVersion(context, distroId)
                    Result.success(Unit)
                } else {
                    Result.failure(prootResult.exceptionOrNull() ?: IllegalStateException("proot setup did not create marker file"))
                }
            }

        } finally {
            isInstalling.set(false)
        }
    }

    suspend fun installRootfs(context: Context, filename: String, distroId: String): Result<Unit> {
        val extract = extractRootfs(context, filename, distroId)
        if (extract.isFailure) {
            return Result.failure(extract.exceptionOrNull() ?: IllegalStateException("extract failed"))
        }
        return setupRootfs(context, distroId)
    }

    suspend fun startChroot(context: Context, distroId: String, density: Float): Result<Unit> {
        if (!isBootingOrRunning.compareAndSet(false, true)) {
            _logFlow.tryEmit("INFO: chroot already starting/running; skipping duplicate request")
            return Result.failure(IllegalStateException("chroot already starting/running"))
        }
        val myGeneration = bootGeneration.incrementAndGet()
        // Sample the execution mode ONCE for the whole op: re-reading it
        // before each step mixes runners/scripts if the user flips mode
        // mid-boot (e.g. proot kill + chroot boot).
        val proot = ExecutionModeManager.isProot(context)
        fun clearBootFlagIfOwner() {
            if (bootGeneration.get() == myGeneration) {
                isBootingOrRunning.set(false)
            }
        }

        val filesDir = context.getUnifiedFilesDir()
        val rootfsDir = context.getUnifiedRootfsDir(distroId)
        val tmpDir = context.getUnifiedTmpDir()
        val externalStoragePath = Environment.getExternalStorageDirectory().path
        val installMarker = File("$filesDir/profileInstalled/${getMarkerInstalled(distroId)}")


        if (!installMarker.exists()) {
            _logFlow.tryEmit("ERROR: rootfs is not installed yet (missing marker)")
            clearBootFlagIfOwner()
            return Result.failure(IllegalStateException("missing install marker"))
        }

        if (!hasExtractedRootfsLayout(rootfsDir)) {
            _logFlow.tryEmit("ERROR: invalid rootfs layout (missing rootfs/etc/usr)")
            clearBootFlagIfOwner()
            return Result.failure(IllegalStateException("invalid rootfs layout"))
        }

        try {
            ensureDirectory(tmpDir, "tmp")
            ensureDirectory("$filesDir/profileInstalled", "profileInstalled")
        } catch (error: Exception) {
            _logFlow.tryEmit("ERROR: ${error.message}")
            clearBootFlagIfOwner()
            return Result.failure(error)
        }

        // --- Cross-mode stale session cleanup ---
        // Switching execution modes (or restarting the app) never stops the
        // previous session: a lingering desktop fights the new boot over /tmp
        // sockets (pulseaudio `native`, fifos, XDG links) and fails the boot.
        // Kill leftovers from BOTH modes, best-effort:
        // - direct runner (app UID) kills proot-mode leftovers,
        // - root runner (su) kills root-mode leftovers (app UID cannot
        //   signal uid-0 processes, so both runners are needed; skipped
        //   entirely when no root is available).
        _logFlow.tryEmit("INFO: cleaning stale session processes (both modes)...")
        val killScript = ProotScriptBuilder.buildProotStopScript(filesDir, rootfsDir)
        // Cache the root probe first: root can signal BOTH the app-uid and the
        // root-owned leftovers, so a single root run replaces the two.
        val hasRoot = RootUtils.isRootAvailable()
        if (hasRoot) {
            runCatching {
                executeRootCommand(
                    command = killScript,
                    timeoutMinutes = 2,
                    operation = "preBootKillRoot"
                )
            }
        } else {
            runCatching {
                executeDirectCommand(
                    command = killScript,
                    timeoutMinutes = 2,
                    operation = "preBootKillDirect"
                )
            }
        }

        // sudo only accepts policy files owned by root. The rootfs is owned by
        // the app uid (the guest sees 10224), so the app cannot chown them; do
        // it through the root runner. 0444 keeps them readable by the app uid.
        if (hasRoot) {
            val sudoersFix = buildString {
                append("printf 'winland ALL=(ALL:ALL) NOPASSWD: ALL\\n' > '")
                append(rootfsDir).append("/etc/sudoers.d/90-winland'; ")
                append("chown 0:0 '").append(rootfsDir).append("/etc/sudoers' '")
                append(rootfsDir).append("/etc/sudoers.d' '")
                append(rootfsDir).append("/etc/sudoers.d/90-winland'; ")
                append("chmod 0444 '").append(rootfsDir).append("/etc/sudoers' '")
                append(rootfsDir).append("/etc/sudoers.d/90-winland'; ")
                append("chmod 0755 '").append(rootfsDir).append("/etc/sudoers.d'")
            }
            runCatching {
                executeRootCommand(
                    command = sudoersFix,
                    timeoutMinutes = 1,
                    operation = "fixSudoersOwnership"
                )
            }
        }

        // The Anland surface now covers the whole display (immersive), but the
        // saved KWin output mode can still be the old inset height. Match the
        // mode to the display so the consumer does not scale the guest output.
        runCatching {
            // getRealMetrics returns the whole panel; resources.displayMetrics
            // reports the activity window (inset height) and would pin KWin to
            // a mode that does not match the fullscreen Anland surface.
            val wm = context.getSystemService(WindowManager::class.java)
            val real = android.util.DisplayMetrics()
            @Suppress("DEPRECATION")
            wm.defaultDisplay.getRealMetrics(real)
            val kwinOut = File("$rootfsDir/home/winland/.config/kwinoutputconfig.json")
            if (kwinOut.exists()) {
                val text = kwinOut.readText()
                    .replace(Regex("\"height\"\\s*:\\s*\\d+"), "\"height\": ${real.heightPixels}")
                    .replace(Regex("\"width\"\\s*:\\s*\\d+"), "\"width\": ${real.widthPixels}")
                kwinOut.writeText(text)
            }
        }

        // Stale X11 sockets (.X11-unix/X0) from the previous session's
        // Xwayland block the new boot in BOTH directions (proot<->chroot):
        // the new Xwayland cannot bind an occupied socket path and the
        // desktop dies. Safe to wipe: Xwayland recreates them every boot.
        // NOTE: never touch $tmpDir/wayland-0 itself (host compositor).
        // NOTE 2: never touch the compositor-owned server's CURRENT X0:
        // The Anland display transport launches it BEFORE startChroot, so wiping it
        // here would unlink the live socket out from under the guest.
        // (A truly stale X0 is replaced anyway: the launcher unlinks the
        // path before bind, and steals dead locks via kill-probe.)
        runCatching {
            val x11Dir = File("$tmpDir/.X11-unix")
            val removed = x11Dir.listFiles()
                ?.filter { it.name != "X0" }
                ?.onEach { it.deleteRecursively() }?.size ?: 0
            _logFlow.tryEmit("INFO: cleaned $removed stale .X11-unix entries (kept live X0)")
        }

        // Wipe the previous session's hidden files (.*) and logs (*.log)
        // from the shared tmp dir, in BOTH switch directions. Root-owned
        // (uid-0) leftovers from chroot mode cannot be removed by the app
        // UID, so this MUST run as root whenever root is available —
        // including when the user just enabled root while in proot mode,
        // or is leaving chroot for proot (root must stay enabled until
        // this cleanup runs on the first boot after the switch).
        // Only hidden + *.log are removed. Preserved: wayland-0* (host
        // compositor), audio_bridge/, pulse files, *.deb, setup scripts.
        _logFlow.tryEmit("INFO: wiping stale tmp logs/hidden files...")
        val wipeScript = """
            T="$tmpDir"
            # Preserve the compositor-owned XWayland child's post-mortem log
            # (xwayland.log holds the server's fatal-error lines; truncated
            # per launch by the compositor, so it never grows unbounded).
            for f in "${'$'}T"/*.log; do
                [ -e "${'$'}f" ] || continue
                [ "${'$'}f" = "${'$'}T/xwayland.log" ] || rm -f "${'$'}f"
            done 2>/dev/null || true
            # Preserve the compositor-owned server's live display lock
            # (.X0-lock) AND its live socket dir (.X11-unix): both are
            # created BEFORE startChroot by the compositor-owned launch.
            # Wiping them unlinks the live X0 socket out from under the
            # guest ("X server already running" vs unreachable display).
            # Stale contents are handled separately: the Kotlin cleaner
            # above preserves the live X0, and a dead server's files are
            # replaced on relaunch (bind unlinks stale path, dead locks
            # are stolen via kill-probe).
            find "${'$'}T" -maxdepth 1 -name '.*' ! -name '.' ! -name '..' ! -name '.X0-lock' ! -name '.X11-unix' -exec rm -rf {} + 2>/dev/null || true
            exit 0
        """.trimIndent()
        if (hasRoot) {
            runCatching {
                executeRootCommand(
                    command = wipeScript,
                    timeoutMinutes = 2,
                    operation = "preBootWipeRoot"
                )
            }
        } else {
            runCatching {
                executeDirectCommand(
                    command = wipeScript,
                    timeoutMinutes = 2,
                    operation = "preBootWipeDirect"
                )
            }
        }

        val bootScript = if (proot) {
            _logFlow.tryEmit("INFO: booting desktop via proot (rootless mode)")
            try {
                ProotManager.deployProot(context)
                ProotManager.deployGpuShim(context, rootfsDir)
                ProotManager.prepareGuestDirs(rootfsDir, filesDir, tmpDir)
            } catch (error: Exception) {
                _logFlow.tryEmit("ERROR: proot deploy failed: ${error.message}")
                clearBootFlagIfOwner()
                return Result.failure(error)
            }
            ProotScriptBuilder.buildProotRunScript(
                filesDir = filesDir,
                rootfsDir = rootfsDir,
                tmpDir = tmpDir,
                nativeLibDir = context.applicationInfo.nativeLibraryDir,
                externalStoragePath = externalStoragePath,
                density = density,
                distroId = distroId,
                noSeccomp = ProotManager.noSeccomp(context)
            )
        } else {
            ChrootScriptBuilder.buildRunScript(
                filesDir = filesDir,
                nativeLibDir = context.applicationInfo.nativeLibraryDir,
                rootfsDir = rootfsDir,
                tmpDir = tmpDir,
                externalStoragePath = externalStoragePath,
                density = density,
                distroId = distroId
            )
        }

        // Keep the exact script on disk: proot/ptrace failures are otherwise
        // impossible to reproduce outside the app process (native lib path,
        // bind set and env are generated per launch).
        try { File(tmpDir, "last_boot_script.sh").writeText(bootScript) } catch (_: Exception) {}

        return try {
            if (hasRecordAudioPermission(context)) {
                NativeBridge.startRecording()
            } else {
                _logFlow.tryEmit("WARN: RECORD_AUDIO not granted; microphone bridge skipped (playback unaffected)")
            }
            // Explicit runner from the sampled mode (not dispatchCommand):
            // a mid-boot Settings flip must not reroute the boot script.
            val result = if (proot) {
                executeDirectCommand(
                    command = bootScript,
                    timeoutMinutes = 30,
                    operation = "startChroot"
                )
            } else {
                executeRootCommand(
                    command = bootScript,
                    timeoutMinutes = 30,
                    operation = "startChroot"
                )
            }
            if (result.isSuccess) {
                NativeBridge.markSessionActive(context)
            }
            result
        } finally {
            clearBootFlagIfOwner()
        }
    }

    suspend fun stopChroot(context: Context, distroId: String = "debian"): Result<Unit> {
        // Revoke any in-flight boot's flag ownership first: its finally
        // block must not clear the flag from under a subsequent start.
        bootGeneration.incrementAndGet()
        val filesDir = context.getUnifiedFilesDir()
        val rootfsDir = context.getUnifiedRootfsDir(distroId)
        val proot = ExecutionModeManager.isProot(context)

        val stopScript = if (proot) {
            ProotScriptBuilder.buildProotStopScript(filesDir, rootfsDir)
        } else {
            ChrootScriptBuilder.buildStopScript(filesDir, context.applicationInfo.nativeLibraryDir, rootfsDir)
        }

        _logFlow.tryEmit(if (proot) "INFO: stopping proot session..." else "INFO: stopping rootful chroot session...")
        NativeBridge.stopRecording()
        val result = if (proot) {
            executeDirectCommand(
                command = stopScript,
                timeoutMinutes = 10,
                operation = "stopChroot"
            )
        } else {
            executeRootCommand(
                command = stopScript,
                timeoutMinutes = 10,
                operation = "stopChroot"
            )
        }
        isBootingOrRunning.set(false)
        if (result.isSuccess) {
            NativeBridge.markSessionInactive(context)
        }
        return result
    }

    suspend fun restartChroot(context: Context, distroId: String): Result<Unit> {
        val proot = ExecutionModeManager.isProot(context)
        _logFlow.tryEmit(if (proot) "INFO: restarting rootless (proot) session..." else "INFO: restarting rootful chroot session...")
        val stop = stopChroot(context, distroId)
        if (stop.isFailure && !proot) {
            return Result.failure(stop.exceptionOrNull() ?: IllegalStateException("failed to stop before restart"))
        }
        if (stop.isFailure) {
            // Proot has no mounts/locks to release; a failed stop (e.g.
            // nothing running yet) must not block the restart.
            _logFlow.tryEmit("WARN: proot stop reported failure (${stop.exceptionOrNull()?.message}); continuing restart anyway")
        }
        return startChroot(context, distroId, context.resources.displayMetrics.density)
    }

    suspend fun executeRootCommand(
        command: String,
        timeoutMinutes: Long,
        operation: String
    ): Result<Unit> {
        return rootCommandMutex.withLock {
            Log.i(TAG, "Root command started: op=$operation timeout=${timeoutMinutes}m")
            val result = RootCommandRunner.execute(
                command = command,
                timeout = timeoutMinutes,
                timeUnit = TimeUnit.MINUTES,
                onStdout = { line ->
                    Log.i(TAG, "Root stdout: $line")
                    _logFlow.tryEmit(line)
                },
                onStderr = { line ->
                    Log.e(TAG, "Root stderr: $line")
                    _logFlow.tryEmit("ERROR: $line")
                }
            )

            if (result.isFailure) {
                val error = result.exceptionOrNull()
                val message = error?.message ?: "$operation failed"
                if (error is TimeoutException || message.contains("exit code -1")) {
                    _logFlow.tryEmit("ERROR: $operation timed out after ${timeoutMinutes}m")
                } else {
                    _logFlow.tryEmit("CRITICAL ERROR: $message")
                }
            }

            Log.i(TAG, "Command execution finished: op=$operation success=${result.isSuccess}")
            result.mapCatching { Unit }.recoverCatching { error ->
                throw IllegalStateException(error.message ?: "$operation failed", error)
            }
        }
    }
    /**
     * Dispatches [command] to the root (`su`) or rootless (`sh` direct)
     * runner depending on the active [ExecutionModeManager] mode.
     */
    suspend fun dispatchCommand(
        context: Context,
        command: String,
        timeoutMinutes: Long,
        operation: String
    ): Result<Unit> {
        return if (ExecutionModeManager.isProot(context)) {
            executeDirectCommand(
                command = command,
                timeoutMinutes = timeoutMinutes,
                operation = operation
            )
        } else {
            executeRootCommand(
                command = command,
                timeoutMinutes = timeoutMinutes,
                operation = operation
            )
        }
    }

    suspend fun executeDirectCommand(
        command: String,
        timeoutMinutes: Long,
        operation: String
    ): Result<Unit> {
        return directCommandMutex.withLock {
            Log.i(TAG, "Direct command started: op=$operation timeout=${timeoutMinutes}m")
            val result = RootCommandRunner.executeDirect(
                command = command,
                timeout = timeoutMinutes,
                timeUnit = TimeUnit.MINUTES,
                onStdout = { line ->
                    Log.i(TAG, "Direct stdout: $line")
                    _logFlow.tryEmit(line)
                },
                onStderr = { line ->
                    Log.e(TAG, "Direct stderr: $line")
                    _logFlow.tryEmit("ERROR: $line")
                }
            )

            if (result.isFailure) {
                val error = result.exceptionOrNull()
                val message = error?.message ?: "$operation failed"
                if (error is TimeoutException || message.contains("exit code -1")) {
                    _logFlow.tryEmit("ERROR: $operation timed out after ${timeoutMinutes}m")
                } else {
                    _logFlow.tryEmit("CRITICAL ERROR: $message")
                }
            }

            Log.i(TAG, "Direct command execution finished: op=$operation success=${result.isSuccess}")
            result.mapCatching { Unit }.recoverCatching { error ->
                throw IllegalStateException(error.message ?: "$operation failed", error)
            }
        }
    }

    private fun deployInternalBusybox(context: Context, filesDir: String) {
        // Preferred: libbusybox.so packaged in jniLibs and extracted
        // by the installer into nativeLibraryDir (exec-allowed).
        // The filesDir copy below is only the legacy fallback.
        val native = File(context.applicationInfo.nativeLibraryDir, "libbusybox.so")
        if (native.isFile && native.canExecute()) {
            Log.i(TAG, "Busybox resolved from nativeLibraryDir: ${native.absolutePath}")
            return
        }
        val binDir = File(filesDir, "bin")
        if (!binDir.exists()) binDir.mkdirs()
        val busyboxTarget = File(binDir, "busybox")
        try {
            context.assets.open("bin/busybox").use { input ->
                busyboxTarget.outputStream().use { output ->
                    input.copyTo(output)
                }
            }
            busyboxTarget.setExecutable(true, false)
            Log.i(TAG, "Busybox deployed and executable bit set: ${busyboxTarget.absolutePath}")
        } catch (e: Exception) {
            Log.e(TAG, "Failed to deploy Busybox: ${e.message}")
        }
    }

    private fun deployNativeSetupBinary(context: Context, filesDir: String) {
        val binDir = File(filesDir, "bin")
        if (!binDir.exists()) binDir.mkdirs()
        val target = File(binDir, "winland-setup")
        try {
            context.assets.open("bin/winland-setup").use { input ->
                target.outputStream().use { output ->
                    input.copyTo(output)
                }
            }
            target.setExecutable(true, false)
            Log.i(TAG, "Native setup binary deployed: ${target.absolutePath}")
        } catch (e: Exception) {
            Log.e(TAG, "Native setup binary not found in assets; falling back to legacy paths.")
        }
    }
}
