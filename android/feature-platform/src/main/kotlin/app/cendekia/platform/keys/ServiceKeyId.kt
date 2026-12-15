package app.cendekia.platform.keys

import androidx.annotation.StringRes
import app.cendekia.platform.R

/**
 * Layanan yang kuncinya dapat disimpan (F57). `signupUrl` menuju halaman pendaftaran kunci gratis.
 * Tautan belum diverifikasi dari sandbox; periksa ulang sebelum rilis (lihat docs/limits/A1.md).
 */
enum class ServiceKeyId(val id: String, @StringRes val label: Int, val signupUrl: String?) {
    BPS("bps", R.string.plat_key_bps, "https://webapi.bps.go.id/developer/"),
    CORE("core", R.string.plat_key_core, "https://core.ac.uk/services/api"),
    SEMANTIC_SCHOLAR(
        "semantic_scholar",
        R.string.plat_key_semantic_scholar,
        "https://www.semanticscholar.org/product/api",
    ),
    ZOTERO_ID("zotero_id", R.string.plat_key_zotero_id, "https://www.zotero.org/settings/keys"),
    ZOTERO_KEY("zotero_key", R.string.plat_key_zotero_key, "https://www.zotero.org/settings/keys"),
    WAYBACK("wayback", R.string.plat_key_wayback, "https://archive.org/account/s3.php"),
    OPENALEX("openalex", R.string.plat_key_openalex, "https://openalex.org/"),
    BYOK_AI("byok_ai", R.string.plat_key_byok_ai, null),
}
