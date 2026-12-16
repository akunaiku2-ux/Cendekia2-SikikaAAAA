package app.cendekia.discovery.ui

import android.net.Uri
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.res.stringResource
import androidx.navigation.NavController
import app.cendekia.coreui.chart.ChartPoint
import app.cendekia.coreui.chart.LineChart
import app.cendekia.discovery.DiscoveryRuntime
import app.cendekia.discovery.R
import app.cendekia.discovery.data.ClaimCheckUi
import app.cendekia.discovery.data.DatasetTraceUi
import app.cendekia.discovery.data.DiscoveryRepository
import app.cendekia.discovery.data.IndicatorCandidateUi
import app.cendekia.discovery.data.SeriesUi
import kotlinx.coroutines.launch

/** Batas CSV yang ditawarkan ke Analisis CSV lewat rute (7.6): berkas kecil saja. */
private const val MAX_ANALYZE_CSV = 200_000

/** F08 — Pencari data terpadu (entri Hub Data): kandidat indikator → pilih → deret + grafik. */
@Composable
fun DataSearchScreen(repo: DiscoveryRepository, nav: NavController) {
    val scope = rememberCoroutineScope()
    val uriHandler = LocalUriHandler.current
    var text by remember { mutableStateOf("") }
    var candidates by remember { mutableStateOf<List<IndicatorCandidateUi>>(emptyList()) }
    var series by remember { mutableStateOf<SeriesUi?>(null) }
    var errorText by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }

    ToolScreen(
        title = stringResource(R.string.disc_hub_data_search_title),
        nav = nav,
        input = text,
        onInput = { text = it },
        inputLabel = R.string.disc_data_search_hint,
        errorText = errorText,
        runEnabled = !busy,
        onRun = {
            busy = true
            scope.launch {
                repo.findIndicators(text.trim()).fold(
                    onSuccess = {
                        candidates = it
                        series = null
                        errorText = null
                    },
                    onFailure = { errorText = it.message },
                )
                busy = false
            }
        },
        runLabel = R.string.disc_action_search,
    ) {
        if (candidates.isNotEmpty()) {
            item { Text(stringResource(R.string.disc_data_candidates), style = MaterialTheme.typography.titleSmall) }
            items(candidates.size) { i ->
                val c = candidates[i]
                Column(
                    modifier = Modifier.clickable(enabled = !busy) {
                        busy = true
                        scope.launch {
                            repo.fetchSeries(c.id, 2010, 2030).fold(
                                onSuccess = {
                                    series = it
                                    errorText = null
                                },
                                onFailure = { errorText = it.message },
                            )
                            busy = false
                        }
                    },
                ) {
                    Text(text = c.title, style = MaterialTheme.typography.bodyMedium)
                    Text(text = c.source, style = MaterialTheme.typography.bodySmall)
                }
            }
        } else {
            item { ToolNote(stringResource(R.string.disc_data_series_empty)) }
        }
        val s = series
        if (s != null) {
            item {
                Text(text = s.title, style = MaterialTheme.typography.titleMedium)
                val points = s.points.map { ChartPoint(it.x, it.y) }
                LineChart(points = points, description = s.title)
                Text(
                    text = stringResource(R.string.disc_data_attribution, s.source),
                    style = MaterialTheme.typography.bodySmall,
                )
                val meta = listOfNotNull(s.unit, s.license, s.fetchedAt).joinToString(" · ")
                if (meta.isNotBlank()) ToolNote(meta)
            }
            item {
                val canAnalyze = s.csv.isNotBlank() && s.csv.length <= MAX_ANALYZE_CSV
                OutlinedButton(
                    enabled = canAnalyze && !busy,
                    onClick = {
                        busy = true
                        scope.launch {
                            repo.exportSeriesCsv(s).fold(
                                onSuccess = { fileRef ->
                                    errorText = null
                                    nav.navigate("library/stats/analyze?file=${Uri.encode(fileRef)}")
                                },
                                onFailure = { errorText = it.message },
                            )
                            busy = false
                        }
                    },
                ) { Text(stringResource(R.string.disc_data_analyze)) }
                if (!canAnalyze) ToolNote(stringResource(R.string.disc_data_analyze_unavailable))
            }
            items(s.points.size) { i ->
                val p = s.points[i]
                Text(text = "${p.x}: ${p.y}", style = MaterialTheme.typography.bodySmall)
            }
            s.sourceUrl?.let { url ->
                item {
                    TextButton(onClick = { if (url.startsWith("https://") || url.startsWith("http://")) uriHandler.openUri(url) }) {
                        Text(url)
                    }
                }
            }
        }
    }
}

/** F21 — Verifikasi angka klaim dengan data BPS (entri Hub Data). */
@Composable
fun ClaimScreen(repo: DiscoveryRepository, nav: NavController) {
    val scope = rememberCoroutineScope()
    var text by remember { mutableStateOf("") }
    var result by remember { mutableStateOf<ClaimCheckUi?>(null) }
    var errorText by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }

    ToolScreen(
        title = stringResource(R.string.disc_hub_claim_title),
        nav = nav,
        input = text,
        onInput = { text = it },
        inputLabel = R.string.disc_claim_hint,
        errorText = errorText,
        runEnabled = !busy,
        onRun = {
            busy = true
            scope.launch {
                repo.verifyClaim(text.trim()).fold(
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
            item {
                LabelValue(stringResource(R.string.disc_claim_value), r.claimValue?.toString() ?: r.claimText)
                LabelValue(stringResource(R.string.disc_claim_official), r.officialValue?.toString() ?: "-")
                val meta = listOfNotNull(r.officialTitle, r.officialYear, r.officialSource).joinToString(" · ")
                if (meta.isNotBlank()) ToolNote(meta)
                ToolNote(r.note)
                ToolNote(stringResource(R.string.disc_claim_note))
            }
        }
    }
}

/** F31 — Jejak dataset dan instrumen (entri Hub Data). */
@Composable
fun TraceScreen(repo: DiscoveryRepository, nav: NavController) {
    val scope = rememberCoroutineScope()
    val uriHandler = LocalUriHandler.current
    var doi by remember { mutableStateOf(DiscoveryRuntime.takePendingTrace().orEmpty()) }
    var rows by remember { mutableStateOf<List<DatasetTraceUi>>(emptyList()) }
    var errorText by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }

    ToolScreen(
        title = stringResource(R.string.disc_hub_trace_title),
        nav = nav,
        input = doi,
        onInput = { doi = it },
        inputLabel = R.string.disc_trace_hint,
        errorText = errorText,
        runEnabled = !busy,
        onRun = {
            busy = true
            scope.launch {
                repo.datasetTrace(doi.trim()).fold(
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
        items(rows.size) { i ->
            val row = rows[i]
            Column {
                Text(text = row.title, style = MaterialTheme.typography.bodyMedium)
                Text(text = "${row.kind} · ${row.relation}", style = MaterialTheme.typography.bodySmall)
                val link = row.url?.takeIf { it.startsWith("https://") || it.startsWith("http://") }
                if (link != null) {
                    TextButton(onClick = { uriHandler.openUri(link) }) { Text(stringResource(R.string.disc_open)) }
                }
            }
        }
    }
}
