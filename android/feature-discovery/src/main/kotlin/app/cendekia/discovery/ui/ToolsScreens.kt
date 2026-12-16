package app.cendekia.discovery.ui

import android.net.Uri
import androidx.compose.foundation.layout.Column
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.res.stringResource
import androidx.navigation.NavController
import app.cendekia.discovery.DiscoveryRoutes
import app.cendekia.discovery.R
import app.cendekia.discovery.data.AlertRunUi
import app.cendekia.discovery.data.AlertUi
import app.cendekia.discovery.data.DiscoveryRepository
import app.cendekia.discovery.data.JournalCheckUi
import app.cendekia.discovery.data.LinkCheckUi
import app.cendekia.discovery.data.WikiDoorUi
import kotlinx.coroutines.launch

/** F15 — Pemeriksa jurnal (entri Hub Alat), bahasa indikator bukan vonis. */
@Composable
fun JournalScreen(repo: DiscoveryRepository, nav: NavController) {
    val scope = rememberCoroutineScope()
    val uriHandler = LocalUriHandler.current
    var input by remember { mutableStateOf("") }
    var result by remember { mutableStateOf<JournalCheckUi?>(null) }
    var errorText by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }

    ToolScreen(
        title = stringResource(R.string.disc_hub_journal_title),
        nav = nav,
        input = input,
        onInput = { input = it },
        inputLabel = R.string.disc_journal_hint,
        errorText = errorText,
        runEnabled = !busy,
        onRun = {
            busy = true
            scope.launch {
                repo.journalCheck(input.trim()).fold(
                    onSuccess = {
                        result = it
                        errorText = null
                    },
                    onFailure = { errorText = it.message },
                )
                busy = false
            }
        },
    ) {
        val r = result
        if (r != null) {
            r.issn?.takeIf { it.isNotBlank() }?.let { issn ->
                item { LabelValue(stringResource(R.string.disc_journal_issn), issn) }
            }
            r.publisher?.takeIf { it.isNotBlank() }?.let { pub ->
                item { LabelValue(stringResource(R.string.disc_journal_publisher), pub) }
            }
            r.isDoaj?.let { inDoaj ->
                item {
                    LabelValue(
                        stringResource(R.string.disc_journal_doaj),
                        stringResource(if (inDoaj) R.string.disc_journal_doaj_yes else R.string.disc_journal_doaj_no),
                    )
                }
            }
            r.sintaBadge?.takeIf { it.isNotBlank() }?.let { badge ->
                item { LabelValue(stringResource(R.string.disc_journal_sinta), badge) }
            }
            items(r.indicators.size) { i ->
                val ind = r.indicators[i]
                LabelValue(ind.label, ind.value)
            }
            items(r.notes.size) { i -> ToolNote(r.notes[i]) }
            item {
                TextButton(onClick = { uriHandler.openUri("https://thinkchecksubmit.org/") }) {
                    Text(stringResource(R.string.disc_journal_checklist))
                }
            }
        }
    }
}

