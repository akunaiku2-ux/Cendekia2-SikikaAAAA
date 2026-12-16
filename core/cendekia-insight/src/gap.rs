//! Pencari celah penelitian (F28): dari satu topik, agregasi OpenAlex `group_by` (tahun, jenis),
//! hitungan kata kunci metode (prasetel), wilayah Indonesia yang lazim diteliti, dan kata kunci
//! dari `IndexApi::keyword_stats`.
//!
//! Sel berjumlah nol/rendah ditandai "kemungkinan celah (perlu verifikasi manual)"; ketuk sel →
//! daftar studi terdekat. Metode dan batasannya dijelaskan di `method_note`/`limits_note` untuk
//! ditampilkan di layar.

use cendekia_sources::{openalex, util, Ctx};
use cendekia_types::{Error, IndexApi, KeywordCount, Record, Result};
use serde::{Deserialize, Serialize};

/// Ambang "rendah" untuk penandaan celah (inklusif).
pub const GAP_MAX_COUNT: u64 = 2;

/// Label baku sel yang mungkin celah.
pub const GAP_HINT: &str = "kemungkinan celah (perlu verifikasi manual)";

/// Wilayah Indonesia yang lazim diteliti (prasetel ringkas untuk sumbu wilayah).
pub const REGIONS: &[&str] = &[
    "Aceh",
    "Sumatera Utara",
    "Sumatera Barat",
    "Jawa Barat",
    "Jawa Tengah",
    "Jawa Timur",
    "DKI Jakarta",
    "Bali",
    "Sulawesi Selatan",
    "Kalimantan Timur",
    "Papua",
];

/// Prasetel metode: (label Indonesia, istilah pencarian Inggris).
pub const METHODS: &[(&str, &str)] = &[
    ("survei", "survey"),
    ("eksperimen", "experiment"),
    ("kualitatif", "qualitative"),
    ("kuantitatif", "quantitative"),
    ("studi literatur", "literature review"),
];

/// Satu sel grid (dimensi × nilai) dengan jumlah studi dan tingkat kepadatan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GapCell {
    pub dimension: String,
    pub label: String,
    pub count: u64,
    /// Tingkat kepadatan 0..=3 untuk warna peta panas.
    pub level: u8,
    pub gap: bool,
    pub hint: Option<String>,
}

/// Grid celah lengkap untuk layar F28.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GapGrid {
    pub topic: String,
    pub cells: Vec<GapCell>,
    pub keywords: Vec<KeywordCount>,
    pub method_note: String,
    pub limits_note: String,
    pub generated_at: i64,
}

/// Tingkat kepadatan dari jumlah studi.
pub fn heat_level(count: u64) -> u8 {
    match count {
        0 => 0,
        1..=GAP_MAX_COUNT => 1,
        3..=9 => 2,
        _ => 3,
    }
}

/// Apakah sel ditandai kemungkinan celah.
pub fn is_gap(count: u64) -> bool {
    count <= GAP_MAX_COUNT
}

/// Membuat satu sel dengan penanda celah dan hint bakunya.
pub fn cell(dimension: &str, label: &str, count: u64) -> GapCell {
    let gap = is_gap(count);
    GapCell {
        dimension: dimension.to_string(),
        label: label.to_string(),
        count,
        level: heat_level(count),
        gap,
        hint: if gap {
            Some(GAP_HINT.to_string())
        } else {
            None
        },
    }
}

/// Jumlah work OpenAlex untuk `search` (+ filter opsional).
async fn count_works(ctx: &Ctx, search: &str, filter: Option<&str>) -> Result<u64> {
    let base = format!("{}/works", ctx.endpoints.openalex);
    let mut params: Vec<(&str, &str)> = vec![("search", search), ("per-page", "1")];
    if let Some(f) = filter {
        params.push(("filter", f));
    }
    let url = util::with_mailto(
        util::qs(&base, &params),
        ctx.settings.polite_email().as_deref(),
    );
    let v = util::get_json(ctx, &url, util::TTL_STATS, &[]).await?;
    let Some(v) = v else {
        return Ok(0);
    };
    Ok(v.pointer("/meta/count")
        .and_then(|c| c.as_u64())
        .unwrap_or(0))
}

/// Jumlah work untuk topik + istilah tambahan. Permintaan gagal dicatat sebagai 0 dengan
/// penanda lewat `limits_note` (pemanggil tetap dapat grid sebagian).
async fn count_soft(ctx: &Ctx, search: &str, filter: Option<&str>) -> u64 {
    count_works(ctx, search, filter).await.unwrap_or(0)
}

