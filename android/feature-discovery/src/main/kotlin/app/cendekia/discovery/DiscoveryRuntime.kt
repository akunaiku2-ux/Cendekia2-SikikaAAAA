package app.cendekia.discovery

import app.cendekia.contracts.Notifier
import app.cendekia.discovery.data.DiscoveryRepository
import app.cendekia.discovery.data.UnwiredDiscoveryRepository

/**
 * Titik sambung proses untuk modul penemuan. `DiscoveryModule` mengisi [repository] dari
 * konstruktornya; saat `ffi_discovery.rs` tersedia, A1/AppGraph cukup memberi implementasi FFI
 * lewat konstruktor itu tanpa mengubah layar. Worker latar dan aksi lintas-layar membaca objek ini.
 */
object DiscoveryRuntime {
    @Volatile
    var repository: DiscoveryRepository = UnwiredDiscoveryRepository

    /** Penerima notifikasi (F43) milik A1; `null` berarti notifikasi dilewati. */
    @Volatile
    var notifier: Notifier? = null

    /** Kueri yang diminta `DiscoveryActions.searchFor`; dikonsumsi layar Cari lalu dikosongkan. */
    @Volatile
    private var pendingQuery: String? = null

    fun requestQuery(query: String) {
        pendingQuery = query
    }

    fun takePendingQuery(): String? {
        val q = pendingQuery
        pendingQuery = null
        return q
    }

    /** DOI yang diteruskan detail rekaman ke layar Jejak dataset (F31). */
    @Volatile
    private var pendingTraceDoi: String? = null

    fun requestTrace(doi: String) {
        pendingTraceDoi = doi
    }

    fun takePendingTrace(): String? {
        val d = pendingTraceDoi
        pendingTraceDoi = null
        return d
    }
}
