package app.cendekia.discovery.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.navigation.NavController
import app.cendekia.contracts.RecordUi
import app.cendekia.contracts.ServiceBundle
import app.cendekia.contracts.TranslationService
import app.cendekia.coreui.components.EmptyState
import app.cendekia.coreui.components.discovery.AccessStatus
import app.cendekia.coreui.components.discovery.AccessStatusIcon
import app.cendekia.coreui.components.discovery.BadgeKind
import app.cendekia.coreui.components.discovery.BadgeUi
import app.cendekia.coreui.components.discovery.CredibilityBadges
import app.cendekia.coreui.components.discovery.RetractionBanner
import app.cendekia.coreui.components.discovery.RetractionLevel
import app.cendekia.discovery.DiscoveryRoutes
import app.cendekia.discovery.DiscoveryRuntime
import app.cendekia.discovery.R
import app.cendekia.discovery.data.AccessOptionUi
import app.cendekia.discovery.data.DiscoveryRepository
import app.cendekia.discovery.data.RecordDetailUi
import kotlinx.coroutines.launch

/**
 * Layar detail rekaman `discovery/record/{id}` (7.6): metadata + provenans, abstrak (+
 * Terjemahkan → `TranslationService`), lencana & peringatan (F13–F18), Akses (F10/F12),
 * Kutip (`CitationActions`), Simpan (`LibraryActions`), Mode 3 menit (`ReadingActions`), artikel
 * serupa terbuka, pendana, ulasan terbuka. Layanan agen lain yang belum ada ditampilkan nonaktif.
 */
