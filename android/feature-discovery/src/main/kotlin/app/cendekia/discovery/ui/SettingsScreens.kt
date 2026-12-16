package app.cendekia.discovery.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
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
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import app.cendekia.discovery.R
import app.cendekia.discovery.data.DiscoveryRepository
import app.cendekia.discovery.data.SourceInfoUi
import kotlinx.coroutines.launch

/**
 * Bagian Pengaturan → Sumber aktif: sakelar per sumber, tombol naik/turun untuk urutan prioritas
 * (disimpan lewat `setSourceOrder`), dan batas waktu per penyedia (detik, 5–60).
 */
@Composable
fun SourcesSettings(repo: DiscoveryRepository) {
    val scope = rememberCoroutineScope()
    var sources by remember { mutableStateOf<List<SourceInfoUi>>(emptyList()) }
    var timeout by remember { mutableStateOf("20") }
    var errorText by remember { mutableStateOf<String?>(null) }
    var message by remember { mutableStateOf<String?>(null) }
    val savedText = stringResource(R.string.disc_saved_ok)

    fun reload() {
        scope.launch {
            repo.sources().fold(
                onSuccess = { sources = it.sortedBy { s -> s.priority } },
                onFailure = { errorText = it.message },
            )
            repo.sourceTimeout().onSuccess { timeout = it.toString() }
        }
    }
    LaunchedEffect(Unit) { reload() }

    fun move(index: Int, delta: Int) {
        val target = index + delta
        if (target !in sources.indices) return
        val reordered = sources.toMutableList()
        val moved = reordered.removeAt(index)
        reordered.add(target, moved)
        sources = reordered
        scope.launch {
            repo.setSourceOrder(reordered.map { it.id }).fold(
                onSuccess = { errorText = null },
                onFailure = { errorText = it.message },
            )
        }
    }

    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(stringResource(R.string.disc_settings_sources_title), style = MaterialTheme.typography.titleSmall)
        errorText?.let {
            Text(
                text = stringResource(R.string.disc_service_error, it),
                color = MaterialTheme.colorScheme.error,
                style = MaterialTheme.typography.bodySmall,
            )
        }
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedTextField(
                value = timeout,
                onValueChange = { timeout = it.filter(Char::isDigit).take(2) },
                modifier = Modifier.weight(1f),
                label = { Text(stringResource(R.string.disc_settings_timeout_hint)) },
                singleLine = true,
            )
            Button(
                enabled = (timeout.toIntOrNull() ?: 0) in 5..60,
                onClick = {
                    val secs = timeout.toIntOrNull() ?: return@Button
                    scope.launch {
                        repo.setSourceTimeout(secs).fold(
                            onSuccess = { message = savedText },
                            onFailure = { message = it.message },
                        )
                    }
                },
            ) { Text(stringResource(R.string.disc_save)) }
        }
        message?.let { Text(text = it, style = MaterialTheme.typography.bodySmall) }
        if (sources.isEmpty() && errorText == null) {
            Text(stringResource(R.string.disc_sources_empty), style = MaterialTheme.typography.bodySmall)
        }
        sources.forEachIndexed { index, src ->
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    Text(text = "${index + 1}. ${src.title}", style = MaterialTheme.typography.bodyMedium)
                    Text(text = src.note, style = MaterialTheme.typography.bodySmall)
                }
                TextButton(enabled = index > 0, onClick = { move(index, -1) }) {
                    Text(stringResource(R.string.disc_move_up))
                }
                TextButton(enabled = index < sources.lastIndex, onClick = { move(index, 1) }) {
                    Text(stringResource(R.string.disc_move_down))
                }
                OutlinedButton(onClick = {
                    scope.launch {
                        repo.setSourceEnabled(src.id, !src.enabled).onSuccess { reload() }
                    }
                }) {
                    Text(stringResource(if (src.enabled) R.string.disc_alert_on else R.string.disc_alert_off))
                }
            }
        }
    }
}

/** Bagian Pengaturan → Kampus saya (F10 jalur b): prefiks proksi perpustakaan. */
@Composable
fun CampusSettings(repo: DiscoveryRepository) {
    val scope = rememberCoroutineScope()
    var prefix by remember { mutableStateOf("") }
    var message by remember { mutableStateOf<String?>(null) }
    val savedText = stringResource(R.string.disc_saved_ok)

    LaunchedEffect(Unit) {
        repo.campusProxy().onSuccess { prefix = it.orEmpty() }
    }

    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(stringResource(R.string.disc_settings_campus_title), style = MaterialTheme.typography.titleSmall)
        OutlinedTextField(
            value = prefix,
            onValueChange = { prefix = it },
            modifier = Modifier.fillMaxWidth(),
            label = { Text(stringResource(R.string.disc_settings_campus_proxy_hint)) },
            singleLine = true,
        )
        Button(onClick = {
            scope.launch {
                repo.setCampusProxy(prefix.trim()).fold(
                    onSuccess = { message = savedText },
                    onFailure = { message = it.message },
                )
            }
        }) { Text(stringResource(R.string.disc_save)) }
        message?.let { Text(text = it, style = MaterialTheme.typography.bodySmall) }
    }
}

/** Bagian Pengaturan → Frekuensi peringatan topik (F43). */
@Composable
fun AlertSettings(repo: DiscoveryRepository) {
    val scope = rememberCoroutineScope()
    var hours by remember { mutableStateOf("12") }
    var message by remember { mutableStateOf<String?>(null) }
    val savedText = stringResource(R.string.disc_saved_ok)

    LaunchedEffect(Unit) {
        repo.alertHours().onSuccess { hours = it.toString() }
    }

    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(stringResource(R.string.disc_settings_alert_title), style = MaterialTheme.typography.titleSmall)
        OutlinedTextField(
            value = hours,
            onValueChange = { hours = it.filter(Char::isDigit).take(3) },
            modifier = Modifier.fillMaxWidth(),
            label = { Text(stringResource(R.string.disc_settings_alert_hint)) },
            singleLine = true,
        )
        Button(
            enabled = (hours.toLongOrNull() ?: 0L) >= 1L,
            onClick = {
                val h = hours.toLongOrNull() ?: return@Button
                scope.launch {
                    repo.setAlertHours(h).fold(
                        onSuccess = { message = savedText },
                        onFailure = { message = it.message },
                    )
                }
            },
        ) { Text(stringResource(R.string.disc_save)) }
        message?.let { Text(text = it, style = MaterialTheme.typography.bodySmall) }
    }
}
