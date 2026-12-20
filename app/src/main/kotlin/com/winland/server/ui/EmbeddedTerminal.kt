package com.winland.server.ui

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.system.Os
import android.os.Build
import android.os.VibrationEffect
import android.os.Vibrator
import android.os.VibratorManager
import android.util.Log
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.inputmethod.InputMethodManager
import com.termux.terminal.TerminalEmulator
import com.termux.terminal.TerminalSession
import com.termux.terminal.TerminalSessionClient
import com.termux.view.TerminalView
import com.termux.view.TerminalViewClient
import com.winland.server.ExecutionModeManager
import com.winland.server.engine.ChrootInstaller
import com.winland.server.engine.ProotManager
import com.winland.server.utils.getUnifiedFilesDir
import com.winland.server.utils.getUnifiedRootfsDir

class EmbeddedTerminal(context: Context) : TerminalSessionClient, TerminalViewClient {
    // Application context only: an Activity context here leaks the whole
    // Activity across rotation via the static session maps + TerminalView.
    private val context: Context = context.applicationContext

    companion object {
        private const val TAG = "EmbeddedTerminal"
        private val sessions = mutableMapOf<String, TerminalSession>()
        private val sessionDistros = mutableMapOf<String, String>()
        private val distroSessionCount = mutableMapOf<String, Int>()
    }

    var terminalView: TerminalView? = null
        private set
    private var currentFontSize = 14
    private var sessionFinishedHandled = false
    private var restartCount = 0
    private val MAX_RESTARTS = 2
    private var scaleAccumulator = 0f
    private var shellPid: Int = -1
    private var terminalDistroId: String = "ubuntu"
    @Volatile
    private var ptmxFixAttempted = false
    var currentLang: String = "en_US.UTF-8"
    var onSessionStateChanged: ((Boolean) -> Unit)? = null
    var onLangChanged: ((String) -> Unit)? = null
    val currentDistroId: String get() = terminalDistroId
    var barCtrlActive: Boolean = false
    var barAltActive: Boolean = false
    /** Session currently attached to the view: disarm-on-attach applies ONLY
     * when this changes (real tab switch). Recompositions re-attach the SAME
     * session — disarming there killed a freshly toggled CTL/ALT every time
     * (toggle arms, then recompose disarms before any key arrives). */
    private var attachedSessionId: String? = null
    var onBarStateChanged: ((sessionId: String, ctrl: Boolean, alt: Boolean) -> Unit)? = null
    /** Set by Compose before createView/update so colors follow the app theme. Null = follow system. */
    var forceDarkTheme: Boolean? = null

    /** Terminal background for the given theme (kept in sync with applyColorScheme). */
    fun backgroundColor(dark: Boolean = resolveDarkTheme()): Int =
        if (dark) 0xFF282C34.toInt() else 0xFFFAFAFC.toInt()

    private fun resolveDarkTheme(): Boolean {
        forceDarkTheme?.let { return it }
        val mask = context.resources.configuration.uiMode and android.content.res.Configuration.UI_MODE_NIGHT_MASK
        return mask == android.content.res.Configuration.UI_MODE_NIGHT_YES
    }

    /** Re-apply palette + view background (e.g. after a theme change). */
    fun refreshTheme(dark: Boolean) {
        forceDarkTheme = dark
        applyColorScheme(dark)
        // Live sessions snapshot the palette at creation (mCurrentColors);
        // push the new defaults into them so text recolors instantly instead
        // of keeping the previous theme (e.g. dark text on dark background).
        for (session in sessions.values) {
            runCatching { session.emulator?.mColors?.reset() }
        }
        terminalView?.setBackgroundColor(backgroundColor(dark))
        terminalView?.invalidate()
    }

    @android.annotation.SuppressLint("ClickableViewAccessibility")
    fun createView(): TerminalView {
        val dark = resolveDarkTheme()
        applyColorScheme(dark)
        val view = TerminalView(context, null)
        view.setTerminalViewClient(this)
        view.setTextSize(currentFontSize)
        view.keepScreenOn = true
        view.setBackgroundColor(backgroundColor(dark))
        view.isFocusable = true
        view.isFocusableInTouchMode = true
        view.setTypeface(android.graphics.Typeface.MONOSPACE)

        view.setOnTouchListener { v, event ->
            when (event.actionMasked) {
                android.view.MotionEvent.ACTION_DOWN,
                android.view.MotionEvent.ACTION_POINTER_DOWN ->
                    v.parent?.requestDisallowInterceptTouchEvent(true)
                android.view.MotionEvent.ACTION_UP,
                android.view.MotionEvent.ACTION_POINTER_UP,
                android.view.MotionEvent.ACTION_CANCEL ->
                    v.parent?.requestDisallowInterceptTouchEvent(false)
            }
            false
        }

        terminalView = view
        return view
    }

    private fun applyColorScheme(dark: Boolean = resolveDarkTheme()) {
        val props = java.util.Properties()
        if (dark) {
            props["foreground"] = "#ABB2BF"
            props["background"] = "#282C34"
            props["cursor"] = "#528BFF"
            props["color0"] = "#282C34"
            props["color1"] = "#E06C75"
            props["color2"] = "#98C379"
            props["color3"] = "#E5C07B"
            props["color4"] = "#61AFEF"
            props["color5"] = "#C678DD"
            props["color6"] = "#56B6C2"
            props["color7"] = "#ABB2BF"
            props["color8"] = "#5C6370"
            props["color9"] = "#E06C75"
            props["color10"] = "#98C379"
            props["color11"] = "#E5C07B"
            props["color12"] = "#61AFEF"
            props["color13"] = "#C678DD"
            props["color14"] = "#56B6C2"
            props["color15"] = "#FFFFFF"
        } else {
            props["foreground"] = "#24272E"
            props["background"] = "#FAFAFC"
            props["cursor"] = "#2F5DA8"
            props["color0"] = "#2B2E36"
            props["color1"] = "#C03535"
            props["color2"] = "#2E7D32"
            props["color3"] = "#9A6B1A"
            props["color4"] = "#2F5DA8"
            props["color5"] = "#8A3FA0"
            props["color6"] = "#1E7E8C"
            props["color7"] = "#5A5E66"
            props["color8"] = "#8A8E96"
            props["color9"] = "#D84848"
            props["color10"] = "#43A047"
            props["color11"] = "#B98A1E"
            props["color12"] = "#4A86D4"
            props["color13"] = "#A35AB5"
            props["color14"] = "#35A3B5"
            props["color15"] = "#24272E"
        }
        com.termux.terminal.TerminalColors.COLOR_SCHEME.updateWith(props)
    }

