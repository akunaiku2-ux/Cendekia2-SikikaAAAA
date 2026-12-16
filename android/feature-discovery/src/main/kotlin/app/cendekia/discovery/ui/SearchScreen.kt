package app.cendekia.discovery.ui

import android.net.Uri
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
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
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.navigation.NavController
import app.cendekia.coreui.components.EmptyState
import app.cendekia.coreui.components.discovery.AccessStatus
import app.cendekia.coreui.components.discovery.BadgeKind
import app.cendekia.coreui.components.discovery.BadgeUi
import app.cendekia.coreui.components.discovery.RecordCard
import app.cendekia.coreui.components.discovery.RecordCardUi
import app.cendekia.coreui.components.discovery.RetractionLevel
import app.cendekia.discovery.DiscoveryRoutes
import app.cendekia.discovery.DiscoveryRuntime
import app.cendekia.discovery.R
import app.cendekia.discovery.data.DiscoveryRecordUi
import app.cendekia.discovery.data.DiscoveryRepository
import app.cendekia.discovery.data.SearchMode
import app.cendekia.discovery.data.SearchResultUi
import app.cendekia.discovery.data.SearchSort
import app.cendekia.discovery.data.SourceStatusUi
import kotlinx.coroutines.launch

private data class ModeTab(val mode: SearchMode, val label: Int)

private val MODE_TABS = listOf(
    ModeTab(SearchMode.All, R.string.disc_mode_all),
    ModeTab(SearchMode.Article, R.string.disc_mode_article),
    ModeTab(SearchMode.Book, R.string.disc_mode_book),
    ModeTab(SearchMode.Dataset, R.string.disc_mode_dataset),
    ModeTab(SearchMode.Thesis, R.string.disc_mode_thesis),
    ModeTab(SearchMode.Regulation, R.string.disc_mode_regulation),
)

private data class SortTab(val sort: SearchSort, val label: Int)

private val SORT_TABS = listOf(
    SortTab(SearchSort.Relevance, R.string.disc_sort_relevance),
    SortTab(SearchSort.Newest, R.string.disc_sort_newest),
    SortTab(SearchSort.MostCited, R.string.disc_sort_cited),
)