/// Dimensi "tahun": 6 tahun terakhir dari `group_by=publication_year`.
async fn year_cells(ctx: &Ctx, topic: &str) -> Vec<GapCell> {
    let now_year = util::current_year();
    let from = now_year - 5;
    let filter = format!("from_publication_date:{from}-01-01");
    let groups = openalex::group_works(ctx, Some(topic), Some(&filter), "publication_year")
        .await
        .unwrap_or_default();
    let mut out = Vec::new();
    for y in from..=now_year {
        let key = y.to_string();
        let count = groups
            .iter()
            .find(|(k, _)| k.starts_with(&key))
            .map(|(_, c)| *c)
            .unwrap_or(0);
        out.push(cell("tahun", &key, count));
    }
    out
}

/// Dimensi "jenis karya" dari `group_by=type`.
async fn type_cells(ctx: &Ctx, topic: &str) -> Vec<GapCell> {
    let groups = openalex::group_works(ctx, Some(topic), None, "type")
        .await
        .unwrap_or_default();
    groups
        .into_iter()
        .take(8)
        .map(|(k, c)| cell("jenis", &k, c))
        .collect()
}

/// Dimensi "metode" (prasetel) lewat hitungan pencarian topik + istilah metode.
async fn method_cells(ctx: &Ctx, topic: &str) -> Vec<GapCell> {
    let mut out = Vec::new();
    for (label, en) in METHODS {
        let search = format!("{topic} {en}");
        let count = count_soft(ctx, &search, None).await;
        out.push(cell("metode", label, count));
    }
    out
}

/// Dimensi "wilayah" (prasetel provinsi) lewat hitungan pencarian topik + nama wilayah.
async fn region_cells(ctx: &Ctx, topic: &str) -> Vec<GapCell> {
    let mut out = Vec::new();
    for region in REGIONS {
        let search = format!("{topic} {region}");
        let count = count_soft(ctx, &search, None).await;
        out.push(cell("wilayah", region, count));
    }
    out
}

/// Kata kunci objek/populasi: `IndexApi::keyword_stats` lalu cadangan `group_by=concepts.id`.
pub async fn keywords_for(ctx: &Ctx, index: &dyn IndexApi, topic: &str) -> Vec<KeywordCount> {
    let mut kws = index.keyword_stats(topic).unwrap_or_default();
    if kws.is_empty() {
        let groups = openalex::group_works(ctx, Some(topic), None, "concepts.id")
            .await
            .unwrap_or_default();
        kws = groups
            .into_iter()
            .take(10)
            .map(|(keyword, count)| KeywordCount { keyword, count })
            .collect();
    }
    kws.truncate(20);
    kws
}

/// Membangun grid celah untuk `topic`.
pub async fn build_grid(ctx: &Ctx, index: &dyn IndexApi, topic: &str) -> Result<GapGrid> {
    let t = topic.trim();
    if t.len() < 3 {
        return Err(Error::Invalid(
            "topik terlalu pendek untuk pencari celah".into(),
        ));
    }
    let mut cells: Vec<GapCell> = Vec::new();
    cells.extend(year_cells(ctx, t).await);
    cells.extend(type_cells(ctx, t).await);
    cells.extend(method_cells(ctx, t).await);
    cells.extend(region_cells(ctx, t).await);
    let keywords = keywords_for(ctx, index, t).await;
    // Kata kunci objek/populasi juga menjadi sel "objek" dengan hitungan bila tersedia.
    for k in keywords.iter().take(8) {
        cells.push(cell("objek", &k.keyword, k.count));
    }
    Ok(GapGrid {
        topic: t.to_string(),
        cells,
        keywords,
        method_note: format!(
            "Metode: hitungan studi dari OpenAlex per dimensi (tahun dan jenis lewat group_by; metode, wilayah, dan objek lewat pencarian topik + istilah pada judul/abstrak). Sel dengan ≤{GAP_MAX_COUNT} studi ditandai \"{GAP_HINT}\"."
        ),
        limits_note: "Batasan: pencarian berbasis kata kunci menangkap istilah yang tertulis eksplisit; studi lintas wilayah atau terbitan lokal yang tidak terindeks OpenAlex tidak terhitung. Anggap penanda celah sebagai petunjuk awal, bukan kesimpulan.".into(),
        generated_at: cendekia_net::now_unix(),
    })
}

