package app.cendekia.platform.core

import android.content.Context
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalContext
import app.cendekia.platform.keys.ConnectionTester
import app.cendekia.platform.keys.KeyRejectedException
import app.cendekia.platform.keys.KeyTestUnavailableException
import app.cendekia.platform.keys.ServiceKeyId
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import uniffi.cendekia_ffi.FfiKeyTest

/** Uji koneksi kunci lewat FFI. Kunci hanya berpindah ke inti; tidak pernah dicatat. */
class FfiConnectionTester(private val context: Context) : ConnectionTester {
    override suspend fun test(key: ServiceKeyId, value: String): Result<Unit> = withContext(Dispatchers.IO) {
        runCatching { FfiCore.get(context).keysTest(key.id, value) }.fold(
            onSuccess = { outcome ->
                when (outcome) {
                    FfiKeyTest.VALID -> Result.success(Unit)
                    FfiKeyTest.REJECTED -> Result.failure(KeyRejectedException())
                    FfiKeyTest.UNAVAILABLE -> Result.failure(KeyTestUnavailableException("tidak tersedia"))
                    FfiKeyTest.NOT_TESTABLE -> Result.failure(KeyTestUnavailableException("tidak dapat diuji"))
                }
            },
            onFailure = { Result.failure(it) },
        )
    }
}

@Composable
fun ffiConnectionTester(): ConnectionTester {
    val context = LocalContext.current
    return remember(context) { FfiConnectionTester(context.applicationContext) }
}
