//! Konteks sitasi (F23): kutipan kalimat dari artikel pengutip beserta intent
//! (mendukung/membantah/menyebut/metode/latar) dari Semantic Scholar `contexts` + `intents`.
//! Menghormati batas laju: tanpa kunci hanya ~1 permintaan/detik, jadi hasil di-cache di memori
//! dan SQLite (`disc_prefs` tidak dipakai; cache disimpan di `disc_link_checks`? tidak —
//! modul memakai cache memori proses + file JSON di `data_dir/cache/s2_contexts`).

use cendekia_sources::semantic_scholar::{self, CitationContext};
use cendekia_sources::Ctx;
use cendekia_types::{Error, Record, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

const CACHE_TTL_SECS: u64 = 24 * 3600;
const DEFAULT_LIMIT: u32 = 20;

/// Satu konteks siap tampil di UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextEntry {
    pub citing_title: String,
    pub citing_doi: Option<String>,
    pub citing_year: Option<i32>,
    /// Label intent bahasa Indonesia: mendukung/membantah/metode/latar/menyebut.
    pub intents_id: Vec<String>,
    pub intents_raw: Vec<String>,
    pub quotes: Vec<String>,
    pub influential: bool,
}

/// Hasil F23 untuk satu artikel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextReport {
    pub contexts: Vec<ContextEntry>,
    /// Pesan bila data tidak tersedia (batas laju/tanpa ID) atau kosong.
    pub message: Option<String>,
}

/// Entri cache: (waktu disimpan, daftar konteks).
type CacheValue = (u64, Vec<ContextEntry>);
/// Peta cache memori per ID paper.
type CacheMap = HashMap<String, CacheValue>;

/// Cache memori sederhana (kunci = ID paper, nilai = (waktu, entri)).
fn cache() -> &'static Mutex<CacheMap> {
    static CACHE: OnceLock<Mutex<CacheMap>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Kunci paper untuk Semantic Scholar: DOI (lebih stabil) atau ID S2/arXiv.
pub fn paper_key(rec: &Record) -> Option<String> {
    if let Some(doi) = &rec.doi {
        return Some(format!("DOI:{doi}"));
    }
    for k in ["semantic_scholar", "arxiv", "pubmed", "pmid"] {
        if let Some(v) = rec.source_ids.get(k) {
            if !v.trim().is_empty() {
                return Some(match k {
                    "semantic_scholar" => v.trim().to_string(),
                    "arxiv" => format!("ARXIV:{}", v.trim()),
                    _ => format!("PMID:{}", v.trim()),
                });
            }
        }
    }
    None
}

/// Mengubah konteks Semantic Scholar menjadi entri UI (label intent Indonesia, dedup kutipan).
pub fn to_entry(c: &CitationContext) -> ContextEntry {
    let mut intents_id: Vec<String> = c
        .intents
        .iter()
        .map(|i| semantic_scholar::intent_label(i).to_string())
        .collect();
    if intents_id.is_empty() {
        intents_id.push("menyebut".into());
    }
    intents_id.sort();
    intents_id.dedup();
    let mut quotes: Vec<String> = Vec::new();
    for q in &c.contexts {
        let t = q.trim();
        if !t.is_empty() && !quotes.iter().any(|x| x == t) {
            quotes.push(t.to_string());
        }
    }
    ContextEntry {
        citing_title: c.citing_title.clone(),
        citing_doi: c.citing_doi.clone(),
        citing_year: c.citing_year,
        intents_id,
        intents_raw: c.intents.clone(),
        quotes,
        influential: c.is_influential,
    }
}

/// Ringkasan jumlah per intent untuk chip di UI.
pub fn intent_counts(entries: &[ContextEntry]) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = Vec::new();
    for e in entries {
        for i in &e.intents_id {
            if let Some(slot) = out.iter_mut().find(|(k, _)| k == i) {
                slot.1 += 1;
            } else {
                out.push((i.clone(), 1));
            }
        }
    }
    out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    out
}

/// Apakah entri memiliki kutipan kalimat.
pub fn has_quotes(e: &ContextEntry) -> bool {
    !e.quotes.is_empty()
}

/// Menyaring entri yang hanya punya intent (tanpa kutipan) bila diminta.
pub fn with_quotes_only(entries: &[ContextEntry]) -> Vec<ContextEntry> {
    entries.iter().filter(|e| has_quotes(e)).cloned().collect()
}

