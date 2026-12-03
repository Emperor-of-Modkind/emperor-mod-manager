package dev.emperormodmanager.mobile

import android.app.Activity
import androidx.activity.result.ActivityResult
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import com.journeyapps.barcodescanner.ScanIntentResult
import com.journeyapps.barcodescanner.ScanOptions

/**
 * Tauri v2 Android plugin that launches a native ZXing QR code scanner Activity
 * (no Google Play Services dependency) and returns the scanned text payload.
 */
@TauriPlugin
class QrScannerPlugin(private val activity: Activity) : Plugin(activity) {
    @Command
    fun scanQr(invoke: Invoke) {
        val options = ScanOptions().apply {
            setDesiredBarcodeFormats(ScanOptions.QR_CODE)
            setPrompt("Scan the pairing QR code on your desktop")
            setBeepEnabled(false)
            setOrientationLocked(false)
        }
        val intent = options.createScanIntent(activity)
        startActivityForResult(invoke, intent, "onScanResult")
    }

    @ActivityCallback
    fun onScanResult(invoke: Invoke, result: ActivityResult) {
        val parsed = ScanIntentResult.parseActivityResult(result.resultCode, result.data)
        val obj = JSObject()
        val contents = parsed?.contents
        if (contents.isNullOrBlank()) {
            obj.put("cancelled", true)
        } else {
            obj.put("cancelled", false)
            obj.put("content", contents)
        }
        invoke.resolve(obj)
    }
}
