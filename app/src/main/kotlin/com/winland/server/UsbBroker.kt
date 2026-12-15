package com.winland.server

import android.annotation.SuppressLint
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.hardware.usb.UsbDevice
import android.hardware.usb.UsbDeviceConnection
import android.hardware.usb.UsbManager
import android.net.LocalServerSocket
import android.net.LocalSocket
import android.os.Build
import android.os.ParcelFileDescriptor
import android.util.Log
import androidx.core.content.ContextCompat
import java.io.File
import java.util.concurrent.ConcurrentHashMap
import kotlin.concurrent.thread

/**
 * Rootless USB pass-through for the Linux guest.
 *
 * Android never exposes `/dev/bus/usb/...` to an app; the only handle it hands
 * out is an already-open usbfs fd from [UsbManager.openDevice]. This broker
 * keeps that fd alive and serves it over an abstract Unix socket shared by
 * the app and the guest (tawcroot does not create a network namespace). The
 * guest preloads `libwinland-usb.so`, which
 * intercepts `open()` on `/dev/bus/usb/...` and receives the real fd with
 * `SCM_RIGHTS`. No root, no usbip kernel module, no `/dev` device nodes.
 *
 * The broker lives in the main process ([WinlandService]) because that is the
 * process that owns the fd and outlives the dashboard activity.
 */
object UsbBroker {
    private const val TAG = "UsbBroker"

    const val ACTION_USB_PERMISSION = "com.winland.server.USB_PERMISSION"
    const val ACTION_REQUEST = "com.winland.server.action.USB_REQUEST"

    /** Abstract-namespace socket name; must match libwinland-usb.c. */
    private const val SOCKET_NAME = "winland.server.usb"

    /** The PFD keeps a sendable FileDescriptor alive for as long as the fd is open. */
    private data class OpenUsbDevice(
        val connection: UsbDeviceConnection,
        val descriptor: ParcelFileDescriptor,
    )

    private val connections = ConcurrentHashMap<String, OpenUsbDevice>()
    private val requested = ConcurrentHashMap.newKeySet<String>()
    @Volatile
    private var server: LocalServerSocket? = null

    @Volatile
    private var started = false

    @Volatile
    private var stopped = false

    private var appContext: Context? = null
    private var usbManager: UsbManager? = null