    private fun getSession(sessionId: String): TerminalSession? = sessions[sessionId]

    /**
     * Make sudo's own files present correctly inside the guest: real
     * modes plus PRoot/tawcroot fakeown sidecars (.proot-meta-file.* =
     * "<mode>\n0\n0\n"). Host-side mirror of the engine's
     * guest_sudo sync (which runs on desktop launches); idempotent.
     * Also strips any sudoers_audit plugin line from sudo.conf, whose
     * audit initialization cannot work under proot/tawcroot.
     */
    private fun healSudoMeta(rootfsDir: String) {
        val root = java.io.File(rootfsDir)
        fun step(block: () -> Unit) {
            runCatching(block)
        }
        fun metaFor(rel: String, modeOctal: String) {
            val target = java.io.File(root, rel)
            // A sidecar must never get a sidecar of its own (meta-of-meta
            // layers accumulated one per launch; see guest_sudo.rs).
            if (target.name.startsWith(".proot-meta-file.")) return
            val parent = target.parentFile ?: return
            if (!parent.isDirectory) return
            val meta = java.io.File(parent, ".proot-meta-file.${target.name}.meta")
            val desired = "$modeOctal\n0\n0\n"
            if (!meta.isFile || meta.readText() != desired) {
                meta.writeText(desired)
            }
        }
        fun chmod(path: java.io.File, mode: Int) {
            runCatching { Os.chmod(path.absolutePath, mode) }
        }
        step {
            java.io.File(root, "etc/sudoers").takeIf { it.isFile }?.let {
                chmod(it, 288) // 0440
                metaFor("etc/sudoers", "440")
            }
        }
        step {
            val sudoersD = java.io.File(root, "etc/sudoers.d")
            if (sudoersD.isDirectory) {
                // 0550 has no owner-write: open the dir to write sidecars, relock after.
                chmod(sudoersD, 493) // 0755
                try {
                    metaFor("etc/sudoers.d", "550")
                    sudoersD.listFiles()?.forEach { f ->
                        step {
                            when {
                                f.name.startsWith(".proot-meta-file..proot-meta-file.") -> f.delete()
                                f.name.startsWith(".proot-meta-file.") -> Unit
                                f.isFile && !java.nio.file.Files.isSymbolicLink(f.toPath()) -> {
                                    chmod(f, 288) // 0440
                                    metaFor("etc/sudoers.d/${f.name}", "440")
                                }
                            }
                        }
                    }
                } finally {
                    chmod(sudoersD, 360) // 0550
                }
            }
        }
        step {
            val sudoBin = java.io.File(root, "usr/bin/sudo")
            if (sudoBin.exists()) {
                chmod(sudoBin, 2541) // 04755 (follows the alternatives symlink)
                metaFor("usr/bin/sudo", "4755")
                val canon = sudoBin.canonicalFile
                val rootCanon = root.canonicalFile
                if (canon.path.startsWith(rootCanon.path + "/")) {
                    metaFor(canon.path.removePrefix(rootCanon.path + "/"), "4755")
                }
            }
        }
        step {
            val conf = java.io.File(root, "etc/sudo.conf")
            // Guests whose image lost sudo.conf during extraction get a
            // minimal one naming only the policy/I/O plugins (mirrors
            // MINIMAL_SUDO_CONF in guest_sudo.rs).
            if (!conf.isFile && java.io.File(root, "etc/sudoers").isFile) {
                conf.writeText(
                    "# Winland: the sudoers audit plugin cannot initialize under\n" +
                        "# proot/chroot (no audit netlink), so load only the policy and\n" +
                        "# I/O plugins.\n" +
                        "Plugin sudoers_policy sudoers.so\n" +
                        "Plugin sudoers_io sudoers.so\n"
                )
                chmod(conf, 420) // 0644
            }
            if (conf.isFile) {
                metaFor("etc/sudo.conf", "644")
                val txt = conf.readText()
                if (txt.contains("sudoers_audit")) {
                    conf.writeText(
                        txt.lines().filter { !it.contains("sudoers_audit") }.joinToString("\n") + "\n"
                    )
                }
            }
        }
        step {
            // Login shells source /etc/profile as the terminal user; a
            // 0600 sidecar (sed leftovers) makes it unreadable
            // ("bash: /etc/profile: Permission denied", default prompt,
            // profile.d never runs). Force world-readable + sidecar.
            listOf("etc/profile", "etc/bash.bashrc").forEach { rel ->
                val f = java.io.File(root, rel)
                if (f.isFile) {
                    chmod(f, 420) // 0644
                    metaFor(rel, "644")
                }
            }
            // Home dotfiles get the real mode only (their fakeown owner
            // is the guest user, not root).
            listOf("home/winland/.bashrc", "home/desktop/.bashrc").forEach { rel ->
                val f = java.io.File(root, rel)
                if (f.isFile) chmod(f, 420) // 0644
            }
            // Prompt hostname: a literal "localhost" reads unfinished;
            // use \h (the real hostname) wherever a file hardcodes it.
            listOf(
                "etc/profile.d/99-winland-prompt.sh",
                "home/winland/.bashrc",
                "home/desktop/.bashrc"
            ).forEach { rel ->
                val f = java.io.File(root, rel)
                if (f.isFile) {
                    val txt = f.readText()
                    if (txt.contains("@localhost:")) {
                        f.writeText(txt.replace("@localhost:", "@\\h:"))
                    }
                }
            }
            // im-config's initializer logs via systemd-cat, which fails
            // in proot ("Failed to create stream fd" x3 at every login)
            // for debug lines only — remove the profile.d entry.
            runCatching {
                java.io.File(root, "etc/profile.d/im-config_wayland.sh").delete()
                java.io.File(root, "etc/profile.d/.proot-meta-file.im-config_wayland.sh.meta").delete()
            }
        }
        step {
            // sudo resolves the host nodename (inherited under proot) and
            // warns when /etc/hosts has no row for it (Ubuntu image ships
            // an empty hosts file).
            val hosts = java.io.File(root, "etc/hosts")
            if (!hosts.isFile) hosts.writeText("127.0.0.1 localhost\n")
            val hostname = runCatching { Os.uname().nodename }.getOrDefault("")
            val txt = hosts.readText()
            val tokens = txt.split(Regex("\\s+")).toHashSet()
            var out = txt
            fun appendLine(line: String) {
                if (out.isNotEmpty() && !out.endsWith("\n")) out += "\n"
                out += line + "\n"
            }
            if ("localhost" !in tokens) appendLine("127.0.0.1 localhost")
            if (hostname.isNotBlank() && hostname !in tokens) appendLine("127.0.1.1 $hostname")
            if (out != txt) hosts.writeText(out)
        }
    }

