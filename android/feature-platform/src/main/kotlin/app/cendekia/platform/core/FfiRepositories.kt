package app.cendekia.platform.core

import android.content.Context
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalContext
import app.cendekia.platform.glossary.GlossaryHit
import app.cendekia.platform.glossary.GlossaryRepository
import app.cendekia.platform.index.IndexRepository
import app.cendekia.platform.index.IndexStatusUi
import app.cendekia.platform.share.QrSession
import app.cendekia.platform.share.ScanProgress
import app.cendekia.platform.share.ShareExport
import app.cendekia.platform.share.ShareRepository
import app.cendekia.platform.share.SharePreviewUi
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import uniffi.cendekia_ffi.FfiQrProgress
import uniffi.cendekia_ffi.FfiQrScanner

/** Implementasi nyata repositori platform di atas `CendekiaCore` (FFI). Semua panggilan berjalan di IO. */
class FfiGlossaryRepository(private val context: Context) : GlossaryRepository {
    override suspend fun search(query: String): Result<List<GlossaryHit>> = withContext(Dispatchers.IO) {
        runCatching {
            FfiCore.get(context).glossarySearch(query, 50u).map {
                GlossaryHit(term = it.term, translation = it.translation, source = it.source, date = it.date)
            }
        }
    }
}

class FfiIndexRepository(private val context: Context) : IndexRepository {
    override suspend fun status(): Result<IndexStatusUi> = withContext(Dispatchers.IO) {
        runCatching {
            val s = FfiCore.get(context).indexStatus()
            IndexStatusUi(
                installed = s.installed,
                shards = s.shards.toInt(),
                records = s.records.toLong(),
                bytes = s.bytes.toLong(),
                generatedAt = s.generatedAt,
            )
        }
    }

    /** Mengantrekan shard baru lewat antrean unduhan (F45); pemasangan dilakukan [DownloadWorker]. */
    override suspend fun update(): Result<Unit> = withContext(Dispatchers.IO) {
        runCatching { FfiCore.get(context).indexUpdate(emptyList()) }.map { }
    }

    override suspend fun removeAll(): Result<Unit> = withContext(Dispatchers.IO) {
        runCatching { FfiCore.get(context).indexRemoveAll() }.map { }
    }
}

class FfiShareRepository(private val context: Context) : ShareRepository {
    override suspend fun export(): Result<ShareExport> = withContext(Dispatchers.IO) {
        runCatching {
            val e = FfiCore.get(context).shareExport()
            ShareExport(bytes = e.bytes, frames = e.frames)
        }
    }

    override suspend fun preview(bytes: ByteArray): Result<SharePreviewUi> = withContext(Dispatchers.IO) {
        runCatching {
            SharePreviewUi(FfiCore.get(context).sharePreview(bytes).map { it.domain to it.items.toInt() })
        }
    }

    override suspend fun importBytes(bytes: ByteArray): Result<Int> = withContext(Dispatchers.IO) {
        runCatching { FfiCore.get(context).shareImport(bytes).toInt() }
    }

    override fun newQrSession(): QrSession = FfiQrSession(FfiQrScanner.start())
}

/** Membungkus perakit QR FFI ke antarmuka sesi pindai Kotlin. */
private class FfiQrSession(private val scanner: FfiQrScanner) : QrSession {
    override fun push(frame: String): ScanProgress =
        when (val p = scanner.push(frame)) {
            is FfiQrProgress.Partial -> ScanProgress.Partial(p.received.toInt(), p.total.toInt())
            is FfiQrProgress.Complete -> ScanProgress.Complete(p.bytes)
        }
}

/** Repositori FFI untuk layar, diingat per konteks agar tidak dibuat ulang setiap komposisi. */
@Composable
fun ffiGlossaryRepository(): GlossaryRepository {
    val context = LocalContext.current
    return remember(context) { FfiGlossaryRepository(context) }
}

@Composable
fun ffiIndexRepository(): IndexRepository {
    val context = LocalContext.current
    return remember(context) { FfiIndexRepository(context) }
}

@Composable
fun ffiShareRepository(): ShareRepository {
    val context = LocalContext.current
    return remember(context) { FfiShareRepository(context) }
}