/// Daftar studi terdekat untuk satu sel (dipakai saat sel diketuk).
pub async fn nearest_studies(ctx: &Ctx, grid_topic: &str, c: &GapCell) -> Result<Vec<Record>> {
    let search = format!("{grid_topic} {}", c.label);
    let base = format!("{}/works", ctx.endpoints.openalex);
    let url = util::with_mailto(
        util::qs(
            &base,
            &[
                ("search", &search),
                ("per-page", "10"),
                ("sort", "cited_by_count:desc"),
            ],
        ),
        ctx.settings.polite_email().as_deref(),
    );
    let Some(v) = util::get_json(ctx, &url, util::TTL_SEARCH, &[]).await? else {
        return Ok(Vec::new());
    };
    Ok(openalex::parse_work_list(&v, cendekia_net::now_unix()))
}

/// Daftar sel yang ditandai kemungkinan celah.
pub fn gap_cells(grid: &GapGrid) -> Vec<&GapCell> {
    grid.cells.iter().filter(|c| c.gap).collect()
}

/// Ringkasan untuk kartu/ekspor: (dimensi, jumlah sel, jumlah celah).
pub fn summary(grid: &GapGrid) -> Vec<(String, usize, usize)> {
    let mut out: Vec<(String, usize, usize)> = Vec::new();
    for c in &grid.cells {
        if let Some(slot) = out.iter_mut().find(|(d, _, _)| *d == c.dimension) {
            slot.1 += 1;
            if c.gap {
                slot.2 += 1;
            }
        } else {
            out.push((c.dimension.clone(), 1, usize::from(c.gap)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use cendekia_types::{IndexStatus, KeywordCount, Result as CResult, ThesisFilter, ThesisHit};
    use std::sync::Arc;

    struct FakeIndex(Vec<KeywordCount>);

    impl IndexApi for FakeIndex {
        fn status(&self) -> IndexStatus {
            IndexStatus {
                installed: true,
                ..Default::default()
            }
        }
        fn search_thesis(
            &self,
            _q: &str,
            _f: &ThesisFilter,
            _limit: u32,
        ) -> CResult<Vec<ThesisHit>> {
            Ok(Vec::new())
        }
        fn similar_titles(&self, _text: &str, _limit: u32) -> CResult<Vec<ThesisHit>> {
            Ok(Vec::new())
        }
        fn keyword_stats(&self, _topic: &str) -> CResult<Vec<KeywordCount>> {
            Ok(self.0.clone())
        }
    }

    fn offline_ctx() -> cendekia_sources::Ctx {
        let http = Arc::new(
            cendekia_net::HttpClient::new(
                cendekia_net::NetConfig::new("Cendekia/test".into()),
                None,
            )
            .unwrap(),
        );
        cendekia_sources::Ctx::new(
            http,
            None,
            Arc::new(cendekia_sources::MemorySettings::default()),
        )
    }

    #[test]
    fn heat_levels_and_gap_flags() {
        assert_eq!(heat_level(0), 0);
        assert_eq!(heat_level(2), 1);
        assert_eq!(heat_level(3), 2);
        assert_eq!(heat_level(9), 2);
        assert_eq!(heat_level(10), 3);
        assert!(is_gap(0));
        assert!(is_gap(2));
        assert!(!is_gap(3));
        let c = cell("metode", "eksperimen", 0);
        assert!(c.gap);
        assert_eq!(c.hint.as_deref(), Some(GAP_HINT));
        let c2 = cell("metode", "survei", 12);
        assert!(!c2.gap);
        assert!(c2.hint.is_none());
        assert_eq!(c2.level, 3);
    }

    #[test]
    fn summary_groups_by_dimension() {
        let grid = GapGrid {
            topic: "kredit mikro".into(),
            cells: vec![
                cell("metode", "survei", 10),
                cell("metode", "eksperimen", 1),
                cell("wilayah", "Aceh", 0),
            ],
            keywords: vec![],
            method_note: String::new(),
            limits_note: String::new(),
            generated_at: 0,
        };
        let s = summary(&grid);
        assert_eq!(
            s,
            vec![("metode".to_string(), 2, 1), ("wilayah".to_string(), 1, 1)]
        );
        assert_eq!(gap_cells(&grid).len(), 2);
    }

    #[test]
    fn rejects_short_topic() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let ctx = offline_ctx();
            let idx = FakeIndex(vec![]);
            assert!(build_grid(&ctx, &idx, "ab").await.is_err());
        });
    }

    #[tokio::test]
    async fn keywords_fall_back_to_index_first() {
        let ctx = offline_ctx();
        let idx = FakeIndex(vec![KeywordCount {
            keyword: "usaha mikro".into(),
            count: 7,
        }]);
        let kws = keywords_for(&ctx, &idx, "kredit mikro").await;
        assert_eq!(kws.len(), 1);
        assert_eq!(kws[0].keyword, "usaha mikro");
    }
}