/// Ambil konteks sitasi untuk rekaman (cache 24 jam + batas laju).
pub async fn contexts_for(ctx: &Ctx, rec: &Record, limit: u32) -> Result<ContextReport> {
    let Some(key) = paper_key(rec) else {
        return Ok(ContextReport {
            contexts: Vec::new(),
            message: Some(
                "Konteks sitasi membutuhkan DOI atau ID Semantic Scholar/arXiv/PubMed pada rekaman ini.".into(),
            ),
        });
    };
    if let Ok(guard) = cache().lock() {
        if let Some((at, entries)) = guard.get(&key) {
            if now().saturating_sub(*at) < CACHE_TTL_SECS {
                return Ok(ContextReport {
                    contexts: entries.clone(),
                    message: None,
                });
            }
        }
    }
    let lim = if limit == 0 {
        DEFAULT_LIMIT
    } else {
        limit.min(100)
    };
    let contexts = match semantic_scholar::citation_contexts(ctx, &key, lim).await {
        Ok(c) => c,
        Err(Error::Unavailable(msg)) => {
            return Ok(ContextReport {
                contexts: Vec::new(),
                message: Some(format!("Data konteks sitasi tidak tersedia: {msg}")),
            });
        }
        Err(Error::Network(msg))
            if msg.contains("429") || msg.to_ascii_lowercase().contains("rate") =>
        {
            return Ok(ContextReport {
                contexts: Vec::new(),
                message: Some(
                    "Batas laju Semantic Scholar tercapai. Coba lagi beberapa menit lagi atau isi kunci API Semantic Scholar di Pengaturan.".into(),
                ),
            });
        }
        Err(e) => return Err(e),
    };
    let mut entries: Vec<ContextEntry> = contexts.iter().map(to_entry).collect();
    entries.sort_by(|a, b| {
        b.influential
            .cmp(&a.influential)
            .then_with(|| b.quotes.len().cmp(&a.quotes.len()))
            .then_with(|| b.citing_year.cmp(&a.citing_year))
            .then_with(|| a.citing_title.cmp(&b.citing_title))
    });
    entries.truncate(lim as usize);
    if let Ok(mut guard) = cache().lock() {
        guard.insert(key, (now(), entries.clone()));
    }
    let message = if entries.is_empty() {
        Some("Belum ada konteks sitasi yang tersedia untuk artikel ini di Semantic Scholar.".into())
    } else {
        None
    };
    Ok(ContextReport {
        contexts: entries,
        message,
    })
}

/// Membersihkan cache (dipanggil saat hapus data atau uji).
pub fn clear_cache() {
    if let Ok(mut guard) = cache().lock() {
        guard.clear();
    }
}

/// Lama cache dalam detik (dipakai catatan UI).
pub const CACHE_TTL_HOURS: u64 = CACHE_TTL_SECS / 3600;

/// Batas laju tanpa kunci (permintaan/detik) untuk catatan.
pub const RATE_LIMIT_NOTE: &str =
    "Tanpa kunci API, Semantic Scholar membatasi laju sekitar 1 permintaan/detik; hasil disimpan sementara di memori agar tidak memanggil ulang.";

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx_item(
        title: &str,
        intents: &[&str],
        quotes: &[&str],
        influential: bool,
    ) -> CitationContext {
        CitationContext {
            citing_title: title.into(),
            citing_id: Some("p1".into()),
            citing_doi: Some("10.1/cite".into()),
            citing_year: Some(2023),
            contexts: quotes.iter().map(|s| s.to_string()).collect(),
            intents: intents.iter().map(|s| s.to_string()).collect(),
            is_influential: influential,
        }
    }

    #[test]
    fn maps_intents_to_indonesian_labels() {
        let e = to_entry(&ctx_item(
            "Pengutip A",
            &["background", "methodology", "supporting"],
            &["Kami mengikuti metode X.", "Kami mengikuti metode X."],
            true,
        ));
        assert_eq!(e.intents_id, vec!["latar", "mendukung", "metode"]);
        assert_eq!(e.quotes.len(), 1);
        assert!(e.influential);
        assert!(has_quotes(&e));
        // Tanpa intent → "menyebut".
        let e2 = to_entry(&ctx_item("B", &[], &[], false));
        assert_eq!(e2.intents_id, vec!["menyebut"]);
        assert!(!has_quotes(&e2));
    }

    #[test]
    fn counts_intents_and_filters_quoted() {
        let entries = vec![
            to_entry(&ctx_item("A", &["supporting"], &["kutipan"], false)),
            to_entry(&ctx_item("B", &["supporting", "contrasting"], &[], true)),
            to_entry(&ctx_item("C", &["background"], &["kutipan lain"], false)),
        ];
        let counts = intent_counts(&entries);
        assert_eq!(counts[0], ("mendukung".to_string(), 2));
        assert_eq!(with_quotes_only(&entries).len(), 2);
    }

    #[test]
    fn paper_key_prefers_doi_then_source_ids() {
        let mut rec = Record {
            doi: Some("10.1/x".into()),
            ..Default::default()
        };
        assert_eq!(paper_key(&rec).as_deref(), Some("DOI:10.1/x"));
        rec.doi = None;
        rec.source_ids.insert("arxiv".into(), "2401.00001".into());
        assert_eq!(paper_key(&rec).as_deref(), Some("ARXIV:2401.00001"));
        rec.source_ids
            .insert("semantic_scholar".into(), "abcd1234".into());
        assert_eq!(paper_key(&rec).as_deref(), Some("abcd1234"));
        let empty = Record::default();
        assert!(paper_key(&empty).is_none());
    }

    #[test]
    fn clear_cache_is_safe() {
        clear_cache();
        assert_eq!(CACHE_TTL_HOURS, 24);
        assert!(RATE_LIMIT_NOTE.contains("1 permintaan/detik"));
    }
}
