package app.cendekia.platform.index

import android.text.format.Formatter
import app.cendekia.platform.core.ffiIndexRepository
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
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
import kotlinx.coroutines.launch

/** Ringkasan indeks statis terpasang (F56). Diisi dari `IndexInstaller` lewat FFI. */
data class IndexStatusUi(
    val installed: Boolean,
    val shards: Int,
    val records: Long,
    val bytes: Long,
    val generatedAt: String?,
)

interface IndexRepository {
    suspend fun status(): Result<IndexStatusUi>
    suspend fun update(): Result<Unit>
    suspend fun removeAll(): Result<Unit>
}

object UnwiredIndexRepository : IndexRepository {
    private val unavailable = IllegalStateException("indeks belum tersambung")
    override suspend fun status(): Result<IndexStatusUi> = Result.failure(unavailable)
    override suspend fun update(): Result<Unit> = Result.failure(unavailable)
    override suspend fun removeAll(): Result<Unit> = Result.failure(unavailable)
}

@Composable
fun IndexContent(repo: IndexRepository = ffiIndexRepository()) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var state by remember { mutableStateOf<IndexStatusUi?>(null) }
    var messageRes by remember { mutableStateOf<Int?>(null) }

    fun refresh() {
        scope.launch {
            repo.status().fold(
                onSuccess = {
                    state = it
                    messageRes = null
                },
                onFailure = {
                    state = null
                    messageRes = R.string.plat_index_unavailable
                },
            )
        }
    }

    LaunchedEffect(Unit) { refresh() }

    Column(
        modifier = Modifier.fillMaxSize().padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        val current = state
        if (current != null) {
            if (current.installed) {
                Text(
                    stringResource(
                        R.string.plat_index_installed,
                        current.shards,
                        current.records,
                        Formatter.formatShortFileSize(context, current.bytes),
                    ),
                    style = MaterialTheme.typography.bodyMedium,
                )
                current.generatedAt?.let {
                    Text(
                        stringResource(R.string.plat_index_generated, it),
                        style = MaterialTheme.typography.bodySmall,
                    )
                }
            } else {
                Text(stringResource(R.string.plat_index_not_installed), style = MaterialTheme.typography.bodyMedium)
            }
        }
        messageRes?.let { Text(stringResource(it), style = MaterialTheme.typography.bodyMedium) }
        Button(
            onClick = {
                scope.launch {
                    repo.update().fold(
                        onSuccess = { messageRes = R.string.plat_index_update_queued },
                        onFailure = { messageRes = R.string.plat_index_update_unavailable },
                    )
                }
            },
        ) { Text(stringResource(R.string.plat_index_update)) }
        OutlinedButton(
            enabled = current?.installed == true,
            onClick = {
                scope.launch {
                    repo.removeAll().fold(
                        onSuccess = {
                            messageRes = R.string.plat_index_removed
                            refresh()
                        },
                        onFailure = { messageRes = R.string.plat_index_update_unavailable },
                    )
                }
            },
        ) { Text(stringResource(R.string.plat_index_remove)) }
    }
}
