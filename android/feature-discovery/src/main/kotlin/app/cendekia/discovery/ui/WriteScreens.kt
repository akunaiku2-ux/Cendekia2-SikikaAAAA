package app.cendekia.discovery.ui

import androidx.compose.foundation.layout.Column
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.res.stringResource
import androidx.navigation.NavController
import app.cendekia.discovery.R
import app.cendekia.discovery.data.AuthorCandidateUi
import app.cendekia.discovery.data.DiscoveryRepository
import app.cendekia.discovery.data.GapCellUi
import app.cendekia.discovery.data.SimilarTitleUi
import kotlinx.coroutines.launch

/** F28 — Pencari celah penelitian (entri Hub Tulis): grid topik × dimensi, sel nol ditandai. */
@Composable
fun GapScreen(repo: DiscoveryRepository, nav: NavController) {
    val scope = rememberCoroutineScope()
    var topic by remember { mutableStateOf("") }
    var cells by remember { mutableStateOf<List<GapCellUi>>(emptyList()) }
    var errorText by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }

    ToolScreen(
        title = stringResource(R.string.disc_hub_gap_title),
        nav = nav,
        input = topic,
        onInput = { topic = it },
        inputLabel = R.string.disc_topic_hint,
        errorText = errorText,
        runEnabled = !busy,
        onRun = {
            busy = true
            scope.launch {
                repo.gapGrid(topic.trim()).fold(
                    onSuccess = {
                        cells = it
                        errorText = null
                    },
                    onFailure = { errorText = it.message },
                )
                busy = false
            }
        },
    ) {
        items(cells.size) { i ->
            val c = cells[i]
            Column {
                Text(text = "${c.row} × ${c.col}", style = MaterialTheme.typography.bodyMedium)
                val countText = c.count.toString()
                val suffix = if (c.gap) " · " + stringResource(R.string.disc_gap_note) else ""
                Text(text = countText + suffix, style = MaterialTheme.typography.bodySmall)
            }
        }
    }
}

/** F29 — Pemeriksa kebaruan judul (entri Hub Tulis); istilah "kemiripan", bukan plagiat. */
@Composable
fun NoveltyScreen(repo: DiscoveryRepository, nav: NavController) {
    val scope = rememberCoroutineScope()
    var input by remember { mutableStateOf("") }
    var rows by remember { mutableStateOf<List<SimilarTitleUi>>(emptyList()) }
    var errorText by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }

    ToolScreen(
        title = stringResource(R.string.disc_hub_novelty_title),
        nav = nav,
        input = input,
        onInput = { input = it },
        inputLabel = R.string.disc_title_hint,
        errorText = errorText,
        runEnabled = !busy,
        onRun = {
            busy = true
            scope.launch {
                repo.novelty(input.trim()).fold(
                    onSuccess = {
                        rows = it
                        errorText = null
                    },
                    onFailure = { errorText = it.message },
                )
                busy = false
            }
        },
    ) {
        if (rows.isNotEmpty()) {
            item { Text(stringResource(R.string.disc_novelty_similar), style = MaterialTheme.typography.titleSmall) }
        }
        items(rows.size) { i ->
            val r = rows[i]
            Column {
                Text(text = r.title, style = MaterialTheme.typography.bodyMedium)
                val meta = listOfNotNull(r.campus, r.year?.toString()).joinToString(" · ")
                val sim = stringResource(R.string.disc_similarity, r.similarity)
                Text(
                    text = listOf(meta, sim).filter { it.isNotBlank() }.joinToString(" · "),
                    style = MaterialTheme.typography.bodySmall,
                )
            }
        }
    }
}

/** F32 — Calon pembimbing, penguji, dan kolaborator (entri Hub Tulis). */
@Composable
fun SupervisorScreen(repo: DiscoveryRepository, nav: NavController) {
    val scope = rememberCoroutineScope()
    val uriHandler = LocalUriHandler.current
    var topic by remember { mutableStateOf("") }
    var authors by remember { mutableStateOf<List<AuthorCandidateUi>>(emptyList()) }
    var errorText by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }

    ToolScreen(
        title = stringResource(R.string.disc_hub_supervisor_title),
        nav = nav,
        input = topic,
        onInput = { topic = it },
        inputLabel = R.string.disc_topic_hint,
        errorText = errorText,
        runEnabled = !busy,
        onRun = {
            busy = true
            scope.launch {
                repo.supervisors(topic.trim()).fold(
                    onSuccess = {
                        authors = it
                        errorText = null
                    },
                    onFailure = { errorText = it.message },
                )
                busy = false
            }
        },
    ) {
        items(authors.size) { i ->
            val a = authors[i]
            Column {
                Text(text = a.name, style = MaterialTheme.typography.titleSmall)
                val meta = listOfNotNull(a.affiliation, a.country).joinToString(" · ")
                if (meta.isNotBlank()) Text(text = meta, style = MaterialTheme.typography.bodySmall)
                if (a.topics.isNotEmpty()) Text(text = a.topics.joinToString(", "), style = MaterialTheme.typography.bodySmall)
                a.works.take(3).forEach { w -> Text(text = w, style = MaterialTheme.typography.bodySmall) }
                a.orcid?.let { id ->
                    TextButton(onClick = { uriHandler.openUri("https://orcid.org/$id") }) {
                        Text(stringResource(R.string.disc_supervisor_orcid) + " " + id)
                    }
                }
                val sinta = a.sintaUrl?.takeIf { it.startsWith("https://") || it.startsWith("http://") }
                if (sinta != null) {
                    TextButton(onClick = { uriHandler.openUri(sinta) }) {
                        Text(stringResource(R.string.disc_supervisor_sinta))
                    }
                }
            }
        }
    }
}
