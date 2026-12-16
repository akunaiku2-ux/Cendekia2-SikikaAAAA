package app.cendekia.discovery.data

/**
 * Antarmuka data tab Cari dan layar penemuan. Implementasi nyata akan membungkus binding UniFFI
 * `ffi_discovery.rs`; sampai dependensi FFI milik Agen 1 tersedia, dipakai [UnwiredDiscoveryRepository]
 * yang mengembalikan galat jelas (tanpa crash) sehingga layar tetap dapat dibuka.
 */
interface DiscoveryRepository {
    suspend fun search(
        query: String,
        mode: SearchMode,
        oaOnly: Boolean,
        yearFrom: Int?,
        yearTo: Int?,
        sort: SearchSort,
        expandCrossLang: Boolean,
        page: Int,
    ): Result<SearchResultUi>

    suspend fun record(id: String): Result<RecordDetailUi>

    /** F22 — peta sitasi untuk satu rekaman; `perSide` = batas tiap arah (50–100). */
    suspend fun citationMap(recordId: String, perSide: Int): Result<CitationMapUi>

    /** F23 — konteks sitasi (kutipan + intent) untuk satu rekaman. */
    suspend fun citationContexts(recordId: String): Result<CitationContextReportUi>

    suspend fun history(): Result<List<String>>
    suspend fun savedSearches(): Result<List<SavedSearchUi>>
    suspend fun saveSearch(query: String, alertHours: Long?): Result<Unit>
    suspend fun sourceStatuses(): Result<List<SourceStatusUi>>
    /** F04 mode 2: apakah indeks skripsi lokal (F56) terpasang; `false` → tawarkan Pengaturan → Indeks. */
    suspend fun thesisIndexInstalled(): Result<Boolean>

    suspend fun resolveAccess(recordId: String): Result<List<AccessOptionUi>>
    suspend fun checkLink(url: String): Result<LinkCheckUi>
    suspend fun archiveLookup(url: String): Result<String?>
    /** F11 "arsipkan sekarang" (Save Page Now; butuh kunci SPN milik pengguna). */
    suspend fun archiveNow(url: String): Result<String?>
    /** URL tautan perpustakaan yang perlu diperiksa ulang (dari `LibraryApi::all_links`). */
    suspend fun linksToCheck(): Result<List<String>>

    suspend fun findIndicators(text: String): Result<List<IndicatorCandidateUi>>
    suspend fun fetchSeries(candidateId: String, from: Int, to: Int): Result<SeriesUi>
    /**
     * F03 — simpan CSV deret ke berkas lokal (lewat `DownloadApi`/penyimpanan aplikasi) dan
     * kembalikan referensi berkas untuk rute `library/stats/analyze?file=…`.
     */
    suspend fun exportSeriesCsv(series: SeriesUi): Result<String>
    suspend fun verifyClaim(text: String): Result<ClaimCheckUi>

    suspend fun journalCheck(input: String): Result<JournalCheckUi>
    suspend fun alerts(): Result<List<AlertUi>>
    suspend fun runAlerts(): Result<List<AlertRunUi>>
    suspend fun setAlertEnabled(id: String, enabled: Boolean): Result<Unit>

    suspend fun gapGrid(topic: String): Result<List<GapCellUi>>
    suspend fun novelty(input: String): Result<List<SimilarTitleUi>>
    suspend fun topicDensity(input: String): Result<List<TopicDensityUi>>
    suspend fun supervisors(topic: String): Result<List<AuthorCandidateUi>>
    suspend fun datasetTrace(doi: String): Result<List<DatasetTraceUi>>
    suspend fun wikiDoor(topic: String): Result<WikiDoorUi>

    suspend fun sources(): Result<List<SourceInfoUi>>
    suspend fun setSourceEnabled(id: String, enabled: Boolean): Result<Unit>
    /** Urutan prioritas sumber (indeks 0 = paling diutamakan); disimpan di `disc_prefs`. */
    suspend fun setSourceOrder(ids: List<String>): Result<Unit>
    /** Batas waktu per penyedia (detik, 5–60). */
    suspend fun sourceTimeout(): Result<Int>
    suspend fun setSourceTimeout(seconds: Int): Result<Unit>
    suspend fun campusProxy(): Result<String?>
    suspend fun setCampusProxy(prefix: String): Result<Unit>
    suspend fun alertHours(): Result<Long>
    suspend fun setAlertHours(hours: Long): Result<Unit>
}

