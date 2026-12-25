package com.winland.server.desktop

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.os.BatteryManager
import java.io.File

/**
 * Presents Android's battery to the guest as a tiny, writable sysfs tree.
 *
 * UPower inside PRoot reads /sys/class/power_supply directly; the host sysfs
 * names (battery, ac, usb, ...) are not always recognised, and a battery that
 * appears after UPower starts is missed. The engine bind-mounts this directory
 * over that guest path, so UPower sees stable BAT0/AC entries from the first
 * session start. Values are refreshed from ACTION_BATTERY_CHANGED.
 */
object WinlandBatteryBridge {
    private const val DESIGN_CHARGE_UAH = 4_000_000
    private const val DESIGN_ENERGY_UWH = 15_200_000

    private var receiver: BroadcastReceiver? = null
    private var baseDir: File? = null

    @Synchronized
    fun start(context: Context) {
        val base = File(context.filesDir, "power_supply")
        baseDir = base
        ensureLayout(base)
        if (receiver != null) return
        val next = object : BroadcastReceiver() {
            override fun onReceive(ctx: Context, intent: Intent) {
                runCatching { update(base, intent, currentNowUa(ctx)) }
            }
        }
        receiver = next
        val sticky = context.registerReceiver(next, IntentFilter(Intent.ACTION_BATTERY_CHANGED))
        if (sticky != null) update(base, sticky, currentNowUa(context))
    }

    @Synchronized
    fun stop(context: Context) {
        receiver?.let { runCatching { context.unregisterReceiver(it) } }
        receiver = null
        baseDir = null
    }

    /** Called by the Activity when it wants a fresh snapshot without a broadcast. */
    fun refresh(context: Context) {
        val base = baseDir ?: File(context.filesDir, "power_supply").also { baseDir = it }
        val sticky = context.registerReceiver(null, IntentFilter(Intent.ACTION_BATTERY_CHANGED))
        ensureLayout(base)
        if (sticky != null) update(base, sticky, currentNowUa(context))
    }

    private fun ensureLayout(base: File) {
        File(base, "BAT0").mkdirs()
        File(base, "AC").mkdirs()
        writeIfMissing(base, "BAT0/type", "Battery")
        writeIfMissing(base, "BAT0/scope", "Device")
        writeIfMissing(base, "BAT0/present", "1")
        writeIfMissing(base, "BAT0/status", "Discharging")
        writeIfMissing(base, "BAT0/capacity", "50")
        writeIfMissing(base, "BAT0/technology", "Li-ion")
        writeIfMissing(base, "BAT0/health", "Good")
        writeIfMissing(base, "BAT0/voltage_now", "3800000")
        writeIfMissing(base, "BAT0/charge_full", DESIGN_CHARGE_UAH.toString())
        writeIfMissing(base, "BAT0/charge_full_design", DESIGN_CHARGE_UAH.toString())
        writeIfMissing(base, "BAT0/charge_now", (DESIGN_CHARGE_UAH / 2).toString())
        writeIfMissing(base, "BAT0/current_now", "0")
        writeIfMissing(base, "BAT0/energy_full", DESIGN_ENERGY_UWH.toString())
        writeIfMissing(base, "BAT0/energy_full_design", DESIGN_ENERGY_UWH.toString())
        writeIfMissing(base, "BAT0/energy_now", (DESIGN_ENERGY_UWH / 2).toString())
        writeIfMissing(base, "BAT0/power_now", "0")
        writeIfMissing(base, "BAT0/cycle_count", "0")
        writeIfMissing(base, "BAT0/temp", "300")
        writeIfMissing(base, "BAT0/capacity_level", "Normal")
        writeIfMissing(base, "AC/type", "Mains")
        writeIfMissing(base, "AC/scope", "System")
        writeIfMissing(base, "AC/online", "0")
        if (!File(base, "BAT0/uevent").isFile) writeUevent(base, 50, "Discharging", false, 3800000, "Li-ion", 300, 0, 0)
        if (!File(base, "AC/uevent").isFile) writeAcUevent(base, false)
        makeReadable(base)
    }

    /** upowerd runs as an unprivileged guest user; app-private 0600/0700 is invisible to it. */
    private fun makeReadable(base: File) {
        base.walkTopDown().forEach { file ->
            file.setReadable(true, false)
            if (file.isDirectory) file.setExecutable(true, false)
        }
    }

    /** Signed instantaneous current in µA (negative while discharging); 0 when unsupported. */
    private fun currentNowUa(context: Context): Int {
        val bm = context.getSystemService(BatteryManager::class.java) ?: return 0
        val value = bm.getIntProperty(BatteryManager.BATTERY_PROPERTY_CURRENT_NOW)
        return if (value == Int.MIN_VALUE) 0 else value
    }