/** Tab Cari (F01–F09, F14, F43): kotak kueri, sub-mode, filter, hasil, simpan cari. */
@Composable
fun SearchScreen(repo: DiscoveryRepository, nav: NavController) {
    val scope = rememberCoroutineScope()
    val uriHandler = LocalUriHandler.current
    var query by remember { mutableStateOf("") }
    var mode by remember { mutableStateOf(SearchMode.All.name) }
    var sort by remember { mutableStateOf(SearchSort.Relevance.name) }
    var oaOnly by remember { mutableStateOf(false) }
    var expand by remember { mutableStateOf(true) }
    var yearFrom by remember { mutableStateOf("") }
    var yearTo by remember { mutableStateOf("") }
    var result by remember { mutableStateOf<SearchResultUi?>(null) }
    var history by remember { mutableStateOf(listOf<String>()) }
    var saved by remember { mutableStateOf(listOf<String>()) }
    var errorText by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    var page by remember { mutableStateOf(0) }
    var thesisIndex by remember { mutableStateOf<Boolean?>(null) }
    val selectedMode = SearchMode.valueOf(mode)

    LaunchedEffect(selectedMode) {
        if (selectedMode == SearchMode.Thesis) {
            repo.thesisIndexInstalled().onSuccess { thesisIndex = it }
        }
    }
    val selectedSort = SearchSort.valueOf(sort)

    fun loadPage(text: String, pageNo: Int, append: Boolean) {
        val trimmed = text.trim()
        if (trimmed.isEmpty()) return
        busy = true
        scope.launch {
            repo.search(
                query = trimmed,
                mode = selectedMode,
                oaOnly = oaOnly,
                yearFrom = yearFrom.toIntOrNull(),
                yearTo = yearTo.toIntOrNull(),
                sort = selectedSort,
                expandCrossLang = expand,
                page = pageNo,
            ).fold(
                onSuccess = { fresh ->
                    val old = result
                    result = if (append && old != null) {
                        fresh.copy(records = old.records + fresh.records)
                    } else {
                        fresh
                    }
                    page = pageNo
                    errorText = null
                },
                onFailure = {
                    if (!append) result = null
                    errorText = it.message
                },
            )
            if (!append) repo.history().onSuccess { history = it }
            busy = false
        }
    }

    fun runSearch(text: String) {
        page = 0
        loadPage(text, 0, append = false)
    }

    LaunchedEffect(Unit) {
        repo.history().onSuccess { history = it }
        repo.savedSearches().onSuccess { saved = it.map { s -> s.query } }
        val pending = DiscoveryRuntime.takePendingQuery()
        if (pending != null) {
            query = pending
            runSearch(pending)
        }
    }

    LazyColumn(
        contentPadding = PaddingValues(16.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        item {
            OutlinedTextField(
                value = query,
                onValueChange = { query = it },
                modifier = Modifier.fillMaxWidth(),
                label = { Text(stringResource(R.string.disc_search_hint)) },
                singleLine = true,
            )
        }
        item {
            Row(
                modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                MODE_TABS.forEach { tab ->
                    val label = stringResource(tab.label)
                    if (tab.mode == selectedMode) {
                        Button(onClick = { mode = tab.mode.name }) { Text(label) }
                    } else {
                        OutlinedButton(onClick = { mode = tab.mode.name }) { Text(label) }
                    }
                }
            }
        }
        item {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedButton(onClick = { oaOnly = !oaOnly }) {
                    Text(stringResource(if (oaOnly) R.string.disc_filter_oa_on else R.string.disc_filter_oa_off))
                }
                OutlinedTextField(
                    value = yearFrom,
                    onValueChange = { yearFrom = it.filter(Char::isDigit).take(4) },
                    modifier = Modifier.weight(1f),
                    label = { Text(stringResource(R.string.disc_filter_year_from)) },
                    singleLine = true,
                )
                OutlinedTextField(
                    value = yearTo,
                    onValueChange = { yearTo = it.filter(Char::isDigit).take(4) },
                    modifier = Modifier.weight(1f),
                    label = { Text(stringResource(R.string.disc_filter_year_to)) },
                    singleLine = true,
                )
            }
        }
        item {
            Row(
                modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                SORT_TABS.forEach { tab ->
                    val label = stringResource(tab.label)
                    if (tab.sort == selectedSort) {
                        Button(onClick = { sort = tab.sort.name }) { Text(label) }
                    } else {
                        OutlinedButton(onClick = { sort = tab.sort.name }) { Text(label) }
                    }
                }
            }
        }
        item {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Button(enabled = query.isNotBlank() && !busy, onClick = { runSearch(query) }) {
                    Text(stringResource(R.string.disc_action_search))
                }
                OutlinedButton(
                    enabled = query.isNotBlank() && !busy,
                    onClick = {
                        val trimmed = query.trim()
                        scope.launch {
                            repo.saveSearch(trimmed, null).fold(
                                onSuccess = { saved = (saved + trimmed).distinct() },
                                onFailure = { errorText = it.message },
                            )
                        }
                    },
                ) { Text(stringResource(R.string.disc_save_search)) }
            }
        }
        if (selectedMode == SearchMode.Thesis && thesisIndex == false) {
            item {
                ToolNote(stringResource(R.string.disc_thesis_index_missing))
            }
        }
        errorText?.let { msg ->
            item {
                Text(
                    text = stringResource(R.string.disc_service_error, msg.orEmpty()),
                    color = MaterialTheme.colorScheme.error,
                    style = MaterialTheme.typography.bodySmall,
                )
            }
        }
        val current = result
        if (current != null) {
            current.expandedQuery?.let { expanded ->
                item {
                    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        Text(
                            text = stringResource(R.string.disc_expanded, expanded),
                            style = MaterialTheme.typography.bodySmall,
                        )
                        OutlinedButton(onClick = {
                            expand = !expand
                            runSearch(query)
                        }) {
                            Text(stringResource(if (expand) R.string.disc_expand_off else R.string.disc_expand_on))
                        }
                    }
                }
            }
            item { SourceStatusRow(current.statuses) }
            item {
                Row(
                    modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    val q = Uri.encode(query.trim())
                    OutlinedButton(onClick = {
                        uriHandler.openUri("https://sinta.kemdiktisaintek.go.id/journals?q=$q")
                    }) { Text(stringResource(R.string.disc_link_sinta)) }
                    OutlinedButton(onClick = {
                        uriHandler.openUri("https://garuda.kemdiktisaintek.go.id/documents?q=$q")
                    }) { Text(stringResource(R.string.disc_link_garuda)) }
                }
            }
            if (current.records.isEmpty()) {
                item { EmptyState(stringResource(R.string.disc_no_results)) }
            }
            items(current.records.size) { i ->
                val rec = current.records[i]
                ResultCard(rec, onOpen = { nav.navigate(DiscoveryRoutes.record(rec.id)) })
            }
            val rest = current.total - current.records.size
            if (rest > 0) {
                item {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text(
                            text = stringResource(R.string.disc_more_results, rest),
                            style = MaterialTheme.typography.bodySmall,
                        )
                        OutlinedButton(
                            enabled = !busy,
                            onClick = { loadPage(query, page + 1, append = true) },
                        ) { Text(stringResource(R.string.disc_load_more)) }
                    }
                }
            }
        } else if (query.isBlank() && selectedMode == SearchMode.Regulation) {
            item {
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    TextButton(onClick = { uriHandler.openUri("https://peraturan.bpk.go.id/Search?search=") }) {
                        Text(stringResource(R.string.disc_regulation_bpk))
                    }
                    TextButton(onClick = { uriHandler.openUri("https://jdihn.go.id/home") }) {
                        Text(stringResource(R.string.disc_regulation_jdihn))
                    }
                }
            }
        } else if (query.isBlank()) {
            if (history.isNotEmpty()) {
                item { Text(stringResource(R.string.disc_history_title), style = MaterialTheme.typography.titleMedium) }
                items(history.mapIndexed { i, h -> "h$i" to h }) { (_, h) ->
                    TextButton(onClick = {
                        query = h
                        runSearch(h)
                    }) { Text(h, maxLines = 1, overflow = TextOverflow.Ellipsis) }
                }
            }
            if (saved.isNotEmpty()) {
                item { Text(stringResource(R.string.disc_saved_title), style = MaterialTheme.typography.titleMedium) }
                items(saved.mapIndexed { i, s -> "s$i" to s }) { (_, s) ->
                    TextButton(onClick = {
                        query = s
                        runSearch(s)
                    }) { Text(s, maxLines = 1, overflow = TextOverflow.Ellipsis) }
                }
            }
        }
    }
}

