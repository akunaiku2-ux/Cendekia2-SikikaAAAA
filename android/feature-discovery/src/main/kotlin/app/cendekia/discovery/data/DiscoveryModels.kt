package app.cendekia.discovery.data

/** Mode pencarian pada tab Cari (dokumen 7.6). */
enum class SearchMode {
    All,
    Article,
    Book,
    Dataset,
    Thesis,
    Regulation,
}

/** Status satu penyedia setelah fan-out, untuk chip status di atas daftar hasil. */
data class SourceStatusUi(val source: String, val label: String, val ok: Boolean, val count: Int?, val reason: String?)

/** Satu rekaman hasil pencarian (field yang ditampilkan di kartu). */
data class DiscoveryRecordUi(
    val id: String,
    val title: String,
    val authors: String,
    val year: Int?,
    val venue: String?,
    val kind: String?,
    val doi: String?,
    val citationCount: Int?,
    val oa: Boolean,
    val isRetracted: Boolean,
    val badges: List<String> = emptyList(),
    val source: String? = null,
)

/** Hasil satu pencarian: entri halaman ini + total + status sumber + kueri yang diperluas. */
data class SearchResultUi(
    val records: List<DiscoveryRecordUi>,
    val total: Int,
    val statuses: List<SourceStatusUi>,
    val expandedQuery: String?,
    val elapsedMs: Long,
)

/** Detail rekaman untuk layar `discovery/record/{id}`. */
data class RecordDetailUi(
    val record: DiscoveryRecordUi,
    val abstract: String?,
    val license: String?,
    val funders: List<String>,
    val provenance: List<String>,
    val retraction: String?,
    val access: List<AccessOptionUi>,
    val reviews: List<ReviewUi>,
    val similarOpen: List<DiscoveryRecordUi>,
)

data class AccessOptionUi(val label: String, val url: String?, val version: String?, val license: String?)

data class ReviewUi(val source: String, val text: String, val license: String?, val url: String?)

/** Kandidat indikator F08; `id` berawalan sumber (`worldbank:`, `bps:`, `ckan:`, …). */
data class IndicatorCandidateUi(val id: String, val title: String, val source: String)

/** Satu titik deret data; `x` = periode (mis. "2023"). */
data class SeriesPointUi(val x: String, val y: Double)

/** Deret data F08 dengan metadata atribusi. */
data class SeriesUi(
    val title: String,
    val unit: String?,
    val source: String,
    val sourceUrl: String?,
    val license: String?,
    val fetchedAt: String?,
    val points: List<SeriesPointUi>,
    val csv: String,
)

/** Hasil pencocokan klaim F21: klaim vs angka resmi, ditandai netral. */
data class ClaimCheckUi(
    val claimText: String,
    val claimValue: Double?,
    val officialTitle: String?,
    val officialValue: Double?,
    val officialYear: String?,
    val officialSource: String?,
    val note: String,
)

data class JournalIndicatorUi(val label: String, val value: String)

data class JournalCheckUi(val query: String, val indicators: List<JournalIndicatorUi>, val notes: List<String>)

data class AlertUi(val id: String, val query: String, val hours: Long, val enabled: Boolean)

/** Hasil satu kali jalan alert (F43): alert + rekaman yang belum pernah dilihat. */
data class AlertRunUi(val alert: AlertUi, val fresh: List<DiscoveryRecordUi>)

data class LinkCheckUi(val url: String, val alive: Boolean, val status: Int?, val archiveUrl: String?)

data class SavedSearchUi(val id: String, val query: String)

data class SourceInfoUi(val id: String, val title: String, val note: String, val requiresKey: Boolean, val enabled: Boolean)

data class GapCellUi(val row: String, val col: String, val count: Int, val gap: Boolean)

data class SimilarTitleUi(val title: String, val campus: String?, val year: Int?, val similarity: Double)

data class AuthorCandidateUi(
    val name: String,
    val affiliation: String?,
    val country: String?,
    val topics: List<String>,
    val works: List<String>,
    val orcid: String?,
    val sintaUrl: String?,
)

data class DatasetTraceUi(val title: String, val doi: String, val kind: String, val relation: String, val url: String?)

data class WikiReferenceUi(val title: String, val url: String, val doi: String?, val source: String)

data class WikiDoorUi(val topic: String, val entities: List<String>, val references: List<WikiReferenceUi>)
