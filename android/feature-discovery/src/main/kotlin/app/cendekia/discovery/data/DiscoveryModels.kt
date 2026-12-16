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

/** Urutan hasil (7.3 langkah 6: Relevansi, Terbaru, Paling banyak dikutip). */
enum class SearchSort {
    Relevance,
    Newest,
    MostCited,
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
    val licenseGuidance: String?,
    val attribution: String?,
    val funders: List<String>,
    val fundingQuote: String?,
    val conflictQuote: String?,
    val provenance: List<String>,
    val retraction: String?,
    val retractionNoticeUrl: String?,
    val access: List<AccessOptionUi>,
    val emailDraft: EmailDraftUi?,
    val campusProxyUrl: String?,
    val reviews: List<ReviewUi>,
    val similarOpen: List<DiscoveryRecordUi>,
    val urls: List<String>,
    val sourceIds: List<Pair<String, String>>,
    val subjects: List<String>,
    val lang: String?,
)

/** Draf surel ke penulis korespondensi (F10 jalur a). */
data class EmailDraftUi(
    val to: String?,
    val subject: String,
    val body: String,
    val addressSource: String,
    val mailto: String,
)

/** Satu node peta sitasi (F22). */
data class CitationNodeUi(
    val id: String,
    val title: String,
    val year: Int?,
    val citations: Int?,
    val isOpen: Boolean,
    val isRetracted: Boolean,
    val doi: String?,
    val role: String,
    val x: Float,
    val y: Float,
    val foundation: Boolean,
    val connector: Boolean,
)

/** Peta sitasi (F22): seed + node + sisi + catatan batas. */
data class CitationMapUi(
    val seedId: String,
    val seedTitle: String,
    val nodes: List<CitationNodeUi>,
    val edges: List<Pair<String, String>>,
    val note: String,
)

/** Satu kutipan konteks sitasi dengan intent (F23). */
data class CitationContextUi(
    val citingTitle: String,
    val citingDoi: String?,
    val citingYear: Int?,
    val intents: List<String>,
    val quotes: List<String>,
    val influential: Boolean,
)

/** Hasil F23 untuk satu artikel; `message` terisi bila data tidak tersedia. */
data class CitationContextReportUi(
    val contexts: List<CitationContextUi>,
    val message: String?,
)

/** Satu sel grid celah (F28) beserta contoh studi terdekat. */
data class GapStudyUi(val title: String, val year: Int?, val doi: String?)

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

data class JournalCheckUi(
    val query: String,
    val indicators: List<JournalIndicatorUi>,
    val notes: List<String>,
    val issn: String? = null,
    val publisher: String? = null,
    val isDoaj: Boolean? = null,
    val sintaBadge: String? = null,
)

/** Skor kemiripan judul (F29) — istilah "kemiripan", bukan plagiat. */
data class TopicDensityUi(val keyword: String, val count: Int)

data class AlertUi(val id: String, val query: String, val hours: Long, val enabled: Boolean)

/** Hasil satu kali jalan alert (F43): alert + rekaman yang belum pernah dilihat. */
data class AlertRunUi(val alert: AlertUi, val fresh: List<DiscoveryRecordUi>)

data class LinkCheckUi(val url: String, val alive: Boolean, val status: Int?, val archiveUrl: String?)

data class SavedSearchUi(val id: String, val query: String)

data class SourceInfoUi(
    val id: String,
    val title: String,
    val note: String,
    val requiresKey: Boolean,
    val enabled: Boolean,
    val priority: Int = 0,
)

data class GapCellUi(
    val row: String,
    val col: String,
    val count: Int,
    val gap: Boolean,
    val studies: List<GapStudyUi> = emptyList(),
)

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
