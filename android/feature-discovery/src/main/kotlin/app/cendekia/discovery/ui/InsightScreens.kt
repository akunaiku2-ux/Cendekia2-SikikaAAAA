package app.cendekia.discovery.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.navigation.NavController
import app.cendekia.discovery.DiscoveryRoutes
import app.cendekia.discovery.R
import app.cendekia.discovery.data.CitationContextReportUi
import app.cendekia.discovery.data.CitationMapUi
import app.cendekia.discovery.data.CitationNodeUi
import app.cendekia.discovery.data.DiscoveryRepository

/**
 * F22 — Peta sitasi (`discovery/citation-map/{id}`): daftar node + sorotan artikel fondasi dan
 * penghubung. `ForceGraph` belum tersedia di `core-ui` (handoff `to-a1_missing-chart-composables`),
 * jadi tata letak `cendekia-graphlayout` tidak digambar; node ditampilkan sebagai daftar terurut
 * dengan tahun, sitasi, status OA/retraksi, dan ketuk → detail rekaman.
 */
@Composable
fun CitationMapScreen(repo: DiscoveryRepository, nav: NavController, recordId: String) {
    var map by remember { mutableStateOf<CitationMapUi?>(null) }
    var errorText by remember { mutableStateOf<String?>(null) }

    LaunchedEffect(recordId) {
        repo.citationMap(recordId, 60).fold(
            onSuccess = {
                map = it
                errorText = null
            },
            onFailure = { errorText = it.message },
        )
    }

    LazyColumn(
        contentPadding = PaddingValues(16.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        item {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                TextButton(onClick = { nav.popBackStack() }) { Text(stringResource(R.string.disc_back)) }
                Text(
                    text = stringResource(R.string.disc_hub_citation_map_title),
                    style = MaterialTheme.typography.titleLarge,
                )
            }
        }
        val m = map
        if (m == null) {
            item {
                if (errorText != null) {
                    Text(
                        text = stringResource(R.string.disc_service_error, errorText.orEmpty()),
                        color = MaterialTheme.colorScheme.error,
                        style = MaterialTheme.typography.bodySmall,
                    )
                } else {
                    Text(stringResource(R.string.disc_loading), style = MaterialTheme.typography.bodySmall)
                }
            }
            return@LazyColumn
        }
        item {
            Text(text = m.seedTitle, style = MaterialTheme.typography.titleMedium)
            Text(
                text = stringResource(R.string.disc_citation_map_counts, m.nodes.size, m.edges.size),
                style = MaterialTheme.typography.bodySmall,
            )
            if (m.note.isNotBlank()) ToolNote(m.note)
            Text(
                text = stringResource(R.string.disc_citation_map_graph_pending),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        val highlighted = m.nodes.filter { it.foundation || it.connector }
        if (highlighted.isNotEmpty()) {
            item {
                Text(
                    text = stringResource(R.string.disc_citation_map_highlight),
                    style = MaterialTheme.typography.titleSmall,
                )
            }
            items(highlighted.size) { i ->
                CitationNodeRow(highlighted[i], onOpen = {
                    nav.navigate(DiscoveryRoutes.record(highlighted[i].id))
                })
            }
        }
        item {
            Text(
                text = stringResource(R.string.disc_citation_map_nodes),
                style = MaterialTheme.typography.titleSmall,
            )
        }
        items(m.nodes.size) { i ->
            val node = m.nodes[i]
            if (!node.foundation && !node.connector) {
                CitationNodeRow(node, onOpen = { nav.navigate(DiscoveryRoutes.record(node.id)) })
            }
        }
    }
}

@Composable
private fun CitationNodeRow(node: CitationNodeUi, onOpen: () -> Unit) {
    Column(modifier = Modifier.fillMaxWidth()) {
        TextButton(onClick = onOpen) {
            Text(text = node.title.ifBlank { node.id }, style = MaterialTheme.typography.bodyMedium)
        }
        val meta = listOfNotNull(
            node.year?.toString(),
            node.citations?.let { stringResource(R.string.disc_badge_citations, it) },
            if (node.isOpen) stringResource(R.string.disc_access_open) else null,
            if (node.isRetracted) stringResource(R.string.disc_retracted_label) else null,
            if (node.foundation) stringResource(R.string.disc_citation_map_foundation) else null,
            if (node.connector) stringResource(R.string.disc_citation_map_connector) else null,
        ).joinToString(" · ")
        if (meta.isNotBlank()) {
            Text(text = meta, style = MaterialTheme.typography.bodySmall)
        }
    }
}

/**
 * F23 — Konteks sitasi (`discovery/citation-context/{id}`): kutipan kalimat dari artikel pengutip
 * beserta label intent Indonesia. Bila Semantic Scholar tidak tersedia, `message` ditampilkan apa
 * adanya.
 */
@Composable
fun CitationContextScreen(repo: DiscoveryRepository, nav: NavController, recordId: String) {
    var report by remember { mutableStateOf<CitationContextReportUi?>(null) }
    var errorText by remember { mutableStateOf<String?>(null) }

    LaunchedEffect(recordId) {
        repo.citationContexts(recordId).fold(
            onSuccess = {
                report = it
                errorText = null
            },
            onFailure = { errorText = it.message },
        )
    }

    LazyColumn(
        contentPadding = PaddingValues(16.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        item {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                TextButton(onClick = { nav.popBackStack() }) { Text(stringResource(R.string.disc_back)) }
                Text(
                    text = stringResource(R.string.disc_hub_citation_context_title),
                    style = MaterialTheme.typography.titleLarge,
                )
            }
        }
        val r = report
        if (r == null) {
            item {
                if (errorText != null) {
                    Text(
                        text = stringResource(R.string.disc_service_error, errorText.orEmpty()),
                        color = MaterialTheme.colorScheme.error,
                        style = MaterialTheme.typography.bodySmall,
                    )
                } else {
                    Text(stringResource(R.string.disc_loading), style = MaterialTheme.typography.bodySmall)
                }
            }
            return@LazyColumn
        }
        if (!r.message.isNullOrBlank()) {
            item { ToolNote(r.message.orEmpty()) }
        }
        if (r.contexts.isEmpty()) {
            item { ToolNote(stringResource(R.string.disc_citation_context_empty)) }
        }
        items(r.contexts.size) { i ->
            val c = r.contexts[i]
            Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(text = c.citingTitle, style = MaterialTheme.typography.titleSmall)
                val meta = listOfNotNull(
                    c.citingYear?.toString(),
                    c.citingDoi,
                    if (c.influential) stringResource(R.string.disc_citation_context_influential) else null,
                ).joinToString(" · ")
                if (meta.isNotBlank()) Text(text = meta, style = MaterialTheme.typography.bodySmall)
                if (c.intents.isNotEmpty()) {
                    Text(
                        text = stringResource(R.string.disc_citation_context_intents, c.intents.joinToString(", ")),
                        style = MaterialTheme.typography.labelSmall,
                    )
                }
                c.quotes.forEach { quote ->
                    Text(text = "“$quote”", style = MaterialTheme.typography.bodyMedium)
                }
            }
        }
    }
}
