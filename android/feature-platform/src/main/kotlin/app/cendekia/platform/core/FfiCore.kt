package app.cendekia.platform.core

import android.content.Context
import uniffi.cendekia_ffi.CendekiaCore
import java.io.File

/**
 * Satu-satunya pembuka `CendekiaCore` (pustaka Rust). Dibuka malas di direktori privat aplikasi
 * `filesDir/cendekia`, lalu dipakai ulang oleh seluruh repositori platform.
 */
object FfiCore {
    @Volatile
    private var instance: CendekiaCore? = null

    @Synchronized
    fun get(context: Context): CendekiaCore {
        instance?.let { return it }
        val dir = File(context.applicationContext.filesDir, "cendekia").apply { mkdirs() }
        return CendekiaCore.open(dir.absolutePath).also { instance = it }
    }
}