    fun startSession(sessionId: String, distroId: String) {
        terminalDistroId = distroId
        val tv = terminalView ?: return

        val existing = sessions[sessionId]
        if (existing != null && existing.isRunning()) {
            sessionFinishedHandled = false
            existing.updateTerminalSessionClient(this)
            tv.attachSession(existing)
            tv.requestFocus()
            onSessionStateChanged?.invoke(true)
            return
        }

        ensurePtmxAccess()

        val physicalFilesDir = context.filesDir.absolutePath
        val unifiedFilesDir = context.getUnifiedFilesDir()
        val rootfsDir = context.getUnifiedRootfsDir(distroId)
        healSudoMeta(rootfsDir)
        val status = ChrootInstaller.getChrootStatus(context, distroId)
        val prootMode = ExecutionModeManager.isProot(context)
        val prootReady = prootMode && status.ready && ProotManager.isAvailable(context)

        val shellBinary = if (prootMode) findShBinary() else findShellBinary()
        val isSu = shellBinary.endsWith("/su")

        val args: Array<String>
        val cwd: String

        if (prootReady) {
            runCatching {
                ProotManager.prepareGuestDirs(rootfsDir, unifiedFilesDir, "$unifiedFilesDir/tmp")
            }
            val prootScriptFile = java.io.File(physicalFilesDir, "proot-dashboard_${distroId}_${sessionId}.sh")
            prootScriptFile.writeText(buildProotCommand(rootfsDir, unifiedFilesDir, distroId, context.applicationInfo.nativeLibraryDir, ProotManager.noSeccomp(context)))
            prootScriptFile.setExecutable(true, false)
            cwd = "/"
            // argv must include the interpreter: sh <script>. Passing only
            // the script path runs an interactive host shell instead.
            args = arrayOf(shellBinary, prootScriptFile.absolutePath)
        } else if (status.ready && isSu) {
            val chrootScriptFile = java.io.File(physicalFilesDir, "chroot-dashboard_${distroId}_${sessionId}.sh")
            val chrootCommand = when (distroId) {
                "kali" -> buildChrootCommandKali(rootfsDir, unifiedFilesDir, context.applicationInfo.nativeLibraryDir)
                else -> buildChrootCommandGeneric(rootfsDir, unifiedFilesDir, context.applicationInfo.nativeLibraryDir)
            }
            chrootScriptFile.writeText(chrootCommand)
            chrootScriptFile.setExecutable(true, false)
            cwd = "/"
            args = arrayOf("su", "-c", "sh ${chrootScriptFile.absolutePath}")
        } else if (isSu) {
            cwd = "/"
            args = arrayOf("su")
        } else {
            cwd = unifiedFilesDir
            args = arrayOf("sh")
        }

        val env = arrayOf(
            "TERM=xterm-256color",
            "HOME=/home/winland",
            "USER=winland",
            "LOGNAME=winland",
            "COLORTERM=truecolor",
            "LANG=$currentLang"
        )

        try {
            val session = TerminalSession(shellBinary, cwd, args, env, null, this)
            sessions[sessionId] = session
            sessionDistros[sessionId] = distroId

            sessionFinishedHandled = false
            tv.attachSession(session)
            tv.requestFocus()
            onSessionStateChanged?.invoke(true)

            tv.postDelayed({
                val imm = context.getSystemService(Context.INPUT_METHOD_SERVICE) as InputMethodManager
                imm.showSoftInput(tv, InputMethodManager.SHOW_IMPLICIT)
            }, 500)
        } catch (e: Exception) {
            Log.e(TAG, "Failed to create terminal session", e)
        }
    }

    fun attachSession(view: TerminalView, sessionId: String, distroId: String) {
        terminalDistroId = distroId
        // Tab switch: modifiers armed for the previous tab must not leak
        // into this one (readControlKey is global to the bridge). Same-tab
        // re-attach (every recomposition) must NOT disarm, or a CTL toggle
        // dies before the next key arrives.
        val switched = attachedSessionId != null && attachedSessionId != sessionId
        attachedSessionId = sessionId
        if (switched) {
            var disarmed = false
            if (barCtrlActive) {
                barCtrlActive = false
                disarmed = true
            }
            if (barAltActive) {
                barAltActive = false
                disarmed = true
            }
            if (disarmed) onBarStateChanged?.invoke(sessionId, false, false)
        }
        var session = sessions[sessionId]
        if (session == null || !session.isRunning()) {
            startSession(sessionId, distroId)
            session = sessions[sessionId]
        }
        session?.let {
            it.updateTerminalSessionClient(this)
            view.attachSession(it)
            view.onScreenUpdated()
            view.requestFocus()
            onSessionStateChanged?.invoke(true)
        }
    }

    fun finishSession(sessionId: String) {
        val session = sessions.remove(sessionId)
        session?.finishIfRunning()
        if (attachedSessionId == sessionId) attachedSessionId = null
        // A finishing task must release the stuck highlight: no key event
        // will ever arrive to clear it afterwards.
        clearBarModifiers(session)
        val distroId = sessionDistros.remove(sessionId)
        // Delete the per-session boot script (proot/chroot-dashboard_*):
        // sessions accumulate one .sh pair per open otherwise.
        if (distroId != null) {
            val count = ((distroSessionCount[distroId] ?: 1) - 1).coerceAtLeast(0)
            if (count <= 0) distroSessionCount.remove(distroId)
            else distroSessionCount[distroId] = count
            val filesDir = context.filesDir.absolutePath
            java.io.File(filesDir, "proot-dashboard_${distroId}_${sessionId}.sh").delete()
            java.io.File(filesDir, "chroot-dashboard_${distroId}_${sessionId}.sh").delete()
        }
    }