    private fun update(base: File, intent: Intent, currentUaRaw: Int) {
        val level = intent.getIntExtra(BatteryManager.EXTRA_LEVEL, -1)
        val scale = intent.getIntExtra(BatteryManager.EXTRA_SCALE, 100)
        val percent = if (level >= 0 && scale > 0) (level * 100 / scale).coerceIn(0, 100) else 50
        val status = when (intent.getIntExtra(BatteryManager.EXTRA_STATUS, BatteryManager.BATTERY_STATUS_UNKNOWN)) {
            BatteryManager.BATTERY_STATUS_CHARGING -> "Charging"
            BatteryManager.BATTERY_STATUS_DISCHARGING -> "Discharging"
            BatteryManager.BATTERY_STATUS_FULL -> "Full"
            BatteryManager.BATTERY_STATUS_NOT_CHARGING -> "Not charging"
            else -> "Unknown"
        }
        val plugged = intent.getIntExtra(BatteryManager.EXTRA_PLUGGED, 0) != 0
        val voltage = intent.getIntExtra(BatteryManager.EXTRA_VOLTAGE, 0).coerceAtLeast(3_800) * 1_000
        val temperature = intent.getIntExtra(BatteryManager.EXTRA_TEMPERATURE, 300)
        val technology = intent.getStringExtra(BatteryManager.EXTRA_TECHNOLOGY) ?: "Li-ion"
        val health = when (intent.getIntExtra(BatteryManager.EXTRA_HEALTH, BatteryManager.BATTERY_HEALTH_UNKNOWN)) {
            BatteryManager.BATTERY_HEALTH_GOOD -> "Good"
            BatteryManager.BATTERY_HEALTH_OVERHEAT -> "Overheat"
            BatteryManager.BATTERY_HEALTH_DEAD -> "Dead"
            BatteryManager.BATTERY_HEALTH_OVER_VOLTAGE -> "Over voltage"
            BatteryManager.BATTERY_HEALTH_COLD -> "Cold"
            BatteryManager.BATTERY_HEALTH_UNSPECIFIED_FAILURE -> "Unspecified failure"
            else -> "Unknown"
        }
        val capacityLevel = when {
            percent <= 5 -> "Critical"
            percent <= 15 -> "Low"
            percent >= 95 -> "High"
            else -> "Normal"
        }
        val chargeNow = DESIGN_CHARGE_UAH * percent / 100
        val energyNow = DESIGN_ENERGY_UWH * percent / 100

        write(base, "BAT0/present", "1")
        write(base, "BAT0/status", status)
        write(base, "BAT0/capacity", percent.toString())
        write(base, "BAT0/capacity_level", capacityLevel)
        write(base, "BAT0/voltage_now", voltage.toString())
        write(base, "BAT0/technology", technology)
        write(base, "BAT0/health", health)
        write(base, "BAT0/temp", temperature.toString())
        write(base, "BAT0/charge_full", DESIGN_CHARGE_UAH.toString())
        write(base, "BAT0/charge_full_design", DESIGN_CHARGE_UAH.toString())
        write(base, "BAT0/charge_now", chargeNow.toString())
        write(base, "BAT0/energy_full", DESIGN_ENERGY_UWH.toString())
        write(base, "BAT0/energy_full_design", DESIGN_ENERGY_UWH.toString())
        write(base, "BAT0/energy_now", energyNow.toString())
        // Winland 3.2.1 (#24): report real charge/discharge power so UPower's
        // EnergyRate is meaningful. power_now (µW) = |current (µA)| * voltage (µV) / 1e6.
        val powerNowUw = (kotlin.math.abs(currentUaRaw.toLong()) * voltage / 1_000_000L).toInt()
        write(base, "BAT0/current_now", currentUaRaw.toString())
        write(base, "BAT0/power_now", powerNowUw.toString())
        write(base, "AC/online", if (plugged) "1" else "0")
        writeUevent(base, percent, status, plugged, voltage, technology, temperature, currentUaRaw, powerNowUw)
        writeAcUevent(base, plugged)
    }

    private fun writeUevent(
        base: File,
        percent: Int,
        status: String,
        plugged: Boolean,
        voltage: Int,
        technology: String,
        temperature: Int,
        currentNow: Int,
        powerNow: Int,
    ) {
        val chargeNow = DESIGN_CHARGE_UAH * percent / 100
        val energyNow = DESIGN_ENERGY_UWH * percent / 100
        val text = buildString {
            appendLine("POWER_SUPPLY_NAME=battery")
            appendLine("POWER_SUPPLY_TYPE=Battery")
            appendLine("POWER_SUPPLY_STATUS=$status")
            appendLine("POWER_SUPPLY_PRESENT=1")
            appendLine("POWER_SUPPLY_TECHNOLOGY=$technology")
            appendLine("POWER_SUPPLY_CYCLE_COUNT=0")
            appendLine("POWER_SUPPLY_VOLTAGE_NOW=$voltage")
            appendLine("POWER_SUPPLY_CURRENT_NOW=$currentNow")
            appendLine("POWER_SUPPLY_POWER_NOW=$powerNow")
            appendLine("POWER_SUPPLY_CAPACITY=$percent")
            appendLine("POWER_SUPPLY_CHARGE_NOW=$chargeNow")
            appendLine("POWER_SUPPLY_CHARGE_FULL=$DESIGN_CHARGE_UAH")
            appendLine("POWER_SUPPLY_CHARGE_FULL_DESIGN=$DESIGN_CHARGE_UAH")
            appendLine("POWER_SUPPLY_ENERGY_NOW=$energyNow")
            appendLine("POWER_SUPPLY_ENERGY_FULL=$DESIGN_ENERGY_UWH")
            appendLine("POWER_SUPPLY_ENERGY_FULL_DESIGN=$DESIGN_ENERGY_UWH")
            appendLine("POWER_SUPPLY_TEMP=$temperature")
            appendLine("POWER_SUPPLY_HEALTH=Good")
        }
        write(base, "BAT0/uevent", text)
    }

    private fun writeAcUevent(base: File, plugged: Boolean) {
        val online = if (plugged) "1" else "0"
        write(
            base,
            "AC/uevent",
            "POWER_SUPPLY_NAME=ac\n" +
                "POWER_SUPPLY_TYPE=Mains\n" +
                "POWER_SUPPLY_ONLINE=$online\n"
        )
    }

    private fun writeIfMissing(base: File, relative: String, value: String) {
        val file = File(base, relative)
        if (!file.isFile) write(base, relative, value)
    }

    private fun write(base: File, relative: String, value: String) {
        val file = File(base, relative)
        file.parentFile?.mkdirs()
        file.writeText(value)
        file.setReadable(true, false)
    }
}