/** F43 — Peringatan topik (entri Hub Alat): daftar alert + toggle aktif. */
@Composable
fun AlertsScreen(repo: DiscoveryRepository, nav: NavController) {
    val scope = rememberCoroutineScope()
    var alerts by remember { mutableStateOf<List<AlertUi>>(emptyList()) }
    var runs by remember { mutableStateOf<List<AlertRunUi>>(emptyList()) }
    var errorText by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }

    fun reload() {
        scope.launch {
            repo.alerts().fold(
                onSuccess = {
                    alerts = it
                    errorText = null
                },
                onFailure = { errorText = it.message },
            )
        }
    }
    LaunchedEffect(Unit) {
        reload()
        scope.launch {
            repo.runAlerts().onSuccess { runs = it }
        }
    }

    ToolScreen(
        title = stringResource(R.string.disc_hub_alerts_title),
        nav = nav,
        errorText = errorText,
        runEnabled = !busy,
        runLabel = R.string.disc_alerts_run,
        onRun = {
            busy = true
            scope.launch {
                repo.runAlerts().fold(
                    onSuccess = {
                        runs = it
                        errorText = null
                    },
                    onFailure = { errorText = it.message },
                )
                busy = false
            }
        },
    ) {
        val fresh = runs.filter { it.fresh.isNotEmpty() }
        if (fresh.isNotEmpty()) {
            item { Text(stringResource(R.string.disc_alerts_fresh), style = MaterialTheme.typography.titleSmall) }
            items(fresh.size) { i ->
                val run = fresh[i]
                Column {
                    Text(text = run.alert.query, style = MaterialTheme.typography.labelMedium)
                    run.fresh.forEach { rec ->
                        TextButton(onClick = { nav.navigate(DiscoveryRoutes.record(rec.id)) }) {
                            Text(text = rec.title, style = MaterialTheme.typography.bodyMedium)
                        }
                        val meta = listOfNotNull(rec.year?.toString(), rec.venue).joinToString(" · ")
                        if (meta.isNotBlank()) Text(text = meta, style = MaterialTheme.typography.bodySmall)
                    }
                }
            }
        } else if (runs.isNotEmpty()) {
            item { ToolNote(stringResource(R.string.disc_alerts_none)) }
        }
        if (alerts.isEmpty()) {
            item { ToolNote(stringResource(R.string.disc_alerts_empty)) }
        }
        items(alerts.size) { i ->
            val a = alerts[i]
            Column {
                Text(text = a.query, style = MaterialTheme.typography.bodyMedium)
                Text(text = stringResource(R.string.disc_alert_hours_value, a.hours), style = MaterialTheme.typography.bodySmall)
                ToolButton(
                    label = stringResource(if (a.enabled) R.string.disc_alert_on else R.string.disc_alert_off),
                    onClick = {
                        scope.launch {
                            repo.setAlertEnabled(a.id, !a.enabled).onSuccess { reload() }
                        }
                    },
                )
            }
        }
    }
}

/** F11 — Penyelamat tautan mati (entri Hub Alat): cek tautan, cari arsip Wayback. */
@Composable
fun DeadLinksScreen(repo: DiscoveryRepository, nav: NavController) {
    val scope = rememberCoroutineScope()
    val uriHandler = LocalUriHandler.current
    var url by remember { mutableStateOf("") }
    var result by remember { mutableStateOf<LinkCheckUi?>(null) }
    var archiveUrl by remember { mutableStateOf<String?>(null) }
    var errorText by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }

    ToolScreen(
        title = stringResource(R.string.disc_hub_deadlinks_title),
        nav = nav,
        input = url,
        onInput = { url = it },
        inputLabel = R.string.disc_deadlink_hint,
        errorText = errorText,
        runEnabled = !busy,
        onRun = {
            busy = true
            scope.launch {
                repo.checkLink(url.trim()).fold(
                    onSuccess = {
                        result = it
                        errorText = null
                        if (!it.alive) {
                            repo.archiveLookup(url.trim()).onSuccess { a -> archiveUrl = a }
                        }
                    },
                    onFailure = { errorText = it.message },
                )
                busy = false
            }
        },
    ) {
        val r = result
        if (r != null) {
            item {
                LabelValue(
                    stringResource(R.string.disc_deadlink_result),
                    stringResource(if (r.alive) R.string.disc_deadlink_alive else R.string.disc_deadlink_dead),
                )
                r.status?.let { LabelValue(stringResource(R.string.disc_deadlink_http), it.toString()) }
                val archived = r.archiveUrl?.takeIf { it.startsWith("https://") || it.startsWith("http://") }
                if (archived != null) {
                    TextButton(onClick = { uriHandler.openUri(archived) }) {
                        Text(stringResource(R.string.disc_record_access_open))
                    }
                }
            }
        }
        val found = archiveUrl?.takeIf { it.startsWith("https://") || it.startsWith("http://") }
        if (found != null) {
            item {
                TextButton(onClick = { uriHandler.openUri(found) }) {
                    Text(stringResource(R.string.disc_deadlink_archived, found))
                }
            }
        }
        if (r != null && !r.alive) {
            item {
                ToolButton(
                    label = stringResource(R.string.disc_deadlink_archive_now),
                    enabled = !busy,
                    onClick = {
                        busy = true
                        scope.launch {
                            repo.archiveNow(r.url).fold(
                                onSuccess = { saved ->
                                    if (saved != null && (saved.startsWith("https://") || saved.startsWith("http://"))) {
                                        archiveUrl = saved
                                    }
                                    errorText = null
                                },
                                onFailure = { errorText = it.message },
                            )
                            busy = false
                        }
                    },
                )
            }
        }
    }
}

