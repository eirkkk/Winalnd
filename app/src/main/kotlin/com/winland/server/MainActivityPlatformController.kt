package com.winland.server

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.hardware.usb.UsbManager
import android.os.Build
import androidx.activity.result.ActivityResultLauncher
import androidx.core.content.ContextCompat

class MainActivityPlatformController(
    private val activity: MainActivity,
    private val usbManager: UsbManager,
    private val showToast: (String, Boolean) -> Unit
) {
    /**
     * USB is owned by [WinlandService] (the process that keeps the usbfs fd
     * alive). The dashboard only nudges that process; registering a second
     * receiver here would open a fd in the wrong process and close it again.
     */
    fun registerUsbReceiver() = Unit

    fun unregisterUsbReceiver() = Unit

    fun requestRequiredPermissions(permissionLauncher: ActivityResultLauncher<Array<String>>) {
        val permissions = mutableListOf(
            Manifest.permission.RECORD_AUDIO,
            Manifest.permission.CAMERA,
            // WiFi scan results (guest NetworkManager shim) need location.
            Manifest.permission.ACCESS_COARSE_LOCATION,
            Manifest.permission.ACCESS_FINE_LOCATION
        )
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            permissions.add(Manifest.permission.POST_NOTIFICATIONS)
            // Required for WiFi scan results on Android 13+ (targetSdk 33+).
            permissions.add(Manifest.permission.NEARBY_WIFI_DEVICES)
        }
        // Android 12+ splits Bluetooth into runtime permissions; the guest
        // BlueZ shim needs both to discover and connect device-side.
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            permissions.add(Manifest.permission.BLUETOOTH_SCAN)
            permissions.add(Manifest.permission.BLUETOOTH_CONNECT)
        }
        if (ContextCompat.checkSelfPermission(activity, Manifest.permission.CAMERA) != PackageManager.PERMISSION_GRANTED) {
            android.util.Log.d("Winland", "Requesting camera permission")
        }
        permissionLauncher.launch(permissions.toTypedArray())
    }

    /**
     * Opens the storage grant surface for the current API level. The settings
     * screen (API 30+) returns no result: [MainActivity.onResume] re-checks
     * and publishes the outcome.
     */
    fun requestStorageAccess(permissionLauncher: ActivityResultLauncher<Array<String>>): Boolean {
        return StorageAccessPolicy.request(activity, permissionLauncher)
    }

    fun requestUsbPermission() {
        if (usbManager.deviceList.isEmpty()) {
            showToast("No USB device found", false)
            return
        }
        // The foreground service holds the UsbDeviceConnection; ask it to
        // request Android's permission for every attached device.
        val intent = Intent(activity, WinlandService::class.java).apply {
            action = UsbBroker.ACTION_REQUEST
        }
        ContextCompat.startForegroundService(activity, intent)
        showToast("Requesting USB access for attached devices", false)
    }
}