package com.winland.server.engine

import android.Manifest
import android.bluetooth.BluetoothAdapter
import android.bluetooth.BluetoothDevice
import android.bluetooth.BluetoothManager
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.util.Log
import androidx.core.content.ContextCompat
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

/**
 * Publishes the phone's Bluetooth world into the guest rootfs and executes
 * connect/pair/discovery requests coming back from it.
 *
 * The guest side is `winland-bluez`, a small D-Bus `org.bluez` shim installed
 * by `setup_debian.sh` (BlueZ has no adapter inside a proot/chroot, so without
 * this popup `bluetoothctl` is permanently empty). Same file protocol as the
 * WiFi shim, so both are pollable with no sockets:
 *
 *  - `<rootfs>/etc/winland-bluetooth.json` — snapshot (adapter + devices).
 *  - `<rootfs>/etc/winland-bt-request`     — JSON requests written by the shim:
 *      {"op":"start_discovery"} {"op":"stop_discovery"}
 *      {"op":"pair","address":"AA:BB:..."}   (createBond; audio profiles then
 *      auto-connect, which is Android's own "connect")
 *      {"op":"remove","address":"AA:BB:..."}
 */
class BluetoothLinkPublisher(
    context: Context,
    private val rootfsDir: File,
) {
    private val appContext = context.applicationContext
    private val bluetoothManager =
        appContext.getSystemService(Context.BLUETOOTH_SERVICE) as? BluetoothManager
    private val adapter: BluetoothAdapter? = bluetoothManager?.adapter

    private val handler = Handler(Looper.getMainLooper())
    private var receiver: BroadcastReceiver? = null
    private var requestToken = ""
    private var running = false

    /**
     * Devices seen by the current discovery run, so `bluetoothctl scan on`
     * shows more than the bonded list. Insertion-ordered and capped: a scan
     * can report hundreds of devices and the guest only renders a list.
     */
    private val discovered = LinkedHashMap<String, BluetoothDevice>()
    private val discoveredRssi = HashMap<String, Short>()

    private fun rememberDiscovered(intent: Intent) {
        val device: BluetoothDevice? = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            intent.getParcelableExtra(BluetoothDevice.EXTRA_DEVICE, BluetoothDevice::class.java)
        } else {
            @Suppress("DEPRECATION")
            intent.getParcelableExtra(BluetoothDevice.EXTRA_DEVICE)
        }
        val address = device?.address ?: return
        discoveredRssi[address] = intent.getShortExtra(BluetoothDevice.EXTRA_RSSI, Short.MIN_VALUE)
        if (discovered.containsKey(address)) return
        if (discovered.size >= MAX_DISCOVERED) {
            val oldest = discovered.keys.firstOrNull() ?: return
            discovered.remove(oldest)
            discoveredRssi.remove(oldest)
        }
        discovered[address] = device
    }

    private val pollLoop = object : Runnable {
        override fun run() {
            runCatching { handleRequest() }
                .onFailure { Log.w(TAG, "bluetooth request handling failed", it) }
            if (running) handler.postDelayed(this, POLL_MS)
        }
    }

    fun start() {
        if (running) return
        running = true
        val registered = runCatching {
            val r = object : BroadcastReceiver() {
                override fun onReceive(context: Context?, intent: Intent?) {
                    if (intent?.action == BluetoothDevice.ACTION_FOUND) {
                        rememberDiscovered(intent)
                    }
                    if (intent?.action == BluetoothAdapter.ACTION_DISCOVERY_STARTED) {
                        discovered.clear()
                    }
                    safeRefresh()
                }
            }
            ContextCompat.registerReceiver(
                appContext,
                r,
                IntentFilter().apply {
                    addAction(BluetoothDevice.ACTION_FOUND)
                    addAction(BluetoothDevice.ACTION_BOND_STATE_CHANGED)
                    addAction(BluetoothAdapter.ACTION_DISCOVERY_STARTED)
                    addAction(BluetoothAdapter.ACTION_DISCOVERY_FINISHED)
                    addAction(BluetoothAdapter.ACTION_STATE_CHANGED)
                    addAction(BluetoothAdapter.ACTION_CONNECTION_STATE_CHANGED)
                },
                ContextCompat.RECEIVER_EXPORTED,
            )
            r
        }
        receiver = registered.getOrNull()
        if (registered.isFailure) {
            Log.w(TAG, "bluetooth receiver registration failed", registered.exceptionOrNull())
        }
        requestToken = requestFile().takeIf { it.isFile }?.readText()?.trim().orEmpty()
        handler.post(pollLoop)
        safeRefresh()
    }

    fun stop() {
        running = false
        handler.removeCallbacks(pollLoop)
        receiver?.let { runCatching { appContext.unregisterReceiver(it) } }
        receiver = null
    }

    private fun safeRefresh() {
        runCatching { refresh() }.onFailure { Log.w(TAG, "bluetooth publish failed", it) }
    }

    fun refresh() {
        if (!rootfsDir.isDirectory) return
        writeSnapshot()
    }

    // --- Android permissions -------------------------------------------------

    private fun canConnect(): Boolean =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            granted(Manifest.permission.BLUETOOTH_CONNECT)
        } else {
            true
        }

    private fun canScan(): Boolean = when {
        Build.VERSION.SDK_INT >= Build.VERSION_CODES.S ->
            granted(Manifest.permission.BLUETOOTH_SCAN)
        else -> granted(Manifest.permission.BLUETOOTH)
    }

    private fun granted(permission: String): Boolean =
        appContext.checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED

    // --- Snapshot ------------------------------------------------------------

    private fun writeSnapshot() {
        val state = JSONObject()
        val ad = adapter
        state.put("available", ad != null)
        state.put("enabled", runCatching { ad?.isEnabled == true }.getOrDefault(false))
        state.put("discovering", runCatching { ad?.isDiscovering == true }.getOrDefault(false))
        if (ad != null && canConnect()) {
            state.put("adapter", JSONObject().apply {
                put("address", runCatching { ad.address ?: "" }.getOrDefault(""))
                put("name", runCatching { ad.name ?: "" }.getOrDefault(""))
            })
        }
        state.put("devices", devicesJson())
        val file = File(rootfsDir, SNAPSHOT_FILE)
        file.parentFile?.mkdirs()
        val staged = File(file.path + ".staged")
        staged.writeText(state.toString())
        if (!staged.renameTo(file)) {
            // rename over an existing file needs an unlink first on some setups
            file.delete()
            if (!staged.renameTo(file)) throw java.io.IOException("Could not replace bluetooth snapshot")
        }
    }

    private fun devicesJson(): JSONArray {
        val array = JSONArray()
        val ad = adapter ?: return array
        if (!canConnect()) return array
        val bonded = runCatching { ad.bondedDevices ?: emptySet() }.getOrDefault(emptySet())
        val seen = HashSet<String>()
        for (device in bonded.sortedBy { it.address }) {
            seen.add(device.address ?: "")
            array.put(deviceJson(device, discoveredRssi[device.address ?: ""]))
        }
        // Discovery results that are not bonded yet: what `scan on` lists.
        for ((address, device) in discovered) {
            if (seen.contains(address)) continue
            array.put(deviceJson(device, discoveredRssi[address]))
        }
        return array
    }

    private fun deviceJson(device: BluetoothDevice, rssi: Short? = null): JSONObject = JSONObject().apply {
        put("address", device.address ?: "")
        put("name", runCatching { device.name ?: "" }.getOrDefault(""))
        put("alias", runCatching { device.alias ?: "" }.getOrDefault(""))
        put("paired", runCatching {
            device.bondState == BluetoothDevice.BOND_BONDED
        }.getOrDefault(false))
        put("connected", isConnected(device))
        put("rssi", if (rssi != null && rssi != Short.MIN_VALUE) rssi.toInt() else -127)
        put("type", when (runCatching { device.type }.getOrDefault(0)) {
            BluetoothDevice.DEVICE_TYPE_LE -> "le"
            BluetoothDevice.DEVICE_TYPE_DUAL -> "dual"
            else -> "classic"
        })
        put("uuids", JSONArray().apply {
            runCatching { device.uuids }.getOrNull()?.forEach { put(it.uuid.toString()) }
        })
        put("class", runCatching { device.bluetoothClass?.deviceClass }.getOrDefault(0))
    }

    /** `BluetoothDevice.isConnected()` is hidden; best-effort via reflection. */
    private fun isConnected(device: BluetoothDevice): Boolean =
        runCatching {
            val method = device.javaClass.getMethod("isConnected")
            method.invoke(device) as? Boolean ?: false
        }.getOrDefault(false)

    // --- Requests from the guest shim ---------------------------------------

    private fun requestFile(): File = File(rootfsDir, REQUEST_FILE)

    private fun handleRequest() {
        val file = requestFile()
        if (!file.isFile) return
        val text = runCatching { file.readText() }.getOrNull()?.trim().orEmpty()
        if (text.isEmpty() || text == "{}" || text == requestToken) return
        requestToken = text
        val request = runCatching { JSONObject(text) }.getOrNull() ?: return
        val op = request.optString("op")
        val address = request.optString("address")
        Log.i(TAG, "bluetooth request op=$op address=$address")
        val ad = adapter ?: return
        when (op) {
            "start_discovery" -> if (canScan()) runCatching {
                ad.cancelDiscovery()
                ad.startDiscovery()
            }.onFailure { Log.w(TAG, "startDiscovery failed", it) }
            "stop_discovery" -> runCatching { ad.cancelDiscovery() }
            "pair", "connect" -> if (canConnect()) {
                val device = findDevice(ad, address)
                if (device != null) {
                    runCatching { device.createBond() }
                        .onFailure { Log.w(TAG, "createBond failed", it) }
                }
            }
            "remove" -> if (canConnect()) {
                val device = findDevice(ad, address)
                if (device != null) {
                    runCatching {
                        val m = device.javaClass.getMethod("removeBond")
                        m.invoke(device)
                    }.onFailure { Log.w(TAG, "removeBond failed", it) }
                }
            }
        }
        safeRefresh()
    }

    private fun findDevice(ad: BluetoothAdapter, address: String): BluetoothDevice? {
        if (address.isEmpty()) return null
        return runCatching {
            ad.bondedDevices?.firstOrNull { it.address.equals(address, ignoreCase = true) }
        }.getOrNull()
    }

    private companion object {
        const val TAG = "BluetoothLinkPublisher"
        const val SNAPSHOT_FILE = "etc/winland-bluetooth.json"
        const val REQUEST_FILE = "etc/winland-bt-request"
        const val POLL_MS = 1000L
        const val MAX_DISCOVERED = 64
    }
}