/** F30 — Pintu masuk Wikipedia/Wikidata (entri Hub Alat). */
@Composable
fun WikiScreen(repo: DiscoveryRepository, nav: NavController) {
    val scope = rememberCoroutineScope()
    val uriHandler = LocalUriHandler.current
    var topic by remember { mutableStateOf("") }
    var door by remember { mutableStateOf<WikiDoorUi?>(null) }
    var errorText by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }

    ToolScreen(
        title = stringResource(R.string.disc_hub_wiki_title),
        nav = nav,
        input = topic,
        onInput = { topic = it },
        inputLabel = R.string.disc_topic_hint,
        errorText = errorText,
        runEnabled = !busy,
        onRun = {
            busy = true
            scope.launch {
                repo.wikiDoor(topic.trim()).fold(
                    onSuccess = {
                        door = it
                        errorText = null
                    },
                    onFailure = { errorText = it.message },
                )
                busy = false
            }
        },
    ) {
        item { ToolNote(stringResource(R.string.disc_wiki_note)) }
        val d = door
        if (d != null) {
            items(d.entities.size) { i -> ToolNote(d.entities[i]) }
            items(d.references.size) { i ->
                val ref = d.references[i]
                Column {
                    Text(text = ref.title, style = MaterialTheme.typography.bodyMedium)
                    Text(text = ref.source, style = MaterialTheme.typography.bodySmall)
                    val safeUrl = ref.url.takeIf { it.startsWith("https://") || it.startsWith("http://") }
                    if (safeUrl != null) {
                        TextButton(onClick = { uriHandler.openUri(safeUrl) }) {
                            Text(ref.doi ?: stringResource(R.string.disc_open))
                        }
                    }
                }
            }
        }
    }
}

/** F09 — Penelusur regulasi (entri Hub Alat): deep-link saja, tanpa scraping. */
@Composable
fun RegulationScreen(nav: NavController) {
    val uriHandler = LocalUriHandler.current
    var keyword by remember { mutableStateOf("") }
    val encoded = Uri.encode(keyword.trim())

    ToolScreen(
        title = stringResource(R.string.disc_hub_regulation_title),
        nav = nav,
        input = keyword,
        onInput = { keyword = it },
        inputLabel = R.string.disc_regulation_hint,
    ) {
        item {
            Column {
                TextButton(
                    enabled = keyword.isNotBlank(),
                    onClick = { uriHandler.openUri("https://peraturan.bpk.go.id/Search?search=$encoded") },
                ) { Text(stringResource(R.string.disc_regulation_bpk)) }
                TextButton(
                    enabled = keyword.isNotBlank(),
                    onClick = { uriHandler.openUri("https://jdihn.go.id/search?q=$encoded") },
                ) { Text(stringResource(R.string.disc_regulation_jdihn)) }
                TextButton(onClick = { uriHandler.openUri("https://jdihn.go.id/home") }) {
                    Text(stringResource(R.string.disc_regulation_jdihn_home))
                }
            }
        }
    }
}