/** Galat seragam saat layanan Rust belum tersambung. */
class DiscoveryUnavailable : IllegalStateException("discovery service is not wired to the Rust core yet")

/**
 * Implementasi sementara sampai FFI tersedia. Semua operasi mengembalikan kegagalan
 * [DiscoveryUnavailable]; UI menampilkan `disc_unavailable`.
 */
object UnwiredDiscoveryRepository : DiscoveryRepository {
    private fun <T> unavailable(): Result<T> = Result.failure(DiscoveryUnavailable())

    override suspend fun search(
        query: String,
        mode: SearchMode,
        oaOnly: Boolean,
        yearFrom: Int?,
        yearTo: Int?,
        sort: SearchSort,
        expandCrossLang: Boolean,
        page: Int,
    ): Result<SearchResultUi> = unavailable()

    override suspend fun record(id: String): Result<RecordDetailUi> = unavailable()
    override suspend fun citationMap(recordId: String, perSide: Int): Result<CitationMapUi> = unavailable()
    override suspend fun citationContexts(recordId: String): Result<CitationContextReportUi> = unavailable()
    override suspend fun history(): Result<List<String>> = unavailable()
    override suspend fun savedSearches(): Result<List<SavedSearchUi>> = unavailable()
    override suspend fun saveSearch(query: String, alertHours: Long?): Result<Unit> = unavailable()
    override suspend fun sourceStatuses(): Result<List<SourceStatusUi>> = unavailable()
    override suspend fun thesisIndexInstalled(): Result<Boolean> = unavailable()

    override suspend fun resolveAccess(recordId: String): Result<List<AccessOptionUi>> = unavailable()
    override suspend fun checkLink(url: String): Result<LinkCheckUi> = unavailable()
    override suspend fun archiveLookup(url: String): Result<String?> = unavailable()
    override suspend fun archiveNow(url: String): Result<String?> = unavailable()
    override suspend fun linksToCheck(): Result<List<String>> = unavailable()

    override suspend fun findIndicators(text: String): Result<List<IndicatorCandidateUi>> = unavailable()
    override suspend fun fetchSeries(candidateId: String, from: Int, to: Int): Result<SeriesUi> = unavailable()
    override suspend fun exportSeriesCsv(series: SeriesUi): Result<String> = unavailable()
    override suspend fun verifyClaim(text: String): Result<ClaimCheckUi> = unavailable()

    override suspend fun journalCheck(input: String): Result<JournalCheckUi> = unavailable()
    override suspend fun alerts(): Result<List<AlertUi>> = unavailable()
    override suspend fun runAlerts(): Result<List<AlertRunUi>> = unavailable()
    override suspend fun setAlertEnabled(id: String, enabled: Boolean): Result<Unit> = unavailable()

    override suspend fun gapGrid(topic: String): Result<List<GapCellUi>> = unavailable()
    override suspend fun novelty(input: String): Result<List<SimilarTitleUi>> = unavailable()
    override suspend fun topicDensity(input: String): Result<List<TopicDensityUi>> = unavailable()
    override suspend fun supervisors(topic: String): Result<List<AuthorCandidateUi>> = unavailable()
    override suspend fun datasetTrace(doi: String): Result<List<DatasetTraceUi>> = unavailable()
    override suspend fun wikiDoor(topic: String): Result<WikiDoorUi> = unavailable()

    override suspend fun sources(): Result<List<SourceInfoUi>> = unavailable()
    override suspend fun setSourceEnabled(id: String, enabled: Boolean): Result<Unit> = unavailable()
    override suspend fun setSourceOrder(ids: List<String>): Result<Unit> = unavailable()
    override suspend fun sourceTimeout(): Result<Int> = unavailable()
    override suspend fun setSourceTimeout(seconds: Int): Result<Unit> = unavailable()
    override suspend fun campusProxy(): Result<String?> = unavailable()
    override suspend fun setCampusProxy(prefix: String): Result<Unit> = unavailable()
    override suspend fun alertHours(): Result<Long> = unavailable()
    override suspend fun setAlertHours(hours: Long): Result<Unit> = unavailable()
}