    fun setModifierState(sessionId: String, ctrl: Boolean, alt: Boolean) {
        barCtrlActive = ctrl
        barAltActive = alt
    }

    /** Resolve a live session to its id for bar-state callbacks. */
    private fun sessionIdOf(session: TerminalSession?): String? {
        if (session == null) return null
        return sessions.entries.find { it.value === session }?.key
    }

    /** Notify Compose of a modifier change for the owning tab (never ""). */
    private fun notifyBarState(session: TerminalSession?, ctrl: Boolean, alt: Boolean) {
        val sid = sessionIdOf(session) ?: return
        onBarStateChanged?.invoke(sid, ctrl, alt)
    }

    /** Clear one-shot bar modifiers and notify the owning tab. */
    private fun clearBarModifiers(session: TerminalSession?) {
        var changed = false
        if (barCtrlActive) {
            barCtrlActive = false
            changed = true
        }
        if (barAltActive) {
            barAltActive = false
            changed = true
        }
        if (changed) notifyBarState(session, barCtrlActive, barAltActive)
    }

    private fun ensurePtmxAccess() {
        if (ptmxFixAttempted) return
        ptmxFixAttempted = true
        // Rootless mode cannot chmod /dev/ptmx; the app pty works without it.
        if (ExecutionModeManager.isProot(context)) return
        // Never block the caller (startSession runs on the UI thread via
        // AndroidView factory): su prompts/hangs would ANR.
        Thread({
            try {
                val proc = Runtime.getRuntime().exec(arrayOf("su", "-c", "chmod 666 /dev/ptmx && chmod 666 /dev/pts/ptmx 2>/dev/null; ls -laZ /dev/ptmx"))
                val code = proc.waitFor()
                val out = proc.inputStream.bufferedReader().readText().trim()
                val err = proc.errorStream.bufferedReader().readText().trim()
                Log.i(TAG, "/dev/ptmx fix: exit=$code, out=[$out], err=[$err]")
            } catch (e: Exception) {
                Log.w(TAG, "EnsurePtmxAccess failed", e)
            }
        }, "ptmx-fix").apply { isDaemon = true }.start()
    }

    fun destroy() {
        sessions.values.forEach { it.finishIfRunning() }
        sessions.clear()
        sessionDistros.clear()
        distroSessionCount.clear()
        terminalView = null
    }

    fun setLang(lang: String) {
        currentLang = lang
        onLangChanged?.invoke(lang)
        restartSession()
    }

    fun restartSession() {
        restartSession(terminalDistroId, terminalDistroId)
    }

    /** Restart a single session (by id); other tabs/distros are untouched. */
    fun restartSession(sessionId: String, distroId: String) {
        // Keep sessionFinishedHandled raised until the replacement session
        // is actually started: finishing the old session fires
        // onSessionFinished asynchronously, and without the guard its
        // auto-restart would resurrect the OLD distro's session (at the
        // stale terminalDistroId) right after the switch.
        sessionFinishedHandled = true
        sessions.remove(sessionId)?.finishIfRunning()
        sessionDistros.remove(sessionId)
        restartCount = 0
        onSessionStateChanged?.invoke(false)
        val tv = terminalView ?: return
        tv.post {
            sessionFinishedHandled = false
            startSession(sessionId, distroId)
        }
    }

    /**
     * Release a session without restarting it: the old process is
     * finished and the auto-restart guard stays raised, so no orphan
     * "default" session is resurrected on the old distro. The next
     * attachSession for this id boots a fresh session for whatever
     * distro the tab now carries (and clears the guard). Used by the
     * Settings Default Distro quick switch.
     */
    fun releaseSession(sessionId: String) {
        sessionFinishedHandled = true
        sessions.remove(sessionId)?.finishIfRunning()
        sessionDistros.remove(sessionId)
        restartCount = 0
        onSessionStateChanged?.invoke(false)
    }

    fun increaseFontSize() {
        val newSize = (currentFontSize + 1).coerceIn(6, 48)
        if (newSize != currentFontSize) {
            currentFontSize = newSize
            terminalView?.setTextSize(currentFontSize)
        }
    }

    fun decreaseFontSize() {
        val newSize = (currentFontSize - 1).coerceIn(6, 48)
        if (newSize != currentFontSize) {
            currentFontSize = newSize
            terminalView?.setTextSize(currentFontSize)
        }
    }

    fun sendSpecialKey(key: String) {
        val tv = terminalView ?: return
        val session = tv.currentSession ?: return
        // Bar keys bypass onKeyUp/onCodePoint, so a one-shot CTRL/ALT would
        // stay highlighted forever: consume it here like a normal keypress.
        if (key != "CTRL" && key != "ALT") {
            clearBarModifiers(session)
        }
        when (key) {
            "ESC" -> session.write(byteArrayOf(27), 0, 1)
            "TAB" -> session.write(byteArrayOf(9), 0, 1)
            "CTRL" -> {}
            "ALT" -> {}
            "HOME" -> session.write("\u001b[H".toByteArray(), 0, 3)
            "END" -> session.write("\u001b[F".toByteArray(), 0, 3)
            "PGUP" -> session.write("\u001b[5~".toByteArray(), 0, 4)
            "PGDN" -> session.write("\u001b[6~".toByteArray(), 0, 4)
            "UP" -> session.write("\u001b[A".toByteArray(), 0, 3)
            "DOWN" -> session.write("\u001b[B".toByteArray(), 0, 3)
            "LEFT" -> session.write("\u001b[D".toByteArray(), 0, 3)
            "RIGHT" -> session.write("\u001b[C".toByteArray(), 0, 3)
            "DEL" -> session.write("\u001b[3~".toByteArray(), 0, 4)
            "/" -> session.write("/".toByteArray(), 0, 1)
            "-" -> session.write("-".toByteArray(), 0, 1)
            "|" -> session.write("|".toByteArray(), 0, 1)
            "~" -> session.write("~".toByteArray(), 0, 1)
            else -> {
                if (key.startsWith("CTRL+") && key.length == 6) {
                    val ch = key[5]
                    val code = (ch.uppercaseChar().code - 64).toByte()
                    session.write(byteArrayOf(code), 0, 1)
                }
            }
        }
    }

