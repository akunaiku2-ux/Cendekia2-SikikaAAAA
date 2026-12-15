package app.cendekia.platform.glossary

import app.cendekia.platform.core.ffiGlossaryRepository
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import app.cendekia.platform.R
import kotlinx.coroutines.launch

/** Satu entri kamus. `source` dan `date` wajib ada (F33: tidak ada istilah tanpa sumber). */
data class GlossaryHit(
    val term: String,
    val translation: String,
    val source: String,
    val date: String,
)

/** Pencarian glosarium luring (F33). Implementasi nyata membaca `GlossaryApi` lewat FFI. */
interface GlossaryRepository {
    suspend fun search(query: String): Result<List<GlossaryHit>>
}

object UnwiredGlossaryRepository : GlossaryRepository {
    override suspend fun search(query: String): Result<List<GlossaryHit>> =
        Result.failure(IllegalStateException("glosarium belum tersambung"))
}

@Composable
fun GlossaryContent(repo: GlossaryRepository = ffiGlossaryRepository()) {
    val scope = rememberCoroutineScope()
    var query by remember { mutableStateOf("") }
    var hits by remember { mutableStateOf<List<GlossaryHit>>(emptyList()) }
    var messageRes by remember { mutableStateOf<Int?>(R.string.plat_glossary_hint) }

    Column(
        modifier = Modifier.fillMaxSize().padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        OutlinedTextField(
            value = query,
            onValueChange = { query = it },
            label = { Text(stringResource(R.string.plat_glossary_query)) },
            singleLine = true,
            modifier = Modifier.fillMaxWidth(),
        )
        Button(
            enabled = query.isNotBlank(),
            onClick = {
                scope.launch {
                    repo.search(query.trim()).fold(
                        onSuccess = {
                            hits = it
                            messageRes = if (it.isEmpty()) R.string.plat_glossary_no_result else null
                        },
                        onFailure = {
                            hits = emptyList()
                            messageRes = R.string.plat_glossary_unavailable
                        },
                    )
                }
            },
        ) { Text(stringResource(R.string.plat_glossary_search)) }
        messageRes?.let { Text(stringResource(it), style = MaterialTheme.typography.bodyMedium) }
        LazyColumn(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            items(hits) { hit ->
                Column {
                    Text(hit.term, style = MaterialTheme.typography.titleSmall)
                    Text(hit.translation, style = MaterialTheme.typography.bodyMedium)
                    Text(
                        stringResource(R.string.plat_glossary_source, hit.source, hit.date),
                        style = MaterialTheme.typography.bodySmall,
                    )
                }
            }
        }
    }
}
