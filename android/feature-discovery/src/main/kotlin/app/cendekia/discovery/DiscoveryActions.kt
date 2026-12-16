package app.cendekia.discovery

import android.app.Activity
import android.content.Intent
import android.net.Uri
import androidx.navigation.NavController
import app.cendekia.contracts.AccessActions
import app.cendekia.contracts.DiscoveryActions
import app.cendekia.contracts.RecordUi
import app.cendekia.discovery.data.DiscoveryRepository

/** Rute milik modul penemuan; semua berawalan `discovery/` (Lampiran A.4). */
object DiscoveryRoutes {
    const val HOME = "discovery/home"
    const val RECORD = "discovery/record/{id}"
    const val DATA_SEARCH = "discovery/data/search"
    const val CLAIM = "discovery/data/claim"
    const val TRACE = "discovery/data/trace"
    const val GAP = "discovery/write/gap"
    const val NOVELTY = "discovery/write/novelty"
    const val SUPERVISOR = "discovery/write/supervisor"
    const val JOURNAL = "discovery/tools/journal"
    const val ALERTS = "discovery/tools/alerts"
    const val DEADLINKS = "discovery/tools/deadlinks"
    const val WIKI = "discovery/tools/wiki"
    const val REGULATION = "discovery/tools/regulation"
    const val CITATION_MAP = "discovery/citation-map/{id}"
    const val CITATION_CONTEXT = "discovery/citation-context/{id}"

    fun record(id: String): String = "discovery/record/${Uri.encode(id)}"
    fun citationMap(id: String): String = "discovery/citation-map/${Uri.encode(id)}"
    fun citationContext(id: String): String = "discovery/citation-context/${Uri.encode(id)}"
}

/** `DiscoveryActions` nyata: membuka detail rekaman dan memindahkan kueri ke tab Cari. */
class DiscoveryActionsImpl : DiscoveryActions {
    override fun openRecord(nav: NavController, recordId: String) {
        nav.navigate(DiscoveryRoutes.record(recordId))
    }

    override fun searchFor(nav: NavController, query: String) {
        DiscoveryRuntime.requestQuery(query)
        nav.navigate(DiscoveryRoutes.HOME) { launchSingleTop = true }
    }
}

/**
 * `AccessActions` nyata (dipakai detail rekaman, perpustakaan A3, dan pembaca PDF A3): satu ketukan
 * "Buka versi gratis" me-resolve opsi akses lalu membuka URL-nya di browser; "buka arsip" membuka
 * URL Wayback. Tanpa URL yang sah, hasilnya kegagalan yang ditampilkan UI.
 */
class DiscoveryAccessActions(private val repository: DiscoveryRepository) : AccessActions {
    override suspend fun openFree(activity: Activity, record: RecordUi): Result<Unit> {
        val options = repository.resolveAccess(record.id).getOrElse { return Result.failure(it) }
        val url = options.firstNotNullOfOrNull { it.url?.takeIf { u -> u.startsWith("https://") || u.startsWith("http://") } }
            ?: return Result.failure(IllegalStateException("tidak ada versi gratis yang ditemukan"))
        return open(activity, url)
    }

    override suspend fun openArchived(activity: Activity, url: String): Result<Unit> = open(activity, url)

    private fun open(activity: Activity, url: String): Result<Unit> = runCatching {
        val uri = Uri.parse(url)
        require(uri.scheme == "https" || uri.scheme == "http") { "skema URL tidak didukung" }
        activity.startActivity(Intent(Intent.ACTION_VIEW, uri))
    }
}