    private fun startFallbackSession() {
        val tv = terminalView ?: return
        val shellBinary = findShellBinary()
        val isSu = shellBinary.endsWith("/su")
        val env = arrayOf(
            "TERM=xterm-256color",
            "HOME=/root",
            "COLORTERM=truecolor",
            "LANG=$currentLang"
        )
        val args = if (isSu) arrayOf<String>() else arrayOf<String>()
        try {
            val session = TerminalSession(shellBinary, "/", args, env, null, this)
            val id = "fallback_${System.currentTimeMillis()}"
            sessions[id] = session
            tv.attachSession(session)
            tv.requestFocus()
        } catch (e: Exception) {
            Log.e(TAG, "Failed to create fallback session", e)
        }
    }

    private fun findSuBinary(): String? {
        val candidates = listOf(
            "/sbin/su",
            "/system/bin/su",
            "/system/xbin/su",
            "/su/bin/su",
            "/magisk/.core/bin/su",
            "/data/adb/su/bin/su"
        )
        for (path in candidates) {
            if (java.io.File(path).exists()) return path
        }
        return null
    }

    private fun findShellBinary(): String {
        val su = findSuBinary()
        if (su != null) return su
        val shCandidates = listOf("/system/bin/sh", "/bin/sh")
        for (path in shCandidates) {
            if (java.io.File(path).exists()) return path
        }
        return "/system/bin/sh"
    }

    private fun findShBinary(): String {
        val shCandidates = listOf("/system/bin/sh", "/bin/sh")
        for (path in shCandidates) {
            if (java.io.File(path).exists()) return path
        }
        return "/system/bin/sh"
    }

    private fun buildProotCommand(rootfsDir: String, filesDir: String, distroId: String, nativeLibDir: String, noSeccomp: Boolean = true): String {
        val tmpDir = "$filesDir/tmp"
        return """#!/system/bin/sh
ROOTFS_DIR="$rootfsDir"
TMP_DIR="$tmpDir"
FILES_DIR="$filesDir"
EXT_STORAGE=/storage/emulated/0
NATIVE_LIB_DIR="$nativeLibDir"
PROOT_BIN="${'$'}NATIVE_LIB_DIR/libproot.so"
[ ! -x "${'$'}PROOT_BIN" ] && PROOT_BIN="${'$'}FILES_DIR/bin/proot"
PROOT_LOADER_CANDIDATE="${'$'}NATIVE_LIB_DIR/libproot-loader.so"
[ ! -f "${'$'}PROOT_LOADER_CANDIDATE" ] && PROOT_LOADER_CANDIDATE="${'$'}FILES_DIR/bin/proot-loader"

export PROOT_TMP_DIR="${'$'}TMP_DIR/proot-tmp"
mkdir -p "${'$'}PROOT_TMP_DIR" 2>/dev/null || true
[ -f "${'$'}PROOT_LOADER_CANDIDATE" ] && export PROOT_LOADER="${'$'}PROOT_LOADER_CANDIDATE"
[ -f "${'$'}FILES_DIR/bin/proot-loader32" ] && export PROOT_LOADER_32="${'$'}FILES_DIR/bin/proot-loader32"
export PROOT_NO_SECCOMP=${if (noSeccomp) "1" else "0"}

[ ! -d "${'$'}ROOTFS_DIR" ] && { echo "ERROR: rootfs missing: ${'$'}ROOTFS_DIR" >&2; sleep 5; exit 1; }
[ ! -x "${'$'}PROOT_BIN" ] && { echo "ERROR: proot binary missing or not executable: ${'$'}PROOT_BIN" >&2; sleep 5; exit 1; }

mkdir -p "${'$'}ROOTFS_DIR/proc" "${'$'}ROOTFS_DIR/sys" "${'$'}ROOTFS_DIR/dev" "${'$'}ROOTFS_DIR/dev/pts" "${'$'}ROOTFS_DIR/tmp" "${'$'}ROOTFS_DIR/dev/shm" "${'$'}ROOTFS_DIR/sys/.empty" "${'$'}ROOTFS_DIR/external_storage" 2>/dev/null || true
mkdir -p "${'$'}TMP_DIR" "${'$'}ROOTFS_DIR${'$'}FILES_DIR/tmp" 2>/dev/null || true
mkdir -p "${'$'}TMP_DIR/dev/shm" 2>/dev/null || true
chmod 1777 "${'$'}TMP_DIR/dev/shm" 2>/dev/null || true

export HOME=/home/winland
export USER=winland
export LOGNAME=winland
export PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
export TERM=xterm-256color
export COLORTERM=truecolor
export LANG=$currentLang
export XDG_RUNTIME_DIR=${'$'}FILES_DIR/tmp
export WAYLAND_DISPLAY=wayland-0
export PULSE_SERVER=unix:/tmp/pulse-runtime/native
exec "${'$'}PROOT_BIN" -0 -r "${'$'}ROOTFS_DIR" -w /home/winland --link2symlink \
    -b /proc -b /sys -b /dev -b /dev/pts \
    -b "${'$'}TMP_DIR/dev/shm:/dev/shm" \
    -b "${'$'}ROOTFS_DIR/sys/.empty:/sys/fs/selinux" \
    -b /proc/self/fd:/dev/fd -b /proc/self/fd/0:/dev/stdin -b /proc/self/fd/1:/dev/stdout -b /proc/self/fd/2:/dev/stderr \
    -b /dev/null:/dev/null -b /dev/zero:/dev/zero -b /dev/urandom:/dev/random -b /dev/urandom:/dev/urandom \
    -b "${'$'}TMP_DIR:/tmp" \
    -b "${'$'}EXT_STORAGE:/external_storage" \
    /bin/sh -c 'if command -v runuser >/dev/null 2>&1; then exec runuser -u winland -- /bin/bash --login; elif [ -x /bin/su ]; then exec su - winland; else exec /bin/bash --login; fi'
"""
    }

