package app.cendekia.discovery

import android.content.Context
import androidx.work.CoroutineWorker
import androidx.work.WorkerParameters
import app.cendekia.contracts.NotifChannel

/** Identitas tugas latar modul penemuan. */
const val ALERT_WORK_ID = "disc_topic_alerts"
const val LINK_WORK_ID = "disc_link_check"

/** Jumlah item maksimum yang disebut dalam satu notifikasi ringkas. */
private const val ALERT_NOTIFY_LIMIT = 3

/**
 * Menjalankan semua peringatan topik (F43) yang sudah jatuh tempo. Rekaman baru dikelompokkan per
 * alert lalu diteruskan ke `Notifier` (channel `Topic`) dengan deep link
 * `cendekia://discovery/record/{id}`. Frekuensi tiap alert disimpan di preferensi Rust.
 */
class AlertsWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val repo = DiscoveryRuntime.repository
        val runs = repo.runAlerts().getOrElse { return Result.retry() }
        runs.filter { it.fresh.isNotEmpty() }.forEach { run ->
            val first = run.fresh.first()
            val text = run.fresh.take(ALERT_NOTIFY_LIMIT).joinToString("; ") { it.title }
            DiscoveryRuntime.notifier?.notify(
                NotifChannel.Topic,
                run.alert.id.hashCode(),
                applicationContext.getString(R.string.disc_alert_notify_title, run.alert.query),
                text,
                "cendekia://discovery/record/${first.id}",
            )
        }
        return Result.success()
    }
}

/**
 * Pemeriksa tautan mingguan (F11): memeriksa tautan perpustakaan milik pengguna (lewat
 * `LibraryApi::all_links` di sisi Rust) dan mencari salinan Wayback untuk yang mati. Menunggu
 * FFI tersedia → galat dipetakan ke `retry`.
 */
class LinkCheckWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val repo = DiscoveryRuntime.repository
        val urls = repo.linksToCheck().getOrElse { return Result.retry() }
        var failed = false
        urls.forEach { url ->
            repo.checkLink(url).onFailure { failed = true }
        }
        return if (failed) Result.retry() else Result.success()
    }
}
