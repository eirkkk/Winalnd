package com.winland.server.engine

import android.Manifest
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.location.LocationManager
import android.net.ConnectivityManager
import android.net.LinkProperties
import android.net.Network
import android.net.NetworkCapabilities
import android.net.wifi.ScanResult
import android.net.wifi.WifiInfo
import android.net.wifi.WifiManager
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.util.Log
import androidx.core.content.ContextCompat

import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.IOException
import java.net.Inet4Address

/**
 * Publishes the device's active-network state into the guest rootfs.
 *
 * Inside the guest (chroot or proot) there is no Android network stack: DNS
 * servers, the default route and WiFi metadata are invisible. Without this,
 * every `apt-get` / browser fails with "Temporary failure resolving ...".
 *
 * Adapted from DroidDeck's `LinuxNetworkLinkComponent`, but rewritten to be a
 * plain lifecycle object (start/stop) instead of a `SessionPart`, so it can be
 * driven from [WinlandService] alongside the other engine managers.
 *
 * Two things are written, both owned by the app and overwritten on every
 * network change:
 *  - `<rootfs>/etc/resolv.conf` — DNS servers taken from the live
 *    [LinkProperties], with public fallbacks.
 *  - `<rootfs>/etc/winland-network.json` — transport, addresses, gateways,
 *    MTU and (when permission allows) WiFi SSID/BSSID/signal for guest UIs.
 */