    private fun buildChrootCommandGeneric(rootfsDir: String, filesDir: String, nativeLibDir: String): String {
        val tmpDir = "$filesDir/tmp"
        return """#!/bin/sh
ROOTFS_DIR="$rootfsDir"
TMP_DIR="$tmpDir"
FILES_DIR="$filesDir"
EXT_STORAGE=/storage/emulated/0
NATIVE_LIB_DIR="$nativeLibDir"
BB="${'$'}NATIVE_LIB_DIR/libbusybox.so"
[ ! -x "${'$'}BB" ] && BB="${'$'}FILES_DIR/bin/busybox"
[ ! -x "${'$'}BB" ] && BB="$(command -v busybox || echo busybox)"
bb() { (exec -a busybox "${'$'}BB" "${'$'}@"); }

unmount_safe() {
    bb umount "${'$'}1" 2>/dev/null || bb umount -l "${'$'}1" 2>/dev/null || true
}

[ ! -d "${'$'}ROOTFS_DIR" ] && exec /system/bin/sh

mkdir -p "${'$'}ROOTFS_DIR/proc" "${'$'}ROOTFS_DIR/sys" "${'$'}ROOTFS_DIR/dev" "${'$'}ROOTFS_DIR/dev/pts" "${'$'}ROOTFS_DIR/tmp" "${'$'}ROOTFS_DIR/dev/shm" "${'$'}ROOTFS_DIR/external_storage" 2>/dev/null
mkdir -p "${'$'}TMP_DIR" 2>/dev/null

bb mount -o remount,dev,suid /data 2>/dev/null || true

unmount_safe "${'$'}ROOTFS_DIR/dev/shm"
unmount_safe "${'$'}ROOTFS_DIR/external_storage"
unmount_safe "${'$'}ROOTFS_DIR/tmp"
unmount_safe "${'$'}ROOTFS_DIR/dev/pts"
unmount_safe "${'$'}ROOTFS_DIR/dev"
unmount_safe "${'$'}ROOTFS_DIR/proc"
unmount_safe "${'$'}ROOTFS_DIR/sys"

bb mount -t proc proc "${'$'}ROOTFS_DIR/proc" 2>/dev/null || true
bb mount -t sysfs sys "${'$'}ROOTFS_DIR/sys" 2>/dev/null || true
bb mount -o bind /dev "${'$'}ROOTFS_DIR/dev" 2>/dev/null || true
bb mount -o bind /dev/pts "${'$'}ROOTFS_DIR/dev/pts" 2>/dev/null || true
bb mount -o bind "${'$'}EXT_STORAGE" "${'$'}ROOTFS_DIR/external_storage" 2>/dev/null || true
bb mount -t tmpfs -o nosuid,nodev tmpfs "${'$'}ROOTFS_DIR/dev/shm" 2>/dev/null || true
bb mount -o bind "${'$'}TMP_DIR" "${'$'}ROOTFS_DIR/tmp" 2>/dev/null || true
bb mount -o bind "${'$'}TMP_DIR" "${'$'}ROOTFS_DIR${'$'}FILES_DIR/tmp" 2>/dev/null || true

chmod 1777 "${'$'}ROOTFS_DIR/tmp" 2>/dev/null || true
chmod 1777 "${'$'}TMP_DIR" 2>/dev/null || true
chmod 1777 "${'$'}ROOTFS_DIR/dev/shm" 2>/dev/null || true

SOCK="${'$'}TMP_DIR/wayland-0"
LOGF="${'$'}TMP_DIR/winland-socket-fix.log"
if [ -S "${'$'}SOCK" ]; then
  echo "[fix] Found socket: ${'$'}SOCK" >> "${'$'}LOGF"
  chmod 777 "${'$'}SOCK" 2>>"${'$'}LOGF" || echo "[fix] chmod failed: $?" >> "${'$'}LOGF"
  ls -lZ "${'$'}SOCK" >> "${'$'}LOGF"
else
  echo "[fix] Socket not found: ${'$'}SOCK" >> "${'$'}LOGF"
fi

export HOME=/home/winland
export USER=winland
export LOGNAME=winland
export PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
export TERM=xterm-256color
export COLORTERM=truecolor
export LANG=$currentLang
export XDG_RUNTIME_DIR=${'$'}FILES_DIR/tmp
export WAYLAND_DISPLAY=wayland-0
if [ -f "${'$'}ROOTFS_DIR/bin/bash" ]; then
    exec -a busybox "${'$'}BB" chroot "${'$'}ROOTFS_DIR" /bin/sh -c 'if command -v runuser >/dev/null 2>&1; then exec runuser -u winland -- /bin/bash --login; elif [ -x /bin/su ]; then exec su - winland; else exec /bin/bash --login; fi'
elif [ -f "${'$'}ROOTFS_DIR/bin/sh" ]; then
    exec -a busybox "${'$'}BB" chroot "${'$'}ROOTFS_DIR" /bin/sh -c 'if command -v runuser >/dev/null 2>&1; then exec runuser -u winland -- /bin/sh -l; elif [ -x /bin/su ]; then exec su - winland; else exec /bin/sh -l; fi'
else
    echo "[!] Chroot failed: no shell found in ${'$'}ROOTFS_DIR"
    echo "[!] Falling back to Android root shell"
    exec /system/bin/sh
fi
"""
    }