@Composable
private fun SourceStatusRow(statuses: List<SourceStatusUi>) {
    if (statuses.isEmpty()) return
    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
        Text(stringResource(R.string.disc_status_title), style = MaterialTheme.typography.labelMedium)
        Row(
            modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            statuses.forEach { st ->
                val base = if (st.ok) {
                    stringResource(R.string.disc_source_ok, st.source)
                } else {
                    stringResource(R.string.disc_source_fail, st.source)
                }
                val extra = when {
                    st.ok && st.count != null -> " · " + stringResource(R.string.disc_source_count, st.count)
                    !st.ok && st.reason != null -> " · ${st.reason}"
                    else -> ""
                }
                Text(
                    text = base + extra,
                    style = MaterialTheme.typography.labelSmall,
                    color = if (st.ok) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.error,
                )
            }
        }
    }
}

@Composable
private fun ResultCard(rec: DiscoveryRecordUi, onOpen: () -> Unit) {
    val badges = rec.badges.map { BadgeUi(it, BadgeKind.Kind) } +
        (if (rec.oa) listOf(BadgeUi(stringResource(R.string.disc_badge_oa), BadgeKind.OpenAccess)) else emptyList()) +
        (rec.citationCount?.let {
            listOf(BadgeUi(stringResource(R.string.disc_badge_citations, it), BadgeKind.Citations))
        } ?: emptyList())
    val yearVenue = listOfNotNull(rec.year?.toString(), rec.venue, rec.kind).joinToString(" · ").ifBlank { null }
    val retraction = when {
        !rec.isRetracted -> null
        rec.badges.any { it.contains("koreksi", ignoreCase = true) } -> RetractionLevel.Correction
        rec.badges.any { it.contains("concern", ignoreCase = true) || it.contains("perhatian", ignoreCase = true) } ->
            RetractionLevel.ExpressionOfConcern
        else -> RetractionLevel.Retracted
    }
    val retractTitle = when (retraction) {
        RetractionLevel.Correction -> stringResource(R.string.disc_corrected_label)
        RetractionLevel.ExpressionOfConcern -> stringResource(R.string.disc_concern_label)
        else -> stringResource(R.string.disc_retracted_label)
    }
    RecordCard(
        record = RecordCardUi(
            id = rec.id,
            title = rec.title,
            authors = rec.authors,
            yearVenue = yearVenue,
            badges = badges,
            retraction = retraction,
            retractionTitle = retractTitle,
            access = if (rec.oa) AccessStatus.Open else AccessStatus.Restricted,
            accessLabel = stringResource(if (rec.oa) R.string.disc_access_open else R.string.disc_access_locked),
        ),
        onClick = onOpen,
    )
}
