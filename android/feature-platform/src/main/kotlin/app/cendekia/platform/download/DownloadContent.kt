package app.cendekia.platform.download

import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.os.BatteryManager
import android.text.format.Formatter
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import app.cendekia.platform.R
import app.cendekia.platform.core.ffiDownloadRepository
import kotlinx.coroutines.launch
import java.time.LocalTime

/** Jendela unduhan malam (00.00–05.00), sama dengan contoh di spesifikasi F45. */
const val DOWNLOAD_WINDOW_START = 0
const val DOWNLOAD_WINDOW_END = 5

data class DownloadUi(
    val id: String,
    val name: String,
    val state: String,
    val done: Long,
    val total: Long?,
    val reason: String?,
)

interface DownloadRepository {
    suspend fun list(): Result<List<DownloadUi>>
    suspend fun enqueue(url: String, name: String): Result<String>
    suspend fun setPaused(id: String, paused: Boolean): Result<Unit>
    suspend fun runNow(hour: Int, windowStart: Int, windowEnd: Int): Result<Int>
}

/**
 * Antrean unduhan (F45). Penjadwalan otomatis (WorkManager) belum tersambung: antrean diproses
 * saat pengguna menekan "Jalankan sekarang", dan hanya bila Wi-Fi, sedang mengisi daya, dan di dalam jendela.
 */
@Composable
fun DownloadContent(repo: DownloadRepository = ffiDownloadRepository()) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var url by remember { mutableStateOf("") }
    var name by remember { mutableStateOf("") }
    var rows by remember { mutableStateOf<List<DownloadUi>>(emptyList()) }
    var status by remember { mutableStateOf<String?>(null) }

    fun reload() {
        scope.launch { rows = repo.list().getOrDefault(emptyList()) }
    }
    LaunchedEffect(repo) { reload() }

    fun runNow() {
        when {
            !onWifi(context) -> status = context.getString(R.string.plat_dl_need_wifi)
            !charging(context) -> status = context.getString(R.string.plat_dl_need_charging)
            LocalTime.now().hour !in DOWNLOAD_WINDOW_START until DOWNLOAD_WINDOW_END ->
                status = context.getString(R.string.plat_dl_outside_window)
            else -> scope.launch {
                repo.runNow(LocalTime.now().hour, DOWNLOAD_WINDOW_START, DOWNLOAD_WINDOW_END).fold(
                    onSuccess = { status = context.getString(R.string.plat_dl_ran, it) },
                    onFailure = { status = context.getString(R.string.plat_dl_error) },
                )
                reload()
            }
        }
    }

    LazyColumn(
        contentPadding = PaddingValues(16.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        item {
            Text(stringResource(R.string.plat_dl_intro), style = MaterialTheme.typography.bodyMedium)
        }
        item {
            Column {
                OutlinedTextField(
                    value = url,
                    onValueChange = { url = it },
                    label = { Text(stringResource(R.string.plat_dl_url)) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
                OutlinedTextField(
                    value = name,
                    onValueChange = { name = it },
                    label = { Text(stringResource(R.string.plat_dl_name)) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
                Button(
                    enabled = url.isNotBlank() && name.isNotBlank(),
                    onClick = {
                        scope.launch {
                            repo.enqueue(url.trim(), name.trim()).fold(
                                onSuccess = {
                                    url = ""
                                    name = ""
                                    status = context.getString(R.string.plat_dl_added)
                                    reload()
                                },
                                onFailure = { status = context.getString(R.string.plat_dl_https_only) },
                            )
                        }
                    },
                ) { Text(stringResource(R.string.plat_dl_add)) }
            }
        }
        item {
            OutlinedButton(onClick = { runNow() }) { Text(stringResource(R.string.plat_dl_run)) }
        }
        item {
            Text(stringResource(R.string.plat_dl_queue), style = MaterialTheme.typography.titleSmall)
        }
        if (rows.isEmpty()) {
            item { Text(stringResource(R.string.plat_dl_empty), style = MaterialTheme.typography.bodyMedium) }
        }
        items(rows, key = { it.id }) { row ->
            Column(modifier = Modifier.fillMaxWidth()) {
                Text(row.name, style = MaterialTheme.typography.titleSmall)
                Text(
                    text = stateLabel(context, row.state) + progressSuffix(context, row),
                    style = MaterialTheme.typography.bodySmall,
                )
                row.reason?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
                if (row.state == "queued" || row.state == "paused") {
                    TextButton(onClick = {
                        scope.launch {
                            repo.setPaused(row.id, row.state == "queued")
                            reload()
                        }
                    }) {
                        Text(stringResource(if (row.state == "queued") R.string.plat_dl_pause else R.string.plat_dl_resume))
                    }
                }
            }
        }
        status?.let { message ->
            item { Text(message, style = MaterialTheme.typography.bodyMedium) }
        }
    }
}

private fun stateLabel(context: Context, state: String): String = context.getString(
    when (state) {
        "queued" -> R.string.plat_dl_state_queued
        "running" -> R.string.plat_dl_state_running
        "paused" -> R.string.plat_dl_state_paused
        "done" -> R.string.plat_dl_state_done
        else -> R.string.plat_dl_state_failed
    },
)

private fun progressSuffix(context: Context, row: DownloadUi): String {
    if (row.state != "running" && row.state != "done") return ""
    val done = Formatter.formatShortFileSize(context, row.done)
    val total = row.total?.let { Formatter.formatShortFileSize(context, it) } ?: "?"
    return " · " + context.getString(R.string.plat_dl_progress, done, total)
}

/** Wi-Fi saja: jaringan aktif harus Wi-Fi. */
private fun onWifi(context: Context): Boolean {
    val cm = context.getSystemService(ConnectivityManager::class.java) ?: return false
    val caps = cm.getNetworkCapabilities(cm.activeNetwork) ?: return false
    return caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI)
}

/** Hanya saat mengisi daya (termasuk penuh). */
private fun charging(context: Context): Boolean {
    val battery = context.registerReceiver(null, IntentFilter(Intent.ACTION_BATTERY_CHANGED)) ?: return false
    return when (battery.getIntExtra(BatteryManager.EXTRA_STATUS, -1)) {
        BatteryManager.BATTERY_STATUS_CHARGING, BatteryManager.BATTERY_STATUS_FULL -> true
        else -> false
    }
}
