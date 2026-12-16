//! Peringkat hasil (F07): Reciprocal Rank Fusion (k = 60) atas daftar peringkat tiap sumber,
//! skor BM25 dari FTS5 `disc_records_fts`, pengurutan `Sort`, dan penomoran halaman.
//!
//! RRF: `score(d) = Σ_sumber 1 / (k + rank_sumber(d))`. Setiap sumber menyumbang satu daftar
//! terurut; rekaman yang sudah didedup memakai `id_internal` sebagai kunci skor.

use cendekia_types::{Record, Sort};
use std::collections::HashMap;

/// Konstanta RRF (dokumen 4.3).
pub const RRF_K: f64 = 60.0;

/// Skor BM25 FTS5 dinormalisasi ke [0,1) dengan `b/(b+1)` untuk dicampur ke RRF.
pub const BM25_WEIGHT: f64 = 0.25;

/// Daftar terurut satu sumber.
#[derive(Debug, Clone)]
pub struct RankedList {
    pub source: String,
    pub ids: Vec<String>,
}

/// Mengumpulkan daftar peringkat dari hasil per sumber (sudah diurutkan sesuai relevansi sumber).
pub fn ranked_lists(per_source: &[(String, Vec<Record>)]) -> Vec<RankedList> {
    per_source
        .iter()
        .map(|(source, recs)| RankedList {
            source: source.clone(),
            ids: recs.iter().map(|r| r.id_internal.clone()).collect(),
        })
        .collect()
}

/// Skor RRF per `id_internal`.
pub fn rrf_scores(lists: &[RankedList]) -> HashMap<String, f64> {
    let mut scores: HashMap<String, f64> = HashMap::new();
    for list in lists {
        for (i, id) in list.ids.iter().enumerate() {
            let rank = (i + 1) as f64;
            *scores.entry(id.clone()).or_insert(0.0) += 1.0 / (RRF_K + rank);
        }
    }
    scores
}

/// Skor BM25 FTS5 → kontribusi [0,1): `b/(b+1)` (BM25 FTS5 selalu negatif kecil; pakai `-bm25()`).
pub fn normalize_bm25(bm25_positive: f64) -> f64 {
    if !bm25_positive.is_finite() || bm25_positive <= 0.0 {
        return 0.0;
    }
    bm25_positive / (bm25_positive + 1.0)
}

/// Skor akhir = RRF + BM25_WEIGHT × BM25 ternormalisasi.
pub fn final_score(rrf: f64, bm25: Option<f64>) -> f64 {
    rrf + BM25_WEIGHT * bm25.map(normalize_bm25).unwrap_or(0.0)
}

/// Satu entri hasil terurut.
#[derive(Debug, Clone, PartialEq)]
pub struct RankedEntry {
    pub record: Record,
    pub score: f64,
    pub rrf: f64,
    pub bm25: Option<f64>,
    /// Sumber yang menyumbang rekaman ini.
    pub sources: Vec<String>,
}

/// Menggabungkan rekaman unik (sudah dedup) dengan skor RRF/BM25 lalu mengurutkan.
///
/// - `records`: rekaman unik (kunci `id_internal`).
/// - `lists`: daftar peringkat per sumber (ID dari daftar sebelum dedup; setelah dedup gunakan
///   [`crate::dedup::merge_cluster`] yang mempertahankan kunci kuat, sehingga ID pada daftar perlu
///   dipetakan ke klaster lewat [`map_ids_to_cluster`]).
pub fn rank_records(
    records: Vec<Record>,
    lists: &[RankedList],
    id_map: &HashMap<String, String>,
    bm25: &HashMap<String, f64>,
    sort: Sort,
) -> Vec<RankedEntry> {
    // Petakan daftar sumber ke ID final (klaster).
    let mut mapped_lists: Vec<RankedList> = Vec::new();
    for l in lists {
        let mut ids: Vec<String> = Vec::new();
        for id in &l.ids {
            let final_id = id_map.get(id).cloned().unwrap_or_else(|| id.clone());
            if !ids.contains(&final_id) {
                ids.push(final_id);
            }
        }
        mapped_lists.push(RankedList {
            source: l.source.clone(),
            ids,
        });
    }
    let scores = rrf_scores(&mapped_lists);
    let mut entries: Vec<RankedEntry> = records
        .into_iter()
        .map(|r| {
            let rrf = scores.get(&r.id_internal).copied().unwrap_or(0.0);
            let b = bm25.get(&r.id_internal).copied();
            let sources = {
                let mut s: Vec<String> = mapped_lists
                    .iter()
                    .filter(|l| l.ids.contains(&r.id_internal))
                    .map(|l| l.source.clone())
                    .collect();
                s.sort();
                s.dedup();
                s
            };
            RankedEntry {
                score: final_score(rrf, b),
                rrf,
                bm25: b,
                sources,
                record: r,
            }
        })
        .collect();
    sort_entries(&mut entries, sort);
    entries
}

