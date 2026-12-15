package app.cendekia.platform.keys

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import app.cendekia.platform.R
import app.cendekia.platform.core.ffiConnectionTester
import kotlinx.coroutines.launch

/** Uji koneksi per layanan lewat `CendekiaCore` (FFI, memakai `cendekia-net`). */
interface ConnectionTester {
    suspend fun test(key: ServiceKeyId, value: String): Result<Unit>
}

/** Layanan menolak kunci (HTTP 401/403). */
class KeyRejectedException : Exception("kunci ditolak layanan")

/** Layanan tidak dapat dihubungi, atau tidak punya uji otomatis. */
class KeyTestUnavailableException(message: String) : Exception(message)

/** Layar "Kunci & akun layanan" (F57). Nilai kunci tidak pernah ditampilkan kembali setelah disimpan. */
@Composable
fun KeysContent(tester: ConnectionTester = ffiConnectionTester()) {
    val context = LocalContext.current
    val vault = remember { SecretVault(context.applicationContext) }
    LazyColumn(
        contentPadding = PaddingValues(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        item {
            Text(
                text = stringResource(R.string.plat_keys_intro),
                style = MaterialTheme.typography.bodyMedium,
            )
        }
        items(ServiceKeyId.entries) { key ->
            KeyRow(key = key, vault = vault, tester = tester)
        }
    }
}

@Composable
private fun KeyRow(key: ServiceKeyId, vault: SecretVault, tester: ConnectionTester) {
    val scope = rememberCoroutineScope()
    val uriHandler = LocalUriHandler.current
    var input by remember(key) { mutableStateOf("") }
    var saved by remember(key) { mutableStateOf(vault.has(key.id)) }
    var statusRes by remember(key) { mutableStateOf<Int?>(null) }

    Column(modifier = Modifier.fillMaxWidth()) {
        Text(text = stringResource(key.label), style = MaterialTheme.typography.titleSmall)
        Text(
            text = stringResource(if (saved) R.string.plat_keys_saved else R.string.plat_keys_not_saved),
            style = MaterialTheme.typography.bodySmall,
        )
        OutlinedTextField(
            value = input,
            onValueChange = { input = it },
            label = { Text(stringResource(key.label)) },
            singleLine = true,
            visualTransformation = PasswordVisualTransformation(),
            modifier = Modifier.fillMaxWidth(),
        )
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Button(
                enabled = input.isNotBlank(),
                onClick = {
                    runCatching { vault.put(key.id, input.trim()) }
                        .onSuccess {
                            input = ""
                            saved = true
                            statusRes = null
                        }
                        .onFailure { statusRes = R.string.plat_keys_save_failed }
                },
            ) { Text(stringResource(R.string.plat_keys_save)) }
            OutlinedButton(
                enabled = saved,
                onClick = {
                    vault.delete(key.id)
                    saved = false
                    statusRes = null
                },
            ) { Text(stringResource(R.string.plat_keys_delete)) }
            OutlinedButton(
                enabled = saved,
                onClick = {
                    val value = runCatching { vault.get(key.id) }.getOrNull()
                    if (value == null) {
                        statusRes = R.string.plat_keys_read_failed
                        return@OutlinedButton
                    }
                    scope.launch {
                        statusRes = tester.test(key, value).fold(
                            onSuccess = { R.string.plat_keys_test_ok },
                            onFailure = {
                                when (it) {
                                    is KeyRejectedException -> R.string.plat_keys_test_rejected
                                    is KeyTestUnavailableException -> R.string.plat_keys_test_not_testable
                                    else -> R.string.plat_keys_test_unavailable
                                }
                            },
                        )
                    }
                },
            ) { Text(stringResource(R.string.plat_keys_test)) }
        }
        key.signupUrl?.let { url ->
            TextButton(onClick = { uriHandler.openUri(url) }) {
                Text(stringResource(R.string.plat_keys_signup))
            }
        }
        statusRes?.let { Text(text = stringResource(it), style = MaterialTheme.typography.bodySmall) }
    }
}