    private val receiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context?, intent: Intent?) {
            val action = intent?.action ?: return
            when (action) {
                UsbManager.ACTION_USB_DEVICE_ATTACHED -> {
                    deviceFrom(intent)?.let { ensureDevice(it) }
                }

                UsbManager.ACTION_USB_DEVICE_DETACHED -> {
                    val device = deviceFrom(intent)
                    if (device != null) drop(device) else closeAll()
                }

                ACTION_USB_PERMISSION -> {
                    val device = deviceFrom(intent)
                    val granted = intent.getBooleanExtra(UsbManager.EXTRA_PERMISSION_GRANTED, false)
                    if (granted && device != null) {
                        ensureDevice(device)
                    } else {
                        Log.w(TAG, "USB permission denied for ${device?.deviceName ?: "unknown"}")
                    }
                }
            }
        }
    }

    /** Starts the broker once; safe to call from every service start. */
    @Synchronized
    fun start(context: Context) {
        if (started) return
        val app = context.applicationContext
        appContext = app
        usbManager = app.getSystemService(Context.USB_SERVICE) as? UsbManager
        if (usbManager == null) {
            Log.w(TAG, "UsbManager unavailable; USB pass-through disabled")
            return
        }
        stopped = false
        registerReceiver(app)
        startServers(app)
        started = true
        // Devices that were already attached before the service started.
        requestAll()
        syncUsbfsList(app)
    }

    /** Asks Android for access to every attached device. */
    fun requestAll() {
        val manager = usbManager ?: return
        manager.deviceList.values.forEach { device ->
            // A deny/dismiss must not permanently block later requests: the
            // dashboard USB button and each service start retry unopened devices.
            if (!connections.containsKey(device.deviceName)) {
                requested.remove(device.deviceName)
                ensureDevice(device)
            }
        }
    }

    @Synchronized
    fun stop() {
        if (!started && server == null) return
        stopped = true
        started = false
        appContext?.let { ctx ->
            runCatching { ctx.unregisterReceiver(receiver) }
        }
        server?.let { runCatching { it.close() } }
        server = null
        closeAll()
        requested.clear()
        appContext = null
        usbManager = null
        Log.i(TAG, "USB broker stopped")
    }

    /**
     * libusb enumerates with opendir()/readdir() on /dev/bus/usb, which Android
     * hides from the guest. The shim synthesizes those entries from this list,
     * then gets each device's real usbfs fd from the broker.
     */
    private fun syncUsbfsList(context: Context? = appContext) {
        val context = context ?: return
        // Only devices we actually hold an open usbfs fd for can be used.
        val lines = connections.keys.mapNotNull { name ->
            val parts = name.split('/').filter { it.isNotEmpty() }
            if (parts.size >= 2) "${parts[parts.size - 2]}/${parts.last()}" else null
        }.sorted().distinct().joinToString("\n")
        for (name in arrayOf("rootfs_ubuntu", "rootfs_debian")) {
            runCatching {
                val portal = File(context.filesDir, "$name/usr/local/lib/portal")
                if (!portal.isDirectory) return@runCatching
                File(portal, "usb-devices.txt").writeText(if (lines.isEmpty()) "" else "$lines\n")
            }
        }
    }

    private fun registerReceiver(context: Context) {
        val filter = IntentFilter().apply {
            addAction(ACTION_USB_PERMISSION)
            addAction(UsbManager.ACTION_USB_DEVICE_ATTACHED)
            addAction(UsbManager.ACTION_USB_DEVICE_DETACHED)
        }
        ContextCompat.registerReceiver(
            context,
            receiver,
            filter,
            ContextCompat.RECEIVER_NOT_EXPORTED
        )
    }

    private fun startServers(@Suppress("UNUSED_PARAMETER") context: Context) {
        val created = try {
            LocalServerSocket(SOCKET_NAME)
        } catch (t: Throwable) {
            Log.w(TAG, "Could not bind abstract USB socket '$SOCKET_NAME'", t)
            null
        } ?: return
        server = created
        thread(start = true, isDaemon = true, name = "usb-broker") {
            acceptLoop(created)
        }
        Log.i(TAG, "USB broker listening on abstract socket '$SOCKET_NAME'")
    }

    private fun acceptLoop(server: LocalServerSocket) {
        while (!stopped) {
            val client = try {
                server.accept()
            } catch (t: Throwable) {
                if (!stopped) Log.w(TAG, "USB broker accept failed: ${t.message}")
                break
            }
            thread(start = true, isDaemon = true, name = "usb-broker-client") {
                serve(client)
            }
        }
    }

    /**
     * The guest sends one line naming the usbfs path it wants. We reply with a
     * single status byte; on success that first byte is accompanied by the
     * usbfs fd via SCM_RIGHTS.
     */
    private fun serve(client: LocalSocket) {
        try {
            val path = readRequest(client) ?: return
            val connection = findConnection(path)
            Log.d(TAG, "USB request $path -> ${if (connection != null) "fd sent" else "no device"}")
            if (connection == null) {
                runCatching { client.outputStream.write(1) }
                return
            }
            // setFileDescriptorsForSend() attaches the fd to the next sendmsg(); the
            // status byte is written afterwards so the guest's recvmsg() gets
            // both in one call.
            client.setFileDescriptorsForSend(arrayOf(connection.descriptor.fileDescriptor))
            client.outputStream.write(0)
            client.outputStream.flush()
        } catch (t: Throwable) {
            Log.w(TAG, "USB broker request failed: ${t.message}")
        } finally {
            runCatching { client.close() }
        }
    }

    private fun readRequest(client: LocalSocket): String? {
        val input = client.inputStream
        val buffer = StringBuilder(64)
        while (buffer.length < 256) {
            val value = input.read()
            if (value < 0) break
            if (value == '\n'.code) return buffer.toString().trim()
            buffer.append(value.toChar())
        }
        return buffer.toString().trim().ifEmpty { null }
    }

    private fun findConnection(path: String): OpenUsbDevice? {
        if (path.isEmpty()) return null
        connections[path]?.let { return it }
        // UsbDevice names are /dev/bus/usb/BBB/DDD; accept an exact suffix
        // match but never fall back to an unrelated device (that would make
        // libusb read another device's descriptors).
        return connections.entries.firstOrNull { (name, _) -> name.endsWith(path) }?.value
    }

    private fun ensureDevice(device: UsbDevice) {
        if (connections.containsKey(device.deviceName)) return
        val manager = usbManager ?: return
        if (!manager.hasPermission(device)) {
            requestPermission(manager, device)
            return
        }
        val connection = try {
            manager.openDevice(device)
        } catch (t: Throwable) {
            Log.w(TAG, "openDevice(${device.deviceName}) failed", t)
            null
        }
        if (connection == null) {
            Log.w(TAG, "Could not open ${device.deviceName}")
            return
        }
        val descriptor = ParcelFileDescriptor.fromFd(connection.fileDescriptor)
        connections[device.deviceName] = OpenUsbDevice(connection, descriptor)
        requested.remove(device.deviceName)
        syncUsbfsList()
        Log.i(TAG, "USB ${device.deviceName} ready (fd=${connection.fileDescriptor})")
    }

    @SuppressLint("UnspecifiedImmutableFlag")
    private fun requestPermission(manager: UsbManager, device: UsbDevice) {
        if (!requested.add(device.deviceName)) return
        val context = appContext ?: return
        val flags = PendingIntent.FLAG_UPDATE_CURRENT or
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) PendingIntent.FLAG_MUTABLE else 0
        val intent = Intent(ACTION_USB_PERMISSION).setPackage(context.packageName)
        val pending = PendingIntent.getBroadcast(
            context,
            device.deviceName.hashCode(),
            intent,
            flags
        )
        try {
            // Android only shows the permission dialog while an app activity
            // is foregrounded. Bring the dashboard up so the prompt cannot sit
            // invisible behind the full-screen Linux desktop.
            val ui = Intent(context, MainActivity::class.java).apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            runCatching { context.startActivity(ui) }
            manager.requestPermission(device, pending)
            Log.i(TAG, "Requested USB permission for ${device.deviceName}")
        } catch (t: Throwable) {
            requested.remove(device.deviceName)
            Log.w(TAG, "requestPermission(${device.deviceName}) failed", t)
        }
    }

    private fun drop(device: UsbDevice) {
        connections.remove(device.deviceName)?.let(::closeEntry)
        requested.remove(device.deviceName)
        syncUsbfsList()
        Log.i(TAG, "USB ${device.deviceName} detached")
    }

    private fun closeEntry(entry: OpenUsbDevice) {
        runCatching { entry.connection.close() }
        runCatching { entry.descriptor.close() }
    }

    private fun closeAll() {
        connections.values.forEach(::closeEntry)
        connections.clear()
    }

    private fun deviceFrom(intent: Intent): UsbDevice? {
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            intent.getParcelableExtra(UsbManager.EXTRA_DEVICE, UsbDevice::class.java)
        } else {
            @Suppress("DEPRECATION")
            intent.getParcelableExtra(UsbManager.EXTRA_DEVICE)
        }
    }
}
