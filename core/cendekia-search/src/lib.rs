//! Mesin pencarian Cendekia (Agen 2): normalisasi NFKC, deteksi bahasa, pola DOI/ISBN/arXiv/PMID,
//! pemeriksaan ISBN-13, penguraian kueri, deduplikasi (DOI/ISBN-13/arXiv/PMID + kunci lemah
//! Jaro-Winkler ≥ 0,94), penggabungan RRF k=60 (+ BM25 FTS5), urutan `Sort`, fan-out paralel ke
//! semua penyedia, ekspansi lintas bahasa (F06), dan cache SQLite `disc_*`.
//!
//! Modul dibagi agar tiap bagian dapat diuji murni tanpa jaringan:
//! - [`ident`]: pola identitas + ISBN + Jaro-Winkler
//! - [`normalize`]: NFKC + tokenisasi + stemming ringan + deteksi bahasa + ekspansi istilah
//! - [`query`]: penguraian kueri → `QueryPlan`
//! - [`dedup`]: pengelompokan duplikat & penggabungan `Record`
//! - [`rank`]: RRF k=60, BM25 FTS5, pengurutan, penomoran halaman
//! - [`orchestrator`]: eksekusi fan-out (paralel terbatas) + penyimpanan

pub mod dedup;
pub mod engine;
pub mod ident;
pub mod normalize;
pub mod orchestrator;
pub mod query;
pub mod rank;
pub mod store_ext;

pub use engine::SearchEngine;
pub use orchestrator::{DiscoveryEngine, SearchOutcome};

/// Bogus kunci yang dipakai saat menulis ke tabel FTS5.
pub const RRF_K: f64 = 60.0;