/// Mengurutkan entri sesuai mode `Sort`. Seri diputus oleh sitasi, tahun terbaru, lalu judul.
pub fn sort_entries(entries: &mut [RankedEntry], sort: Sort) {
    match sort {
        Sort::Relevance => entries.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| {
                    b.record
                        .citation_count
                        .unwrap_or(0)
                        .cmp(&a.record.citation_count.unwrap_or(0))
                })
                .then_with(|| b.record.year.unwrap_or(0).cmp(&a.record.year.unwrap_or(0)))
                .then_with(|| a.record.title.cmp(&b.record.title))
        }),
        Sort::Newest => entries.sort_by(|a, b| {
            b.record
                .year
                .unwrap_or(0)
                .cmp(&a.record.year.unwrap_or(0))
                .then_with(|| {
                    b.score
                        .partial_cmp(&a.score)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .then_with(|| {
                    b.record
                        .citation_count
                        .unwrap_or(0)
                        .cmp(&a.record.citation_count.unwrap_or(0))
                })
                .then_with(|| a.record.title.cmp(&b.record.title))
        }),
        Sort::MostCited => entries.sort_by(|a, b| {
            b.record
                .citation_count
                .unwrap_or(0)
                .cmp(&a.record.citation_count.unwrap_or(0))
                .then_with(|| {
                    b.score
                        .partial_cmp(&a.score)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .then_with(|| b.record.year.unwrap_or(0).cmp(&a.record.year.unwrap_or(0)))
                .then_with(|| a.record.title.cmp(&b.record.title))
        }),
    }
}

/// Memetakan ID sumber (sebelum dedup) ke `id_internal` klaster hasil penggabungan.
pub fn map_ids_to_cluster(clusters: &[crate::dedup::Cluster]) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for c in clusters {
        let merged = crate::dedup::merge_cluster(c);
        for m in &c.members {
            map.insert(m.id_internal.clone(), merged.id_internal.clone());
        }
        // Kunci kuat juga dipetakan ke ID final.
        for k in &c.keys {
            map.insert(k.label(), merged.id_internal.clone());
        }
    }
    map
}

/// Potong halaman (1-based) dari daftar terurut. Mengembalikan `(halaman, total)`.
pub fn paginate<T: Clone>(entries: &[T], page: u32, page_size: u32) -> (Vec<T>, usize) {
    let page = page.max(1) as usize;
    let size = page_size.clamp(1, 100) as usize;
    let start = (page - 1).saturating_mul(size);
    let slice = if start >= entries.len() {
        Vec::new()
    } else {
        let end = (start + size).min(entries.len());
        entries[start..end].to_vec()
    };
    (slice, entries.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use cendekia_types::{Kind, Provenance};

    fn rec(id: &str, year: Option<i32>, cites: Option<u64>) -> Record {
        Record {
            id_internal: id.to_string(),
            kind: Kind::Article,
            title: format!("Judul {id}"),
            year,
            citation_count: cites,
            fetched_at: 1,
            provenance: vec![Provenance {
                field: "all".into(),
                source: "x".into(),
                fetched_at: 1,
            }],
            ..Default::default()
        }
    }

    #[test]
    fn rrf_favors_documents_ranked_by_many_sources() {
        let lists = vec![
            RankedList {
                source: "openalex".into(),
                ids: vec!["a".into(), "b".into()],
            },
            RankedList {
                source: "crossref".into(),
                ids: vec!["b".into(), "c".into()],
            },
        ];
        let scores = rrf_scores(&lists);
        let b = scores["b"];
        assert!((b - (1.0 / 62.0 + 1.0 / 61.0)).abs() < 1e-12);
        let a = scores["a"];
        assert!((a - 1.0 / 61.0).abs() < 1e-12);
        assert!(b > a);
        assert_eq!(scores["c"], 1.0 / 62.0);
    }

    #[test]
    fn empty_lists_yield_zero_scores() {
        let scores = rrf_scores(&[]);
        assert!(scores.is_empty());
    }

    #[test]
    fn ranking_uses_rrf_and_bm25_and_maps_clusters() {
        let records = vec![
            rec("doi:10.1/a", Some(2020), Some(5)),
            rec("doi:10.1/b", Some(2024), Some(50)),
        ];
        let lists = vec![
            RankedList {
                source: "openalex".into(),
                ids: vec!["doi:10.1/a".into(), "doi:10.1/b".into()],
            },
            RankedList {
                source: "crossref".into(),
                ids: vec!["doi:10.1/a".into()],
            },
        ];
        let mut bm25 = HashMap::new();
        bm25.insert("doi:10.1/b".to_string(), 4.0);
        let map = HashMap::new();
        let ranked = rank_records(records, &lists, &map, &bm25, Sort::Relevance);
        // a: RRF = 1/61 + 1/61 = 0.03279; b: 1/62 + 0.25*(4/5)=0.01613+0.2=0.21613 → b unggul.
        assert_eq!(ranked[0].record.id_internal, "doi:10.1/b");
        assert!((ranked[0].score - (1.0 / 62.0 + 0.2)).abs() < 1e-9);
        assert_eq!(
            ranked[1].sources,
            vec!["crossref".to_string(), "openalex".to_string()]
        );
    }

    #[test]
    fn sort_modes_order_correctly() {
        let records = vec![
            rec("a", Some(2010), Some(100)),
            rec("b", Some(2024), Some(1)),
            rec("c", Some(2020), Some(50)),
        ];
        let lists = vec![RankedList {
            source: "s".into(),
            ids: vec!["a".into(), "c".into(), "b".into()],
        }];
        let map = HashMap::new();
        let bm = HashMap::new();
        let newest = rank_records(records.clone(), &lists, &map, &bm, Sort::Newest);
        assert_eq!(
            newest
                .iter()
                .map(|e| e.record.id_internal.as_str())
                .collect::<Vec<_>>(),
            vec!["b", "c", "a"]
        );
        let cited = rank_records(records.clone(), &lists, &map, &bm, Sort::MostCited);
        assert_eq!(
            cited
                .iter()
                .map(|e| e.record.id_internal.as_str())
                .collect::<Vec<_>>(),
            vec!["a", "c", "b"]
        );
        let rel = rank_records(records, &lists, &map, &bm, Sort::Relevance);
        assert_eq!(
            rel.iter()
                .map(|e| e.record.id_internal.as_str())
                .collect::<Vec<_>>(),
            vec!["a", "c", "b"]
        );
    }

    #[test]
    fn pagination_returns_requested_slice_and_total() {
        let items: Vec<u32> = (0..25).collect();
        let (page2, total) = paginate(&items, 2, 10);
        assert_eq!(total, 25);
        assert_eq!(page2, (10..20).collect::<Vec<_>>());
        let (page4, _) = paginate(&items, 4, 10);
        assert!(page4.is_empty());
        let (page0, _) = paginate(&items, 0, 10);
        assert_eq!(page0, (0..10).collect::<Vec<_>>());
    }

    #[test]
    fn cluster_id_map_links_member_ids() {
        let mut a = rec("crossref-x", Some(2020), None);
        a.doi = Some("10.1/a".into());
        let mut b = rec("openalex-W1", Some(2020), None);
        b.doi = Some("10.1/a".into());
        let clusters = crate::dedup::cluster(vec![a, b]);
        let map = map_ids_to_cluster(&clusters);
        assert_eq!(
            map.get("crossref-x").map(String::as_str),
            Some("doi:10.1/a")
        );
        assert_eq!(
            map.get("openalex-W1").map(String::as_str),
            Some("doi:10.1/a")
        );
    }
}
