package app.cendekia.platform.core

import android.content.Context
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalContext
import app.cendekia.platform.keys.SecretVault
import app.cendekia.platform.keys.ServiceKeyId
import app.cendekia.platform.privacy.PrivacyRepository
import app.cendekia.platform.privacy.TrafficUi
import app.cendekia.platform.privacy.WipeUi
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File

/** Layar Privasi lewat FFI. Hapus data juga menghapus kunci layanan di Android Keystore (tidak dikelola inti). */
class FfiPrivacyRepository(private val context: Context) : PrivacyRepository {
    override suspend fun traffic(): Result<List<TrafficUi>> = withContext(Dispatchers.IO) {
        runCatching { FfiCore.get(context).traffic().map { TrafficUi(it.host, it.bytes.toLong()) } }
    }

    override suspend fun exportArchive(): Result<File> = withContext(Dispatchers.IO) {
        runCatching { File(FfiCore.get(context).exportData().path) }
    }

    override suspend fun wipe(confirm: String): Result<WipeUi> = withContext(Dispatchers.IO) {
        runCatching {
            val report = FfiCore.get(context).wipeAll(confirm)
            val vault = SecretVault(context)
            ServiceKeyId.entries.forEach { vault.delete(it.id) }
            WipeUi(wiped = report.wiped.size, failed = report.failed)
        }
    }
}

@Composable
fun ffiPrivacyRepository(): PrivacyRepository {
    val context = LocalContext.current
    return remember(context) { FfiPrivacyRepository(context.applicationContext) }
}
