//! Indeks statis (F56). Shard FTS5 dibangun oleh `tools/harvest` dan dipasang setelah sha256 cocok.
//! Tanpa shard, `NotInstalledIndex` melaporkan dirinya belum terpasang dan setiap pencarian `Unavailable`.

pub mod manifest;
pub mod reader;
pub mod shard;

pub use reader::ShardIndex;

use cendekia_types::{Error, IndexApi, IndexStatus, KeywordCount, Result, ThesisFilter, ThesisHit};

#[derive(Debug, Default)]
pub struct NotInstalledIndex;

impl IndexApi for NotInstalledIndex {
    fn status(&self) -> IndexStatus {
        IndexStatus::default()
    }
    fn search_thesis(&self, _q: &str, _f: &ThesisFilter, _limit: u32) -> Result<Vec<ThesisHit>> {
        Err(Error::Unavailable("index not installed".into()))
    }
    fn similar_titles(&self, _text: &str, _limit: u32) -> Result<Vec<ThesisHit>> {
        Err(Error::Unavailable("index not installed".into()))
    }
    fn keyword_stats(&self, _topic: &str) -> Result<Vec<KeywordCount>> {
        Err(Error::Unavailable("index not installed".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shard::{ShardRow, ShardWriter};
    use cendekia_types::Kind;

    fn row(id: &str, judul: &str, tahun: i32, jenis: &str, subjek: &[&str]) -> ShardRow {
        ShardRow {
            id: id.into(),
            judul: judul.into(),
            penulis: vec!["Siti Aminah".into()],
            tahun: Some(tahun),
            jenis: jenis.into(),
            repositori: "repo-a".into(),
            url: format!("https://example.org/{id}"),
            doi: None,
            abstrak: "x".repeat(700),
            subjek: subjek.iter().map(|s| s.to_string()).collect(),
            bahasa: "id".into(),
        }
    }

    fn build(name: &str, rows: &[ShardRow]) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!("{name}-{}.sqlite", std::process::id()));
        let w = ShardWriter::create(&path).expect("create");
        for r in rows {
            w.insert(r).expect("insert");
        }
        assert_eq!(w.finish().expect("finish"), rows.len() as u64);
        path
    }

    #[test]
    fn not_installed_refuses_queries() {
        let idx = NotInstalledIndex;
        assert!(!idx.status().installed);
        assert!(idx.similar_titles("judul", 5).is_err());
    }

    #[test]
    fn search_filters_by_year_and_kind_and_dedups_ids() {
        let a = build(
            "idx-a",
            &[
                row(
                    "1",
                    "Analisis Kredit Mikro di Aceh",
                    2021,
                    "thesis",
                    &["ekonomi", "kredit"],
                ),
                row("2", "Kredit Usaha Rakyat", 2019, "article", &["ekonomi"]),
            ],
        );
        let b = build(
            "idx-b",
            &[row(
                "1",
                "Analisis Kredit Mikro di Aceh",
                2021,
                "thesis",
                &[],
            )],
        );
        let idx = ShardIndex::open(&[a, b], Some("2026-12-14".into())).expect("open");
        let status = idx.status();
        assert!(status.installed);
        assert_eq!(status.shard_count, 2);
        assert_eq!(status.record_count, 3);

        let hits = idx
            .search_thesis("kredit", &ThesisFilter::default(), 10)
            .expect("search");
        assert_eq!(hits.len(), 2, "id 1 muncul di dua shard, hanya satu hasil");

        let filtered = idx
            .search_thesis(
                "kredit",
                &ThesisFilter {
                    year_from: Some(2020),
                    kind: Some(Kind::Thesis),
                    ..Default::default()
                },
                10,
            )
            .expect("filtered");
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].id, "1");
        assert_eq!(filtered[0].authors, vec!["Siti Aminah".to_string()]);
    }

    #[test]
    fn quotes_in_query_do_not_break_match() {
        let a = build("idx-q", &[row("9", "Judul Uji", 2020, "other", &[])]);
        let idx = ShardIndex::open(&[a], None).expect("open");
        assert!(idx
            .search_thesis("\" OR judul", &ThesisFilter::default(), 5)
            .is_ok());
    }

    #[test]
    fn keyword_stats_counts_co_occurring_subjects() {
        let a = build(
            "idx-k",
            &[
                row(
                    "1",
                    "Kredit mikro",
                    2020,
                    "thesis",
                    &["ekonomi", "keuangan"],
                ),
                row("2", "Kredit rakyat", 2020, "thesis", &["ekonomi"]),
            ],
        );
        let idx = ShardIndex::open(&[a], None).expect("open");
        let stats = idx.keyword_stats("kredit").expect("stats");
        assert_eq!(
            stats[0],
            KeywordCount {
                keyword: "ekonomi".into(),
                count: 2
            }
        );
    }
}
