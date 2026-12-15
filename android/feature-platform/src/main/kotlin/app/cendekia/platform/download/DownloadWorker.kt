package app.cendekia.platform.download

import android.content.Context
import androidx.work.CoroutineWorker
import androidx.work.WorkerParameters
import app.cendekia.platform.core.FfiCore
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.time.LocalTime

/**
 * Menjalankan antrean unduhan F45 di jendela malam, lalu memasang shard indeks yang sudah terunduh. Syarat Wi-Fi dan pengisian daya diminta
 * WorkManager lewat `TaskConstraints`; jendela jam dicek ulang di sisi Rust.
 */
class DownloadWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result = withContext(Dispatchers.IO) {
        runCatching {
            val hour = LocalTime.now().hour
            val core = FfiCore.get(applicationContext)
            core.downloadRunNow(hour.toUInt(), DOWNLOAD_WINDOW_START.toUInt(), DOWNLOAD_WINDOW_END.toUInt())
            core.indexApplyDownloads()
        }.fold(
            onSuccess = { Result.success() },
            onFailure = { Result.retry() },
        )
    }
}

/** Identitas tugas periodik unduhan di WorkManager. */
const val DOWNLOAD_WORK_ID = "plat_download_queue"
