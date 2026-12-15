package app.cendekia.platform.share

import android.content.Context
import android.Manifest
import android.content.pm.PackageManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import app.cendekia.platform.core.ffiShareRepository
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import app.cendekia.platform.R
import kotlinx.coroutines.launch

/** Hasil ekspor: isi berkas `.cendekia` dan bingkai QR berurutan (F54). */
class ShareExport(val bytes: ByteArray, val frames: List<String>)

/** Ringkasan isi berkas sebelum impor: domain dan jumlah item. */
data class SharePreviewUi(val domains: List<Pair<String, Int>>)

/**
 * Operasi berbagi (F54). Implementasi nyata memanggil `cendekia_platform::share` lewat FFI.
 * Impor memakai `DataPorter.import` di sisi Rust dengan mode yang dipilih pengguna.
 */
interface ShareRepository {
    suspend fun export(): Result<ShareExport>
    suspend fun preview(bytes: ByteArray): Result<SharePreviewUi>
    suspend fun importBytes(bytes: ByteArray): Result<Int>
    fun newQrSession(): QrSession
}

object UnwiredShareRepository : ShareRepository {
    private val unavailable = IllegalStateException("berbagi belum tersambung")
    override suspend fun export(): Result<ShareExport> = Result.failure(unavailable)
    override suspend fun preview(bytes: ByteArray): Result<SharePreviewUi> = Result.failure(unavailable)
    override suspend fun importBytes(bytes: ByteArray): Result<Int> = Result.failure(unavailable)
    override fun newQrSession(): QrSession = object : QrSession {
        override fun push(frame: String): ScanProgress = throw unavailable
    }
}