    private fun buildChrootCommandKali(rootfsDir: String, filesDir: String, nativeLibDir: String): String {
        val tmpDir = "$filesDir/tmp"
        return """#!/bin/sh
ROOTFS_DIR="$rootfsDir"
TMP_DIR="$tmpDir"
FILES_DIR="$filesDir"
EXT_STORAGE=/storage/emulated/0
NATIVE_LIB_DIR="$nativeLibDir"
BB="${'$'}NATIVE_LIB_DIR/libbusybox.so"
[ ! -x "${'$'}BB" ] && BB="${'$'}FILES_DIR/bin/busybox"
[ ! -x "${'$'}BB" ] && BB="$(command -v busybox || echo busybox)"
bb() { (exec -a busybox "${'$'}BB" "${'$'}@"); }

unmount_safe() {
    bb umount "${'$'}1" 2>/dev/null || bb umount -l "${'$'}1" 2>/dev/null || true
}

[ ! -d "${'$'}ROOTFS_DIR" ] && exec /system/bin/sh

mkdir -p "${'$'}ROOTFS_DIR/proc" "${'$'}ROOTFS_DIR/sys" "${'$'}ROOTFS_DIR/dev" "${'$'}ROOTFS_DIR/dev/pts" "${'$'}ROOTFS_DIR/tmp" "${'$'}ROOTFS_DIR/dev/shm" "${'$'}ROOTFS_DIR/external_storage" 2>/dev/null
mkdir -p "${'$'}TMP_DIR" 2>/dev/null

bb mount -o remount,dev,suid /data 2>/dev/null || true

unmount_safe "${'$'}ROOTFS_DIR/dev/shm"
unmount_safe "${'$'}ROOTFS_DIR/external_storage"
unmount_safe "${'$'}ROOTFS_DIR/tmp"
unmount_safe "${'$'}ROOTFS_DIR/dev/pts"
unmount_safe "${'$'}ROOTFS_DIR/dev"
unmount_safe "${'$'}ROOTFS_DIR/proc"
unmount_safe "${'$'}ROOTFS_DIR/sys"

bb mount -t proc proc "${'$'}ROOTFS_DIR/proc" 2>/dev/null || true
bb mount -t sysfs sys "${'$'}ROOTFS_DIR/sys" 2>/dev/null || true
bb mount -o bind /dev "${'$'}ROOTFS_DIR/dev" 2>/dev/null || true
bb mount -o bind /dev/pts "${'$'}ROOTFS_DIR/dev/pts" 2>/dev/null || true
bb mount -o bind "${'$'}EXT_STORAGE" "${'$'}ROOTFS_DIR/external_storage" 2>/dev/null || true
bb mount -t tmpfs -o nosuid,nodev tmpfs "${'$'}ROOTFS_DIR/dev/shm" 2>/dev/null || true
bb mount -o bind "${'$'}TMP_DIR" "${'$'}ROOTFS_DIR/tmp" 2>/dev/null || true
bb mount -o bind "${'$'}TMP_DIR" "${'$'}ROOTFS_DIR${'$'}FILES_DIR/tmp" 2>/dev/null || true

chmod 1777 "${'$'}ROOTFS_DIR/tmp" 2>/dev/null || true
chmod 1777 "${'$'}TMP_DIR" 2>/dev/null || true
chmod 1777 "${'$'}ROOTFS_DIR/dev/shm" 2>/dev/null || true

SOCK="${'$'}TMP_DIR/wayland-0"
LOGF="${'$'}TMP_DIR/winland-socket-fix.log"
if [ -S "${'$'}SOCK" ]; then
  echo "[fix] Found socket: ${'$'}SOCK" >> "${'$'}LOGF"
  chmod 777 "${'$'}SOCK" 2>>"${'$'}LOGF" || echo "[fix] chmod failed: $?" >> "${'$'}LOGF"
  ls -lZ "${'$'}SOCK" >> "${'$'}LOGF"
else
  echo "[fix] Socket not found: ${'$'}SOCK" >> "${'$'}LOGF"
fi

export HOME=/home/winland
export USER=winland
export LOGNAME=winland
export PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
export TERM=xterm-256color
export COLORTERM=truecolor
export LANG=$currentLang
export XDG_RUNTIME_DIR=${'$'}FILES_DIR/tmp
export WAYLAND_DISPLAY=wayland-0
if [ -f "${'$'}ROOTFS_DIR/bin/bash" ]; then
    exec -a busybox "${'$'}BB" chroot "${'$'}ROOTFS_DIR" /bin/sh -c 'if command -v runuser >/dev/null 2>&1; then exec runuser -u winland -- /bin/bash --login; elif [ -x /bin/su ]; then exec su - winland; else exec /bin/bash --login; fi'
elif [ -f "${'$'}ROOTFS_DIR/bin/sh" ]; then
    exec -a busybox "${'$'}BB" chroot "${'$'}ROOTFS_DIR" /bin/sh -c 'if command -v runuser >/dev/null 2>&1; then exec runuser -u winland -- /bin/sh -l; elif [ -x /bin/su ]; then exec su - winland; else exec /bin/sh -l; fi'
else
    echo "[!] Chroot failed: no shell found in ${'$'}ROOTFS_DIR"
    echo "[!] Falling back to Android root shell"
    exec /system/bin/sh
fi
"""
    }

    var onTitleChanged: ((String) -> Unit)? = null

    // === TerminalSessionClient ===

    override fun onTextChanged(changedSession: TerminalSession) {
        terminalView?.onScreenUpdated()
    }

    override fun onTitleChanged(changedSession: TerminalSession) {
        val title = changedSession.title
        if (!title.isNullOrEmpty()) {
            Log.d(TAG, "Terminal title changed: $title")
            onTitleChanged?.invoke(title)
        }
    }

    override fun onSessionFinished(finishedSession: TerminalSession) {
        val exitCode = finishedSession.exitStatus
        Log.w(TAG, "Session finished with exit code: $exitCode (restart count: $restartCount/$MAX_RESTARTS)")
        onSessionStateChanged?.invoke(false)

        val entry = sessions.entries.firstOrNull { it.value === finishedSession }
        if (entry != null) {
            sessions.remove(entry.key)
            clearBarModifiers(finishedSession)
            val distroId = sessionDistros.remove(entry.key)
            if (distroId != null) {
                val count = ((distroSessionCount[distroId] ?: 1) - 1).coerceAtLeast(0)
                if (count <= 0) distroSessionCount.remove(distroId)
                else distroSessionCount[distroId] = count
            }
        }

        if (sessionFinishedHandled) return

        sessionFinishedHandled = true
        if (restartCount < MAX_RESTARTS) {
            restartCount++
            terminalView?.postDelayed({
                sessionFinishedHandled = false
                startSession("default", terminalDistroId)
            }, 1000)
        } else {
            Log.e(TAG, "Max restarts reached, not restarting")
            terminalView?.postDelayed({
                sessionFinishedHandled = false
                startFallbackSession()
            }, 500)
        }
    }