@Composable
fun RecordScreen(
    recordId: String,
    repo: DiscoveryRepository,
    nav: NavController,
    services: ServiceBundle,
) {
    val scope = rememberCoroutineScope()
    val uriHandler = LocalUriHandler.current
    var detail by remember { mutableStateOf<RecordDetailUi?>(null) }
    var errorText by remember { mutableStateOf<String?>(null) }
    var translated by remember { mutableStateOf<String?>(null) }
    var citeText by remember { mutableStateOf<String?>(null) }
    var savedItemId by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }

    LaunchedEffect(recordId) {
        repo.record(recordId).fold(
            onSuccess = { detail = it },
            onFailure = { errorText = it.message },
        )
    }

    LazyColumn(
        contentPadding = PaddingValues(16.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        item {
            TextButton(onClick = { nav.popBackStack() }) { Text(stringResource(R.string.disc_back)) }
        }
        val d = detail
        if (d == null) {
            item {
                if (errorText != null) {
                    Text(
                        text = stringResource(R.string.disc_service_error, errorText.orEmpty()),
                        color = MaterialTheme.colorScheme.error,
                    )
                } else {
                    EmptyState(stringResource(R.string.disc_unavailable))
                }
            }
            return@LazyColumn
        }
        val rec = d.record
        val recordUi = RecordUi(id = rec.id, title = rec.title, year = rec.year, doi = rec.doi)

        item {
            Text(text = rec.title, style = MaterialTheme.typography.headlineSmall)
            if (rec.authors.isNotBlank()) {
                Text(text = rec.authors, style = MaterialTheme.typography.bodyMedium)
            }
            val meta = listOfNotNull(rec.year?.toString(), rec.venue, rec.kind, rec.doi).joinToString(" · ")
            if (meta.isNotBlank()) {
                Text(text = meta, style = MaterialTheme.typography.bodySmall)
            }
        }
        item {
            d.retraction?.let { label ->
                val level = when {
                    label.contains("koreksi", ignoreCase = true) || label.contains("correct", ignoreCase = true) ->
                        RetractionLevel.Correction
                    label.contains("concern", ignoreCase = true) || label.contains("perhatian", ignoreCase = true) ->
                        RetractionLevel.ExpressionOfConcern
                    else -> RetractionLevel.Retracted
                }
                val notice = d.retractionNoticeUrl?.takeIf { it.startsWith("https://") || it.startsWith("http://") }
                RetractionBanner(
                    level = level,
                    title = label,
                    noticeUrl = notice,
                    openLabel = if (notice != null) stringResource(R.string.disc_retraction_notice) else null,
                    onOpenNotice = { url -> uriHandler.openUri(url) },
                )
            }
        }
        item {
            CredibilityBadges(
                badges = rec.badges.map { BadgeUi(it, BadgeKind.Kind) } +
                    (if (rec.oa) listOf(BadgeUi(stringResource(R.string.disc_badge_oa), BadgeKind.OpenAccess)) else emptyList()) +
                    (rec.citationCount?.let {
                        listOf(BadgeUi(stringResource(R.string.disc_badge_citations, it), BadgeKind.Citations))
                    } ?: emptyList()),
            )
        }
        item {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                val library = services.library
                Button(
                    enabled = library != null && savedItemId == null && !busy,
                    onClick = {
                        val svc = services.library ?: return@Button
                        busy = true
                        scope.launch {
                            svc.save(recordUi).onSuccess { savedItemId = it }
                            busy = false
                        }
                    },
                ) { Text(stringResource(R.string.disc_record_save)) }
                OutlinedButton(
                    enabled = services.citation != null && !busy,
                    onClick = {
                        val svc = services.citation ?: return@OutlinedButton
                        busy = true
                        scope.launch {
                            svc.quickCite(recordUi).onSuccess { citeText = it.text }
                            busy = false
                        }
                    },
                ) { Text(stringResource(R.string.disc_record_cite)) }
                OutlinedButton(
                    enabled = services.reading != null,
                    onClick = {
                        services.reading?.openThreePass(nav, recordUi)
                    },
                ) { Text(stringResource(R.string.disc_record_three_pass)) }
            }
            if (services.library == null || services.citation == null || services.reading == null) {
                Text(
                    text = stringResource(R.string.disc_action_pending),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            if (savedItemId != null) {
                Text(text = stringResource(R.string.disc_saved_ok), style = MaterialTheme.typography.bodySmall)
            }
            citeText?.let { Text(text = it, style = MaterialTheme.typography.bodySmall) }
        }
        item {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedButton(onClick = { nav.navigate(DiscoveryRoutes.citationMap(rec.id)) }) {
                    Text(stringResource(R.string.disc_hub_citation_map_title))
                }
                OutlinedButton(onClick = { nav.navigate(DiscoveryRoutes.citationContext(rec.id)) }) {
                    Text(stringResource(R.string.disc_hub_citation_context_title))
                }
                if (!rec.doi.isNullOrBlank()) {
                    OutlinedButton(onClick = {
                        DiscoveryRuntime.requestTrace(rec.doi.orEmpty())
                        nav.navigate(DiscoveryRoutes.TRACE)
                    }) { Text(stringResource(R.string.disc_record_trace)) }
                }
            }
        }
        item {
            Text(stringResource(R.string.disc_record_abstract), style = MaterialTheme.typography.titleMedium)
            val abstract = translated ?: d.abstract
            if (abstract.isNullOrBlank()) {
                Text(stringResource(R.string.disc_record_no_abstract), style = MaterialTheme.typography.bodySmall)
            } else {
                Text(text = abstract, style = MaterialTheme.typography.bodyMedium)
            }
            val translation: TranslationService? = services.translation
            OutlinedButton(
                enabled = translation != null && !d.abstract.isNullOrBlank() && !busy,
                onClick = {
                    val svc = services.translation ?: return@OutlinedButton
                    val text = d.abstract ?: return@OutlinedButton
                    busy = true
                    scope.launch {
                        svc.translate(text, null, "id").onSuccess { translated = it }
                        busy = false
                    }
                },
            ) { Text(stringResource(R.string.disc_record_translate)) }
        }
        item {
            Text(stringResource(R.string.disc_record_access_title), style = MaterialTheme.typography.titleMedium)
            if (d.access.isEmpty()) {
                Text(stringResource(R.string.disc_record_no_access), style = MaterialTheme.typography.bodySmall)
            }
        }
        items(d.access.size) { i ->
            AccessRow(d.access[i], onOpen = { url -> uriHandler.openUri(url) })
        }
        item {
            val proxy = d.campusProxyUrl?.takeIf { it.startsWith("https://") || it.startsWith("http://") }
            val draft = d.emailDraft
            if (proxy != null || draft != null) {
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text(
                        text = stringResource(R.string.disc_record_legal_routes),
                        style = MaterialTheme.typography.titleSmall,
                    )
                    if (proxy != null) {
                        TextButton(onClick = { uriHandler.openUri(proxy) }) {
                            Text(stringResource(R.string.disc_record_campus_proxy))
                        }
                    }
                    if (draft != null) {
                        val mailtoSafe = draft.mailto.takeIf { it.startsWith("mailto:") }
                        if (mailtoSafe != null) {
                            TextButton(onClick = { uriHandler.openUri(mailtoSafe) }) {
                                Text(stringResource(R.string.disc_record_email_draft))
                            }
                        }
                        val address = draft.to ?: stringResource(R.string.disc_record_email_unknown)
                        ToolNote(stringResource(R.string.disc_record_email_to, address))
                        ToolNote(stringResource(R.string.disc_record_email_source, draft.addressSource))
                        ToolNote(draft.subject)
                        ToolNote(draft.body)
                    }
                }
                if (proxy == null || draft == null) {
                    Text(
                        text = stringResource(R.string.disc_record_legal_partial),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
        }
        item {
            d.license?.let { lic ->
                Text(stringResource(R.string.disc_record_license), style = MaterialTheme.typography.titleMedium)
                Text(text = lic, style = MaterialTheme.typography.bodyMedium)
                d.licenseGuidance?.takeIf { it.isNotBlank() }?.let { g ->
                    Text(text = g, style = MaterialTheme.typography.bodySmall)
                }
                d.attribution?.takeIf { it.isNotBlank() }?.let { line ->
                    Text(
                        text = stringResource(R.string.disc_record_attribution, line),
                        style = MaterialTheme.typography.bodySmall,
                    )
                }
                Text(
                    text = stringResource(R.string.disc_record_license_note),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        if (d.subjects.isNotEmpty() || !d.lang.isNullOrBlank() || d.sourceIds.isNotEmpty() || d.urls.isNotEmpty()) {
            item {
                Text(stringResource(R.string.disc_record_metadata), style = MaterialTheme.typography.titleMedium)
                if (!d.lang.isNullOrBlank()) {
                    LabelValue(stringResource(R.string.disc_record_lang), d.lang.orEmpty())
                }
                if (d.subjects.isNotEmpty()) {
                    LabelValue(stringResource(R.string.disc_record_subjects), d.subjects.joinToString(", "))
                }
                d.urls.take(5).forEach { url ->
                    val safe = url.takeIf { it.startsWith("https://") || it.startsWith("http://") }
                    if (safe != null) {
                        TextButton(onClick = { uriHandler.openUri(safe) }) { Text(safe) }
                    }
                }
                d.sourceIds.forEach { (source, id) ->
                    LabelValue(source, id)
                }
            }
        }
        if (d.funders.isNotEmpty() || d.fundingQuote != null || d.conflictQuote != null) {
            item {
                Text(stringResource(R.string.disc_record_funders), style = MaterialTheme.typography.titleMedium)
            }
            items(d.funders) { funder -> Text(text = funder, style = MaterialTheme.typography.bodyMedium) }
            d.fundingQuote?.takeIf { it.isNotBlank() }?.let { quote ->
                item {
                    Text(
                        text = stringResource(R.string.disc_record_funding_quote),
                        style = MaterialTheme.typography.labelMedium,
                    )
                    Text(text = quote, style = MaterialTheme.typography.bodySmall)
                }
            }
            d.conflictQuote?.takeIf { it.isNotBlank() }?.let { quote ->
                item {
                    Text(
                        text = stringResource(R.string.disc_record_conflict_quote),
                        style = MaterialTheme.typography.labelMedium,
                    )
                    Text(text = quote, style = MaterialTheme.typography.bodySmall)
                }
            }
            item { ToolNote(stringResource(R.string.disc_record_funders_note)) }
        }
        item {
            Text(stringResource(R.string.disc_record_reviews), style = MaterialTheme.typography.titleMedium)
        }
        if (d.reviews.isEmpty()) {
            item {
                Text(stringResource(R.string.disc_record_reviews_empty), style = MaterialTheme.typography.bodySmall)
            }
        } else {
            items(d.reviews) { review ->
                Column {
                    Text(text = review.source, style = MaterialTheme.typography.labelSmall)
                    Text(text = review.text, style = MaterialTheme.typography.bodyMedium)
                    val reviewUrl = review.url?.takeIf { it.startsWith("https://") || it.startsWith("http://") }
                    if (reviewUrl != null) {
                        TextButton(onClick = { uriHandler.openUri(reviewUrl) }) {
                            Text(stringResource(R.string.disc_open))
                        }
                    }
                }
            }
        }
        if (d.similarOpen.isNotEmpty()) {
            item {
                Text(stringResource(R.string.disc_record_similar), style = MaterialTheme.typography.titleMedium)
            }
            items(d.similarOpen.size) { i ->
                val sim = d.similarOpen[i]
                TextButton(onClick = { nav.navigate(DiscoveryRoutes.record(sim.id)) }) {
                    Text(sim.title)
                }
            }
        }
        if (d.provenance.isNotEmpty()) {
            item {
                Text(stringResource(R.string.disc_record_provenance), style = MaterialTheme.typography.titleMedium)
            }
            items(d.provenance) { p -> Text(text = p, style = MaterialTheme.typography.bodySmall) }
        }
    }
}

@Composable
private fun AccessRow(opt: AccessOptionUi, onOpen: (String) -> Unit) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        val url = opt.url?.takeIf { it.startsWith("https://") || it.startsWith("http://") }
        AccessStatusIcon(
            status = if (url != null) AccessStatus.Open else AccessStatus.Restricted,
            contentDescription = opt.label,
        )
        Column(modifier = Modifier.weight(1f)) {
            Text(text = opt.label, style = MaterialTheme.typography.bodyMedium)
            val sub = listOfNotNull(opt.version, opt.license).joinToString(" · ")
            if (sub.isNotBlank()) Text(text = sub, style = MaterialTheme.typography.bodySmall)
        }
        if (url != null) {
            TextButton(onClick = { onOpen(url) }) { Text(stringResource(R.string.disc_record_access_open)) }
        }
    }
}
