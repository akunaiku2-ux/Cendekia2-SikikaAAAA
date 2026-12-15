package app.cendekia.platform.privacy

import android.text.format.Formatter
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.AlertDialog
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
import app.cendekia.platform.core.ffiPrivacyRepository
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File

/** Frasa konfirmasi hapus; sama persis dengan `WIPE_CONFIRMATION` di inti (F53). */
const val WIPE_CONFIRMATION = "HAPUS SEMUA DATA"

data class TrafficUi(val host: String, val bytes: Long)

data class WipeUi(val wiped: Int, val failed: List<String>)

interface PrivacyRepository {
    suspend fun traffic(): Result<List<TrafficUi>>

    /** Arsip ZIP sementara di direktori privat; pemanggil menyalin lalu menghapusnya. */
    suspend fun exportArchive(): Result<File>

    suspend fun wipe(confirm: String): Result<WipeUi>
}

/** Layar Privasi (F53): host yang dihubungi, ekspor semua data, dan hapus semua data. */
@Composable
fun PrivacyContent(repo: PrivacyRepository = ffiPrivacyRepository()) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var hosts by remember { mutableStateOf<List<TrafficUi>?>(null) }
    var status by remember { mutableStateOf<Int?>(null) }
    var showWipe by remember { mutableStateOf(false) }
    var pendingExport by remember { mutableStateOf<File?>(null) }

    fun refresh() {
        scope.launch { hosts = repo.traffic().getOrDefault(emptyList()) }
    }
    LaunchedEffect(repo) { refresh() }

    val saveLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.CreateDocument("application/zip"),
    ) { uri ->
        val file = pendingExport
        pendingExport = null
        if (uri == null || file == null) return@rememberLauncherForActivityResult
        scope.launch {
            val ok = withContext(Dispatchers.IO) {
                runCatching {
                    val out = context.contentResolver.openOutputStream(uri) ?: error("tujuan tidak terbuka")
                    out.use { sink -> file.inputStream().use { it.copyTo(sink) } }
                }.isSuccess
            }
            file.delete()
            status = if (ok) R.string.plat_privacy_export_done else R.string.plat_privacy_export_failed
        }
    }

    LazyColumn(
        contentPadding = PaddingValues(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        item {
            Text(
                text = stringResource(R.string.plat_privacy_intro),
                style = MaterialTheme.typography.bodyMedium,
            )
        }
        item {
            Text(
                text = stringResource(R.string.plat_privacy_hosts),
                style = MaterialTheme.typography.titleSmall,
            )
        }
        val list = hosts
        if (list != null && list.isEmpty()) {
            item {
                Text(
                    text = stringResource(R.string.plat_privacy_hosts_empty),
                    style = MaterialTheme.typography.bodyMedium,
                )
            }
        }
        items(list.orEmpty()) { host ->
            Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                Text(text = host.host, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.weight(1f))
                Text(
                    text = Formatter.formatShortFileSize(context, host.bytes),
                    style = MaterialTheme.typography.bodyMedium,
                )
            }
        }
        item {
            Button(onClick = {
                scope.launch {
                    repo.exportArchive()
                        .onSuccess { file ->
                            pendingExport = file
                            saveLauncher.launch("cendekia-export.zip")
                        }
                        .onFailure { status = R.string.plat_privacy_export_failed }
                }
            }) { Text(stringResource(R.string.plat_privacy_export)) }
        }
        item {
            OutlinedButton(onClick = { showWipe = true }) {
                Text(stringResource(R.string.plat_privacy_wipe))
            }
        }
        status?.let { messageRes ->
            item {
                Text(text = stringResource(messageRes), style = MaterialTheme.typography.bodyMedium)
            }
        }
    }

    if (showWipe) {
        var typed by remember { mutableStateOf("") }
        AlertDialog(
            onDismissRequest = { showWipe = false },
            title = { Text(stringResource(R.string.plat_privacy_wipe_title)) },
            text = {
                Column {
                    Text(stringResource(R.string.plat_privacy_wipe_body))
                    OutlinedTextField(
                        value = typed,
                        onValueChange = { typed = it },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
            },
            confirmButton = {
                TextButton(
                    enabled = typed == WIPE_CONFIRMATION,
                    onClick = {
                        showWipe = false
                        scope.launch {
                            repo.wipe(WIPE_CONFIRMATION).fold(
                                onSuccess = { report ->
                                    status = if (report.failed.isEmpty()) {
                                        R.string.plat_privacy_wipe_done
                                    } else {
                                        R.string.plat_privacy_wipe_partial
                                    }
                                    refresh()
                                },
                                onFailure = { status = R.string.plat_privacy_wipe_failed },
                            )
                        }
                    },
                ) { Text(stringResource(R.string.plat_privacy_wipe_confirm)) }
            },
            dismissButton = {
                TextButton(onClick = { showWipe = false }) { Text(stringResource(R.string.plat_privacy_cancel)) }
            },
        )
    }
}
