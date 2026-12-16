package app.cendekia.coreui.components.discovery

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Warning
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp

/** Tingkat peringatan integritas sebuah karya (F13). */
enum class RetractionLevel {
    Retracted,
    Correction,
    ExpressionOfConcern,
}

/**
 * Banner peringatan artikel ditarik/dikoreksi (F13). Dipakai tab Cari, detail rekaman, dan
 * perpustakaan/pembaca PDF milik Agen 3. Merah untuk retraksi, kuning untuk koreksi/ekspresi
 * keprihatinan. Teks datang dari pemanggil (string `disc_*`/`lib_*`) agar modul ini bebas locale.
 */
@Composable
fun RetractionBanner(
    level: RetractionLevel,
    title: String,
    detail: String? = null,
    noticeUrl: String? = null,
    openLabel: String? = null,
    onOpenNotice: ((String) -> Unit)? = null,
    modifier: Modifier = Modifier,
) {
    val container = when (level) {
        RetractionLevel.Retracted -> Color(0xFFB3261E)
        RetractionLevel.Correction, RetractionLevel.ExpressionOfConcern -> Color(0xFF8A5A00)
    }
    val content = Color.White
    Surface(
        modifier = modifier.fillMaxWidth().semantics { contentDescription = title },
        color = container,
        contentColor = content,
        shape = MaterialTheme.shapes.medium,
    ) {
        Column(modifier = Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Icon(Icons.Default.Warning, contentDescription = null, modifier = Modifier.size(20.dp))
                Text(text = title, style = MaterialTheme.typography.titleSmall)
            }
            detail?.let { Text(text = it, style = MaterialTheme.typography.bodySmall) }
            if (noticeUrl != null && onOpenNotice != null && openLabel != null) {
                TextButton(onClick = { onOpenNotice(noticeUrl) }) {
                    Text(text = openLabel, color = content)
                }
            }
        }
    }
}