    override fun onCopyTextToClipboard(session: TerminalSession, text: String) {
        try {
            val clipboard = context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
            clipboard.setPrimaryClip(ClipData.newPlainText("Terminal", text))
        } catch (e: Exception) {
            android.util.Log.w("EmbeddedTerminal", "Clipboard copy denied (not in focus)", e)
        }
    }

    override fun onPasteTextFromClipboard(session: TerminalSession?) {
        try {
            val clipboard = context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
            val clip = clipboard.primaryClip
            if (clip != null && clip.itemCount > 0) {
                val text = clip.getItemAt(0).coerceToText(context).toString()
                val tv = terminalView
                tv?.currentSession?.emulator?.paste(text)
            }
        } catch (e: Exception) {
            android.util.Log.w("EmbeddedTerminal", "Clipboard paste denied (not in focus)", e)
        }
    }

    override fun onBell(session: TerminalSession) {
        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                val vm = context.getSystemService(Context.VIBRATOR_MANAGER_SERVICE) as? VibratorManager
                vm?.defaultVibrator?.vibrate(VibrationEffect.createOneShot(50, VibrationEffect.DEFAULT_AMPLITUDE))
            } else {
                @Suppress("DEPRECATION")
                val v = context.getSystemService(Context.VIBRATOR_SERVICE) as? Vibrator
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                    v?.vibrate(VibrationEffect.createOneShot(50, VibrationEffect.DEFAULT_AMPLITUDE))
                } else {
                    @Suppress("DEPRECATION")
                    v?.vibrate(50)
                }
            }
        } catch (e: Exception) {
            Log.w(TAG, "Bell vibration failed", e)
        }
    }

    override fun onColorsChanged(session: TerminalSession) {
        applyColorScheme()
        terminalView?.invalidate()
    }

    override fun onTerminalCursorStateChange(state: Boolean) {
        Log.d(TAG, "Terminal cursor state changed: visible=$state")
        terminalView?.invalidate()
    }

    override fun setTerminalShellPid(session: TerminalSession, pid: Int) {
        shellPid = pid
        Log.i(TAG, "Terminal shell PID set: $pid")
    }
    override fun getTerminalCursorStyle(): Int = TerminalEmulator.TERMINAL_CURSOR_STYLE_UNDERLINE

    override fun logError(tag: String, message: String) { Log.e(tag, message) }
    override fun logWarn(tag: String, message: String) { Log.w(tag, message) }
    override fun logInfo(tag: String, message: String) { Log.i(tag, message) }
    override fun logDebug(tag: String, message: String) { Log.d(tag, message) }
    override fun logVerbose(tag: String, message: String) { Log.v(tag, message) }
    override fun logStackTraceWithMessage(tag: String, message: String, e: Exception) { Log.e(tag, message, e) }
    override fun logStackTrace(tag: String, e: Exception) { Log.e(tag, "Exception", e) }

    // === TerminalViewClient ===

    override fun onScale(scale: Float): Float {
        scaleAccumulator += (scale - 1f)
        if (scaleAccumulator > 0.3f) {
            scaleAccumulator = 0f
            val newSize = (currentFontSize + 1).coerceIn(6, 48)
            if (newSize != currentFontSize) {
                currentFontSize = newSize
                terminalView?.setTextSize(currentFontSize)
            }
        } else if (scaleAccumulator < -0.3f) {
            scaleAccumulator = 0f
            val newSize = (currentFontSize - 1).coerceIn(6, 48)
            if (newSize != currentFontSize) {
                currentFontSize = newSize
                terminalView?.setTextSize(currentFontSize)
            }
        }
        return scale
    }

    override fun onSingleTapUp(e: MotionEvent) {
        val imm = context.getSystemService(Context.INPUT_METHOD_SERVICE) as InputMethodManager
        imm.showSoftInput(terminalView, InputMethodManager.SHOW_IMPLICIT)
    }

    override fun shouldBackButtonBeMappedToEscape(): Boolean = false
    override fun shouldEnforceCharBasedInput(): Boolean = true
    override fun shouldUseCtrlSpaceWorkaround(): Boolean = false
    override fun isTerminalViewSelected(): Boolean = true
    override fun copyModeChanged(copyMode: Boolean) {
        Log.d(TAG, "Copy mode: $copyMode")
    }

    override fun onKeyDown(keyCode: Int, e: KeyEvent, session: TerminalSession): Boolean {
        if (keyCode == KeyEvent.KEYCODE_ENTER || keyCode == KeyEvent.KEYCODE_DEL) {
            if (barCtrlActive) {
                barCtrlActive = false
                notifyBarState(session, false, barAltActive)
            }
        }
        return false
    }

    override fun onKeyUp(keyCode: Int, e: KeyEvent): Boolean {
        // TEMP-DIAG(CTRL): order race. Remove after diagnosis.
        android.util.Log.d("WinlandCtrl", "onKeyUp key=$keyCode barCtrlWas=$barCtrlActive")
        if (barCtrlActive && keyCode != KeyEvent.KEYCODE_CTRL_LEFT && keyCode != KeyEvent.KEYCODE_CTRL_RIGHT) {
            barCtrlActive = false
            notifyBarState(terminalView?.currentSession, false, barAltActive)
        }
        if (barAltActive && keyCode != KeyEvent.KEYCODE_ALT_LEFT && keyCode != KeyEvent.KEYCODE_ALT_RIGHT) {
            barAltActive = false
            notifyBarState(terminalView?.currentSession, barCtrlActive, false)
        }
        return false
    }

    override fun onLongPress(event: MotionEvent): Boolean {
        return false
    }

    override fun readControlKey(): Boolean = barCtrlActive
    override fun readAltKey(): Boolean = barAltActive
    override fun readShiftKey(): Boolean = false
    override fun readFnKey(): Boolean = false

    override fun onCodePoint(codePoint: Int, ctrlDown: Boolean, session: TerminalSession): Boolean {
        if (ctrlDown && barCtrlActive) {
            barCtrlActive = false
            notifyBarState(session, false, barAltActive)
        }
        if (barAltActive) {
            barAltActive = false
            notifyBarState(session, barCtrlActive, false)
        }
        return false
    }
    override fun onEmulatorSet() {
        terminalView?.post { terminalView?.requestFocus() }
    }
}
