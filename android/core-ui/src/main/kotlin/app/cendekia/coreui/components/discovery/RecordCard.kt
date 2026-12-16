package app.cendekia.coreui.components.discovery

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp

/** Data kartu rekaman untuk ditampilkan di hasil pencarian; format `yearVenue` disiapkan pemanggil. */
data class RecordCardUi(
    val id: String,
    val title: String,
    val authors: String,
    val yearVenue: String?,
    val badges: List<BadgeUi> = emptyList(),
    val retraction: RetractionLevel? = null,
    val retractionTitle: String? = null,
    val access: AccessStatus? = null,
    val accessLabel: String? = null,
)

/**
 * Kartu hasil pencarian seragam (F01–F09, F14): judul, penulis, tahun/venue, lencana kredibilitas,
 * ikon akses, dan banner retraksi bila ada. Ketuk kartu membuka detail rekaman.
 */
@Composable
fun RecordCard(record: RecordCardUi, onClick: () -> Unit, modifier: Modifier = Modifier) {
    Card(
        modifier = modifier.fillMaxWidth().clickable(onClick = onClick),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerHigh),
    ) {
        Column(modifier = Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            record.retraction?.let { level ->
                RetractionBanner(
                    level = level,
                    title = record.retractionTitle ?: level.name,
                )
            }
            Text(
                text = record.title,
                style = MaterialTheme.typography.titleMedium,
                maxLines = 3,
                overflow = TextOverflow.Ellipsis,
            )
            if (record.authors.isNotBlank()) {
                Text(
                    text = record.authors,
                    style = MaterialTheme.typography.bodySmall,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                record.access?.let { status ->
                    AccessStatusIcon(status = status, contentDescription = record.accessLabel ?: status.name)
                }
                record.yearVenue?.let {
                    Text(text = it, style = MaterialTheme.typography.bodySmall)
                }
            }
            CredibilityBadges(badges = record.badges)
        }
    }
}
