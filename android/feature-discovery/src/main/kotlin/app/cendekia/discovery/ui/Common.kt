package app.cendekia.discovery.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.navigation.NavController
import app.cendekia.discovery.R

/**
 * Kerangka seragam untuk layar alat (entri hub): input, tombol aksi, pesan galat layanan, dan isi.
 * Semua layar alat memakai daftar bergulir biasa (bukan formulir besar) agar konsisten.
 */
@Composable
fun ToolScreen(
    title: String,
    nav: NavController?,
    onRun: (() -> Unit)? = null,
    runEnabled: Boolean = true,
    runLabel: Int = R.string.disc_check,
    input: String? = null,
    onInput: ((String) -> Unit)? = null,
    inputLabel: Int = R.string.disc_topic_hint,
    errorText: String? = null,
    content: LazyListScope.() -> Unit,
) {
    LazyColumn(
        contentPadding = PaddingValues(16.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        item {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                if (nav != null) {
                    TextButton(onClick = { nav.popBackStack() }) { Text(stringResource(R.string.disc_back)) }
                }
                Text(text = title, style = MaterialTheme.typography.titleLarge)
            }
        }
        if (input != null && onInput != null) {
            item {
                OutlinedTextField(
                    value = input,
                    onValueChange = onInput,
                    modifier = Modifier.fillMaxWidth(),
                    label = { Text(stringResource(inputLabel)) },
                    singleLine = true,
                )
            }
        }
        if (onRun != null) {
            item {
                Button(enabled = runEnabled, onClick = onRun) { Text(stringResource(runLabel)) }
            }
        }
        if (errorText != null) {
            item {
                Text(
                    text = stringResource(R.string.disc_service_error, errorText.orEmpty()),
                    color = MaterialTheme.colorScheme.error,
                    style = MaterialTheme.typography.bodySmall,
                )
            }
        }
        content()
    }
}

@Composable
fun ToolNote(text: String) {
    Text(text = text, style = MaterialTheme.typography.bodySmall)
}

@Composable
fun ToolButton(label: String, enabled: Boolean = true, onClick: () -> Unit) {
    OutlinedButton(enabled = enabled, onClick = onClick) { Text(label) }
}

@Composable
fun LabelValue(label: String, value: String) {
    Column(modifier = Modifier.fillMaxWidth()) {
        Text(text = label, style = MaterialTheme.typography.labelSmall)
        Text(text = value, style = MaterialTheme.typography.bodyMedium)
    }
}
