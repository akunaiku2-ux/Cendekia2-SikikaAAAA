package app.cendekia.coreui.components.discovery

import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp

/** Jenis lencana kredibilitas (F14); tampil sekilas di kartu, rinci di detail. */
enum class BadgeKind {
    Doaj,
    Sinta,
    Citations,
    OpenAccess,
    PeerReviewed,
    Kind,
}

/** Satu lencana siap tampil; `text` sudah diformat pemanggil (mis. "DOAJ", "SINTA S2", "12 sitasi"). */
data class BadgeUi(val text: String, val kind: BadgeKind)

/**
 * Deretan lencana kredibilitas (F14). Tanpa skor tunggal; tiap lencana berdiri sendiri dan dapat
 * digulir mendatar bila tidak muat satu baris. Urutan mengikuti masukan pemanggil.
 */
@Composable
fun CredibilityBadges(badges: List<BadgeUi>, modifier: Modifier = Modifier) {
    if (badges.isEmpty()) return
    Row(
        modifier = modifier.horizontalScroll(rememberScrollState()),
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        badges.forEach { badge ->
            val emphasized = badge.kind == BadgeKind.Doaj || badge.kind == BadgeKind.Sinta
            Surface(
                color = if (emphasized) {
                    MaterialTheme.colorScheme.primaryContainer
                } else {
                    MaterialTheme.colorScheme.surfaceContainerHighest
                },
                contentColor = if (emphasized) {
                    MaterialTheme.colorScheme.onPrimaryContainer
                } else {
                    MaterialTheme.colorScheme.onSurfaceVariant
                },
                shape = MaterialTheme.shapes.small,
            ) {
                Text(
                    text = badge.text,
                    style = MaterialTheme.typography.labelSmall,
                    modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp),
                )
            }
        }
    }
}
