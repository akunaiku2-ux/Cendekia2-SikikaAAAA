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

/** Bagian Pengaturan → Sumber aktif (toggle per sumber + status butuh kunci). */
@Composable
fun SourcesSettings(repo: DiscoveryRepository) {
    val scope = rememberCoroutineScope()
    var sources by remember { mutableStateOf<List<SourceInfoUi>>(emptyList()) }
    var errorText by remember { mutableStateOf<String?>(null) }

    fun reload() {
        scope.launch {
            repo.sources().fold(
                onSuccess = { sources = it },
                onFailure = { errorText = it.message },
            )
        }
    }
    LaunchedEffect(Unit) { reload() }

    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(stringResource(R.string.disc_settings_sources_title), style = MaterialTheme.typography.titleSmall)
        errorText?.let {
            Text(
                text = stringResource(R.string.disc_service_error, it),
                color = MaterialTheme.colorScheme.error,
                style = MaterialTheme.typography.bodySmall,
            )
        }
        if (sources.isEmpty() && errorText == null) {
            Text(stringResource(R.string.disc_sources_empty), style = MaterialTheme.typography.bodySmall)
        }
        sources.forEach { src ->
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    Text(text = src.title, style = MaterialTheme.typography.bodyMedium)
                    Text(text = src.note, style = MaterialTheme.typography.bodySmall)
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