class NetworkLinkPublisher(
    context: Context,
    private val rootfsDir: File,
) {
    private val appContext = context.applicationContext
    private val connectivity =
        appContext.getSystemService(Context.CONNECTIVITY_SERVICE) as ConnectivityManager
    private val wifiManager =
        appContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager

    private val lock = Any()
    private var callback: ConnectivityManager.NetworkCallback? = null
    private var currentProperties: LinkProperties? = null
    private var currentCapabilities: NetworkCapabilities? = null

    // --- WiFi discovery (DroidDeck parity) ---------------------------------
    // The guest's NetworkManager shim (winland-netmanager) can only show what
    // we publish, and it asks for a fresh scan by touching a request file.
    private val scanHandler = Handler(Looper.getMainLooper())
    private var wifiReceiver: BroadcastReceiver? = null
    private var scanRequestToken = ""
    private var lastScanAt = 0L

    private val scanLoop = object : Runnable {
        override fun run() {
            runCatching {
                // The shim writes a monotonic nanosecond token, not just a touch:
                // compare content so two scans in the same tick still register.
                val token = File(rootfsDir, SCAN_REQUEST_FILE)
                    .takeIf { it.isFile }
                    ?.readText()
                    ?.trim()
                    .orEmpty()
                if (token.isNotEmpty() && token != scanRequestToken) {
                    scanRequestToken = token
                    requestScan()
                }
            }.onFailure { Log.w(TAG, "scan request poll failed", it) }
            if (wifiReceiver != null) scanHandler.postDelayed(this, SCAN_POLL_MS)
        }
    }

    /** Scan results (SSID/BSSID) need location permission and location on. */
    private fun canReadScanResults(): Boolean {
        val fine = appContext.checkSelfPermission(Manifest.permission.ACCESS_FINE_LOCATION)
        val coarse = appContext.checkSelfPermission(Manifest.permission.ACCESS_COARSE_LOCATION)
        if (fine != PackageManager.PERMISSION_GRANTED && coarse != PackageManager.PERMISSION_GRANTED) {
            return false
        }
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.P) return true
        val lm = appContext.getSystemService(Context.LOCATION_SERVICE) as? LocationManager
        return lm?.isLocationEnabled == true
    }

    private fun requestScan() {
        if (!canReadScanResults()) return
        val now = SystemClock.elapsedRealtime()
        if (now - lastScanAt < MIN_SCAN_INTERVAL_MS) return
        lastScanAt = now
        runCatching { wifiManager?.startScan() }
            .onFailure { Log.w(TAG, "startScan failed", it) }
    }

    /** Registers for network callbacks and publishes the current state once. */
    fun start() {
        synchronized(lock) {
            if (callback != null) return
            val cb = object : ConnectivityManager.NetworkCallback() {
                override fun onAvailable(network: Network) = safeRefresh()
                override fun onLinkPropertiesChanged(network: Network, linkProperties: LinkProperties) {
                    currentProperties = linkProperties
                    safeRefresh()
                }
                override fun onCapabilitiesChanged(network: Network, caps: NetworkCapabilities) {
                    currentCapabilities = caps
                    safeRefresh()
                }

                override fun onLost(network: Network) = safeRefresh()
            }
            callback = cb
            runCatching { connectivity.registerDefaultNetworkCallback(cb) }
                .onFailure {
                    // SecurityException when ACCESS_NETWORK_STATE is missing, or
                    // TooManyRequestsException if another callback was leaked.
                    Log.w(TAG, "registerDefaultNetworkCallback failed; network state will not be published", it)
                }
        }
        runCatching {
            val receiver = object : BroadcastReceiver() {
                override fun onReceive(context: Context?, intent: Intent?) = safeRefresh()
            }
            ContextCompat.registerReceiver(
                appContext,
                receiver,
                IntentFilter().apply {
                    addAction(WifiManager.SCAN_RESULTS_AVAILABLE_ACTION)
                    addAction(WifiManager.WIFI_STATE_CHANGED_ACTION)
                    addAction(WifiManager.NETWORK_STATE_CHANGED_ACTION)
                    addAction(LocationManager.MODE_CHANGED_ACTION)
                },
                ContextCompat.RECEIVER_NOT_EXPORTED,
            )
            wifiReceiver = receiver
        }.onFailure { Log.w(TAG, "WiFi receiver registration failed", it) }
        scanRequestToken = runCatching {
            File(rootfsDir, SCAN_REQUEST_FILE).takeIf { it.isFile }?.readText()?.trim().orEmpty()
        }.getOrDefault("")
        scanHandler.post(scanLoop)
        requestScan()
        safeRefresh()
    }

    /**
     * `refresh()` wrapper that never throws. The publisher runs from
     * `WinlandService`, where an escaping exception kills the foreground
     * service, so every platform call is treated as fallible: missing
     * permissions and a torn-down ConnectivityManager are both expected.
     */
    private fun safeRefresh() {
        runCatching { refresh() }
            .onFailure { Log.w(TAG, "network refresh failed", it) }
    }

    /** Unregisters the callback. Safe to call when never started. */
    fun stop() {
        scanHandler.removeCallbacks(scanLoop)
        wifiReceiver?.let { runCatching { appContext.unregisterReceiver(it) } }
        wifiReceiver = null
        synchronized(lock) {
            callback?.let { runCatching { connectivity.unregisterNetworkCallback(it) } }
            callback = null
        }
    }

    /**
     * Re-reads the active network and rewrites both files. Called on every
     * callback and once at start; cheap enough to run on each change.
     */
    fun refresh() {
        synchronized(lock) {
            // Each call is independently guarded: a SecurityException from a
            // revoked permission must not prevent the rest, and must not
            // abandon an already-published resolv.conf.
            val network = runCatching { connectivity.activeNetwork }.getOrNull()
            currentProperties = network?.let {
                runCatching { connectivity.getLinkProperties(it) }.getOrNull()
            }
            currentCapabilities = network?.let {
                runCatching { connectivity.getNetworkCapabilities(it) }.getOrNull()
            }
            if (!rootfsDir.isDirectory) {
                Log.w(TAG, "rootfs not ready, skipping network publish: $rootfsDir")
                return
            }
            writeResolver(currentProperties)
            writeNetworkState(currentProperties, currentCapabilities)
        }
    }

    /**
     * Writes `/etc/resolv.conf`, staging to a temp name and renaming so a guest
     * resolver never observes a half-written file.
     */
    private fun writeResolver(properties: LinkProperties?) {
        val own = properties?.dnsServers.orEmpty()
            .filter { !it.isLinkLocalAddress && !it.isLoopbackAddress && !it.isAnyLocalAddress }
            .sortedBy { if (it is Inet4Address) 0 else 1 }
            .mapNotNull { it.hostAddress?.substringBefore('%') }
        val servers = (own + FALLBACK_DNS).distinct().take(MAX_DNS)
        val text = buildString {
            append("# Written by Winland from the device's active network; edits are overwritten.\n")
            for (server in servers) append("nameserver $server\n")
            append("options timeout:2 attempts:2\n")
        }
        try {
            val etc = File(rootfsDir, "etc").apply { mkdirs() }
            val staged = File(etc, "resolv.conf.staged")
            staged.writeText(text)
            if (!staged.renameTo(File(etc, "resolv.conf"))) {
                throw IOException("Could not replace resolv.conf")
            }
            Log.i(TAG, "resolver: " + servers.joinToString(" "))
        } catch (e: IOException) {
            Log.w(TAG, "Could not write the resolver", e)
        }
    }

    /** Writes the JSON snapshot guest tools can read for WiFi/route details. */
    private fun writeNetworkState(properties: LinkProperties?, capabilities: NetworkCapabilities?) {
        val transport = when {
            capabilities == null -> "none"
            capabilities.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) -> "wifi"
            capabilities.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) -> "cellular"
            capabilities.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET) -> "ethernet"
            capabilities.hasTransport(NetworkCapabilities.TRANSPORT_VPN) -> "vpn"
            else -> "other"
        }
        val state = JSONObject().apply {
            put("transport", transport)
            put("interface", properties?.interfaceName ?: "android")
            put("mtu", properties?.mtu?.takeIf { it > 0 } ?: DEFAULT_MTU)
            put("connected", properties != null && capabilities != null)
            put("validated", capabilities?.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED) == true)
            put("captive_portal", capabilities?.hasCapability(NetworkCapabilities.NET_CAPABILITY_CAPTIVE_PORTAL) == true)
            put("metered", capabilities?.let { !it.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED) })
            put("wifiEnabled", runCatching { wifiManager?.isWifiEnabled == true }.getOrDefault(false))
            put("addresses", JSONArray().apply {
                properties?.linkAddresses.orEmpty().forEach {
                    put(JSONObject()
                        .put("address", it.address.hostAddress?.substringBefore('%'))
                        .put("prefix", it.prefixLength))
                }
            })
            put("gateways", JSONArray().apply {
                properties?.routes.orEmpty().filter { it.isDefaultRoute }.forEach {
                    it.gateway?.takeUnless { gw -> gw.isAnyLocalAddress }
                        ?.let { gw -> put(gw.hostAddress?.substringBefore('%')) }
                }
            })
            put("dns", JSONArray().apply {
                properties?.dnsServers.orEmpty().filter { !it.isLinkLocalAddress }.forEach {
                    put(it.hostAddress?.substringBefore('%'))
                }
            })
            if (transport == "wifi") {
                accessPointJson(properties, capabilities)?.let { ap ->
                    put("accessPoint", ap)
                    // Top-level mirrors: the guest shim's active-AP path reads
                    // these directly (winland-netmanager `active_ap`).
                    ap.optString("ssid").takeIf { it.isNotEmpty() }?.let { put("ssid", it) }
                    ap.optString("bssid").takeIf { it.isNotEmpty() }?.let { put("bssid", it) }
                    ap.optInt("strength", 0).let { put("strength", it) }
                    ap.optInt("frequency", 0).let { put("frequency", it) }
                }
            }
            put("accessPoints", accessPointsJson())
            // False => the shim reports NotAllowed instead of silently failing.
            put("scanAllowed", canReadScanResults())
        }
        try {
            val file = File(rootfsDir, NETWORK_STATE_FILE)
            val staged = File(file.path + ".staged")
            staged.writeText(state.toString())
            if (!staged.renameTo(file)) throw IOException("Could not replace network state")
        } catch (e: IOException) {
            Log.w(TAG, "Could not publish the network state", e)
        }
    }

    /**
     * WiFi SSID/BSSID/signal. SSID requires location permission on modern
     * Android, so it is included only when readable — the rest of the snapshot
     * still publishes without it.
     */
    private fun accessPointJson(
        properties: LinkProperties?,
        capabilities: NetworkCapabilities?,
    ): JSONObject? {
        val fromCapabilities: WifiInfo? = runCatching {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                capabilities?.transportInfo as? WifiInfo
            } else {
                null
            }
        }.getOrNull()
        // NetworkCapabilities' transportInfo can be present but have its SSID
        // redacted (<unknown ssid>) even when the connection itself is
        // readable through WifiManager; fall back so the guest shim can name
        // the active AP instead of showing a generic "Wi-Fi" duplicate.
        val hasName = { info: WifiInfo? ->
            val ssid = info?.ssid
            ssid != null && ssid != WifiManager.UNKNOWN_SSID && ssid.isNotEmpty()
        }
        val fromManager: WifiInfo? = runCatching { wifiManager?.connectionInfo }.getOrNull()
        val info: WifiInfo = when {
            hasName(fromCapabilities) -> fromCapabilities!!
            hasName(fromManager) -> fromManager!!
            else -> fromCapabilities ?: fromManager ?: return null
        }
        return JSONObject().apply {
            info.ssid?.takeUnless { it == WifiManager.UNKNOWN_SSID || it.isEmpty() }
                ?.removeSurrounding("\"")?.let { put("ssid", it) }
            info.bssid?.takeUnless { it == "02:00:00:00:00:00" }?.let { put("bssid", it) }
            put("strength", WifiManager.calculateSignalLevel(info.rssi, 101))
            put("frequency", info.frequency.coerceAtLeast(0))
            put("linkSpeedKbps", info.linkSpeed.coerceAtLeast(0) * 1000)
            // Interface name lives on LinkProperties, not WifiInfo.
            properties?.interfaceName?.let { put("interface", it) }
        }
    }

    /**
     * Visible WiFi networks from the latest scan, deduplicated by BSSID and
     * sorted by signal so the guest's NetworkManager shim can show real APs.
     * Empty when location permission/location is off (Android hides SSIDs).
     */
    private fun accessPointsJson(): JSONArray {
        val array = JSONArray()
        if (!canReadScanResults()) return array
        val results: List<ScanResult> = runCatching {
            wifiManager?.scanResults?.toList().orEmpty()
        }.getOrDefault(emptyList())
        val seen = HashSet<String>()
        results.asSequence()
            .filter { it.BSSID != null && seen.add(it.BSSID) }
            .sortedByDescending { it.level }
            .take(MAX_APS)
            .forEach { ap ->
                array.put(JSONObject().apply {
                    put("ssid", ap.SSID ?: "")
                    put("bssid", ap.BSSID)
                    put("rssi", ap.level)
                    @Suppress("DEPRECATION")
                    put("strength", WifiManager.calculateSignalLevel(ap.level, 101))
                    put("frequency", ap.frequency)
                    put("capabilities", ap.capabilities ?: "")
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                        put("wifiStandard", ap.wifiStandard)
                    }
                    put("ageMs", (SystemClock.elapsedRealtime() - ap.timestamp / 1000L).coerceAtLeast(0L))
                })
            }
        return array
    }

    private companion object {
        const val TAG = "NetworkLinkPublisher"
        const val NETWORK_STATE_FILE = "etc/winland-network.json"
        const val SCAN_REQUEST_FILE = "etc/winland-wifi-scan-request"
        const val SCAN_POLL_MS = 1000L
        const val MIN_SCAN_INTERVAL_MS = 5_000L
        const val MAX_APS = 64
        const val DEFAULT_MTU = 1500
        const val MAX_DNS = 6
        val FALLBACK_DNS = listOf("8.8.8.8", "1.1.1.1", "2001:4860:4860::8888")
    }
}
