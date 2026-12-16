package app.cendekia.coreui.components.discovery

import androidx.compose.foundation.layout.size
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.CheckCircle
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material.icons.filled.Warning
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp

/** Status ketersediaan akses sebuah tautan (F10/F11). */
enum class AccessStatus {
    /** Versi gratis ditemukan (OA, repositori, atau arsip). */
    Open,

    /** Hanya arsip Wayback yang tersedia. */
    Archived,

    /** Tautan mati dan belum ada arsip. */
    Dead,

    /** Tidak ada versi gratis; tampilkan jalur sah lain (surel/kampus/artikel serupa). */
    Restricted,
}

/**
 * Ikon status akses untuk kartu hasil dan detail rekaman. `contentDescription` wajib diisi
 * pemanggil (teks `disc_*`) agar pembaca layar menyampaikan statusnya.
 */
@Composable
fun AccessStatusIcon(status: AccessStatus, contentDescription: String, modifier: Modifier = Modifier) {
    when (status) {
        AccessStatus.Open -> Icon(
            Icons.Default.CheckCircle,
            contentDescription = contentDescription,
            tint = MaterialTheme.colorScheme.primary,
            modifier = modifier.size(18.dp),
        )
        AccessStatus.Archived -> Icon(
            Icons.Default.CheckCircle,
            contentDescription = contentDescription,
            tint = MaterialTheme.colorScheme.tertiary,
            modifier = modifier.size(18.dp),
        )
        AccessStatus.Dead -> Icon(
            Icons.Default.Warning,
            contentDescription = contentDescription,
            tint = Color(0xFFB3261E),
            modifier = modifier.size(18.dp),
        )
        AccessStatus.Restricted -> Icon(
            Icons.Default.Lock,
            contentDescription = contentDescription,
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = modifier.size(18.dp),
        )
    }
}