@Composable
fun ShareContent(repo: ShareRepository = ffiShareRepository()) {
    val context: Context = LocalContext.current
    val scope = rememberCoroutineScope()
    var export by remember { mutableStateOf<ShareExport?>(null) }
    var frameIndex by remember { mutableIntStateOf(0) }
    var preview by remember { mutableStateOf<SharePreviewUi?>(null) }
    var pendingImport by remember { mutableStateOf<ByteArray?>(null) }
    var message by remember { mutableStateOf<String?>(null) }
    var scanSession by remember { mutableStateOf<QrSession?>(null) }
    var scanned by remember { mutableIntStateOf(0) }
    var scanTotal by remember { mutableIntStateOf(0) }
    var lastFrame by remember { mutableStateOf<String?>(null) }

    fun showPreview(bytes: ByteArray) {
        scope.launch {
            repo.preview(bytes).fold(
                onSuccess = {
                    preview = it
                    pendingImport = bytes
                    message = null
                },
                onFailure = {
                    preview = null
                    pendingImport = null
                    message = context.getString(R.string.plat_share_unavailable)
                },
            )
        }
    }

    fun stopScan() {
        scanSession = null
        lastFrame = null
    }

    fun startScan() {
        scanSession = repo.newQrSession()
        scanned = 0
        scanTotal = 0
        lastFrame = null
        message = null
    }

    val cameraLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestPermission(),
    ) { granted ->
        if (granted) startScan() else message = context.getString(R.string.plat_share_scan_denied)
    }

    val saveLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.CreateDocument("application/octet-stream"),
    ) { uri ->
        val bytes = export?.bytes
        if (uri != null && bytes != null) {
            runCatching {
                context.contentResolver.openOutputStream(uri)?.use { it.write(bytes) }
                    ?: error("tujuan tidak bisa ditulis")
            }.onSuccess {
                message = context.getString(R.string.plat_share_saved)
            }.onFailure {
                message = context.getString(R.string.plat_share_write_failed)
            }
        }
    }

    val openLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.OpenDocument(),
    ) { uri ->
        if (uri != null) {
            val bytes = runCatching {
                context.contentResolver.openInputStream(uri)?.use { it.readBytes() }
            }.getOrNull()
            if (bytes == null) {
                message = context.getString(R.string.plat_share_read_failed)
            } else {
                showPreview(bytes)
            }
        }
    }

    Column(
        modifier = Modifier.fillMaxSize().padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text(stringResource(R.string.plat_share_intro), style = MaterialTheme.typography.bodyMedium)

        Button(
            onClick = {
                scope.launch {
                    repo.export().fold(
                        onSuccess = {
                            export = it
                            frameIndex = 0
                            message = context.getString(R.string.plat_share_export_ready, it.frames.size)
                        },
                        onFailure = {
                            export = null
                            message = context.getString(R.string.plat_share_unavailable)
                        },
                    )
                }
            },
        ) { Text(stringResource(R.string.plat_share_export)) }

        val current = export
        if (current != null) {
            OutlinedButton(onClick = { saveLauncher.launch("cendekia-${System.currentTimeMillis()}.cendekia") }) {
                Text(stringResource(R.string.plat_share_save_file))
            }
            if (current.frames.isNotEmpty()) {
                val index = frameIndex.coerceIn(0, current.frames.lastIndex)
                QrCodeImage(text = current.frames[index], contentDescription = stringResource(R.string.plat_share_qr))
                Text(
                    stringResource(R.string.plat_share_frame, index + 1, current.frames.size),
                    style = MaterialTheme.typography.bodySmall,
                )
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    OutlinedButton(
                        enabled = index > 0,
                        onClick = { frameIndex = index - 1 },
                    ) { Text(stringResource(R.string.plat_share_prev)) }
                    OutlinedButton(
                        enabled = index < current.frames.lastIndex,
                        onClick = { frameIndex = index + 1 },
                    ) { Text(stringResource(R.string.plat_share_next)) }
                }
            }
        }

        OutlinedButton(onClick = { openLauncher.launch(arrayOf("*/*")) }) {
            Text(stringResource(R.string.plat_share_import))
        }

        val session = scanSession
        if (session == null) {
            OutlinedButton(
                onClick = {
                    val granted = ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) ==
                        PackageManager.PERMISSION_GRANTED
                    if (granted) startScan() else cameraLauncher.launch(Manifest.permission.CAMERA)
                },
            ) { Text(stringResource(R.string.plat_share_scan)) }
        } else {
            Text(stringResource(R.string.plat_share_scan_hint), style = MaterialTheme.typography.bodySmall)
            QrScanner(
                modifier = Modifier.fillMaxWidth().height(260.dp),
                onText = { frame ->
                    if (frame != lastFrame) {
                        lastFrame = frame
                        runCatching { session.push(frame) }.onSuccess { progress ->
                            when (progress) {
                                is ScanProgress.Partial -> {
                                    scanned = progress.received
                                    scanTotal = progress.total
                                }
                                is ScanProgress.Complete -> {
                                    stopScan()
                                    showPreview(progress.bytes)
                                }
                            }
                        }
                    }
                },
            )
            if (scanTotal > 0) {
                Text(
                    stringResource(R.string.plat_share_scan_progress, scanned, scanTotal),
                    style = MaterialTheme.typography.bodyMedium,
                )
            }
            OutlinedButton(onClick = { stopScan() }) { Text(stringResource(R.string.plat_share_scan_stop)) }
        }

        val pv = preview
        val bytes = pendingImport
        if (pv != null && bytes != null) {
            Text(stringResource(R.string.plat_share_preview), style = MaterialTheme.typography.titleSmall)
            pv.domains.forEach { (domain, count) ->
                Text(
                    stringResource(R.string.plat_share_domain, domain, count),
                    style = MaterialTheme.typography.bodyMedium,
                )
            }
            Button(
                onClick = {
                    scope.launch {
                        repo.importBytes(bytes).fold(
                            onSuccess = {
                                message = context.getString(R.string.plat_share_imported, it)
                                preview = null
                                pendingImport = null
                            },
                            onFailure = {
                                message = context.getString(R.string.plat_share_unavailable)
                            },
                        )
                    }
                },
            ) { Text(stringResource(R.string.plat_share_confirm)) }
        }

        message?.let { Text(it, style = MaterialTheme.typography.bodyMedium) }
    }
}
