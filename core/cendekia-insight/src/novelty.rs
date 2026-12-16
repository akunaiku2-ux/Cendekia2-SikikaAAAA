//! Pemeriksa kebaruan judul (F29): kemiripan judul rencana terhadap (a) indeks statis
//! `IndexApi::similar_titles` (skripsi/tesis lokal) dan (b) OpenAlex. Kepadatan topik dihitung
//! dari jumlah karya OpenAlex lima tahun terakhir untuk istilah utama; juga memakai
//! `IndexApi::keyword_stats`. Istilah yang dipakai adalah **"kemiripan"**, bukan plagiat.

use crate::gap;
use cendekia_search::normalize;
use cendekia_sources::{openalex, util, Ctx};
use cendekia_types::{Error, IndexApi, Result, ThesisHit};
use serde::{Deserialize, Serialize};

/// Ambang kemiripan untuk menampilkan kandidat (0..1).
pub const SIMILARITY_THRESHOLD: f32 = 0.55;

/// Frasa wajib di layar sebagai pengganti istilah plagiat.
pub const SIMILARITY_NOTE: &str =
    "Angka di sini adalah kemiripan judul secara leksikal, bukan penilaian plagiat atau duplikasi. Periksa manual sebelum menyimpulkan.";

/// Satu judul mirip (bisa dari indeks lokal atau OpenAlex) dengan skor 0..1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimilarTitle {
    pub title: String,
    pub year: Option<i32>,
    pub campus: Option<String>,
    pub repo: Option<String>,
    pub url: Option<String>,
    pub doi: Option<String>,
    /// 0..1; dari `ThesisHit.score` atau rasio token/jaccard.
    pub similarity: f32,
    /// `indeks` atau `openalex`.
    pub origin: String,
}

/// Laporan F29.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NoveltyReport {
    pub input_title: String,
    pub tokens: Vec<String>,
    pub similar: Vec<SimilarTitle>,
    /// Kepadatan topik: jumlah karya OpenAlex 5 tahun terakhir untuk istilah utama (0 bila tidak
    /// dapat diambil).
    pub density: u64,
    /// Label kepadatan untuk UI: jarang / sedang / padat.
    pub density_label: String,
    /// Kata kunci termuat dari indeks (bila tersedia).
    pub keywords: Vec<cendekia_types::KeywordCount>,
    pub note: String,
}

/// Token konten judul (untuk kecocokan).
pub fn title_tokens(title: &str) -> Vec<String> {
    let folded = normalize::fold_title(title);
    normalize::content_tokens(&folded)
}

/// Kemiripan token sederhana: 2·|A∩B| / (|A|+|B|) (Dice) atas token konten.
pub fn token_similarity(a: &str, b: &str) -> f32 {
    let ta = title_tokens(a);
    let tb = title_tokens(b);
    dice(&ta, &tb)
}

fn dice(a: &[String], b: &[String]) -> f32 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let common = a.iter().filter(|t| b.contains(t)).count();
    (2.0 * common as f32) / (a.len() + b.len()) as f32
}

/// Menggabungkan kandidat indeks lokal dan OpenAlex, menaikkan ke ambang, mengurutkan skor.
pub fn merge_similar(
    local: Vec<ThesisHit>,
    remote: Vec<SimilarTitle>,
    input: &str,
) -> Vec<SimilarTitle> {
    let mut out: Vec<SimilarTitle> = Vec::new();
    for hit in local {
        let sim = token_similarity(input, &hit.title).max(hit.score.clamp(0.0, 1.0));
        if sim >= SIMILARITY_THRESHOLD {
            out.push(SimilarTitle {
                title: hit.title,
                year: hit.year,
                campus: if hit.repo.trim().is_empty() {
                    None
                } else {
                    Some(hit.repo.clone())
                },
                repo: Some(hit.repo),
                url: Some(hit.url),
                doi: hit.doi,
                similarity: (sim * 1000.0).round() / 1000.0,
                origin: "indeks".into(),
            });
        }
    }
    for r in remote {
        if r.similarity >= SIMILARITY_THRESHOLD {
            out.push(r);
        }
    }
    out.sort_by(|a, b| {
        b.similarity
            .partial_cmp(&a.similarity)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.title.cmp(&b.title))
    });
    out = dedup_by_tokens(out);
    out.truncate(25);
    out
}

/// Sidik jari judul: token konten unik terurut (tanpa stopword) sehingga judul yang hanya
/// berbeda kata fungsi ("di", kapitalisasi) dianggap satu entri.
fn title_fingerprint(title: &str) -> String {
    let mut toks = title_tokens(title);
    toks.sort();
    toks.dedup();
    toks.join(" ")
}

fn metadata_richness(s: &SimilarTitle) -> u8 {
    u8::from(s.doi.is_some())
        + u8::from(s.campus.is_some())
        + u8::from(s.repo.is_some())
        + u8::from(s.url.is_some())
}

/// Menggabungkan entri berjudul sepadan: metadata paling lengkap dipertahankan (DOI/menara),
/// kemiripan diambil yang tertinggi.
fn dedup_by_tokens(entries: Vec<SimilarTitle>) -> Vec<SimilarTitle> {
    let mut out: Vec<SimilarTitle> = Vec::new();
    for e in entries {
        let fp = title_fingerprint(&e.title);
        if let Some(existing) = out.iter_mut().find(|x| title_fingerprint(&x.title) == fp) {
            existing.similarity = existing.similarity.max(e.similarity);
            let richer = (e.doi.is_some(), metadata_richness(&e))
                > (existing.doi.is_some(), metadata_richness(existing));
            if richer {
                let sim = existing.similarity;
                *existing = e;
                existing.similarity = sim;
            }
        } else {
            out.push(e);
        }
    }
    out
}

/// Label kepadatan dari jumlah karya.
pub fn density_label(density: u64) -> String {
    if density == 0 {
        "tidak ditemukan (jarang)".into()
    } else if density < 20 {
        "jarang".into()
    } else if density < 200 {
        "sedang".into()
    } else {
        "padat".into()
    }
}

/// Mencari kandidat judul mirip di OpenAlex (search judul 5 tahun terakhir).
pub async fn openalex_similar(ctx: &Ctx, input: &str) -> Result<Vec<SimilarTitle>> {
    let base = format!("{}/works", ctx.endpoints.openalex);
    let tokens = title_tokens(input);
    if tokens.is_empty() {
        return Ok(Vec::new());
    }
    let from_year = util::current_year() - 5;
    let filter = format!("from_publication_date:{from_year}-01-01");
    let url = util::with_mailto(
        util::qs(
            &base,
            &[
                ("search", input.trim()),
                ("filter", &filter),
                ("per-page", "25"),
            ],
        ),
        ctx.settings.polite_email().as_deref(),
    );
    let Some(v) = util::get_json(ctx, &url, util::TTL_SEARCH, &[]).await? else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for w in v
        .get("results")
        .and_then(|r| r.as_array())
        .cloned()
        .unwrap_or_default()
    {
        if let Some(rec) = openalex::parse_work(&w, cendekia_net::now_unix()) {
            let sim = token_similarity(input, &rec.title);
            if sim >= SIMILARITY_THRESHOLD {
                out.push(SimilarTitle {
                    title: rec.title,
                    year: rec.year,
                    campus: rec.venue.clone(),
                    repo: None,
                    url: rec.urls.first().cloned(),
                    doi: rec.doi,
                    similarity: (sim * 1000.0).round() / 1000.0,
                    origin: "openalex".into(),
                });
            }
        }
    }
    Ok(out)
}

/// Jumlah karya 5 tahun terakhir untuk istilah utama (kepadatan topik).
pub async fn topic_density(ctx: &Ctx, input: &str) -> u64 {
    let tokens = title_tokens(input);
    if tokens.is_empty() {
        return 0;
    }
    let terms: Vec<String> = tokens.iter().take(5).cloned().collect();
    let search = terms.join(" ");
    let from_year = util::current_year() - 5;
    let filter = format!("from_publication_date:{from_year}-01-01");
    let base = format!("{}/works", ctx.endpoints.openalex);
    let url = util::with_mailto(
        util::qs(
            &base,
            &[("search", &search), ("filter", &filter), ("per-page", "1")],
        ),
        ctx.settings.polite_email().as_deref(),
    );
    match util::get_json(ctx, &url, util::TTL_STATS, &[]).await {
        Ok(Some(v)) => v
            .pointer("/meta/count")
            .and_then(|c| c.as_u64())
            .unwrap_or(0),
        _ => 0,
    }
}

/// Laporan lengkap F29 untuk judul/abstrak rencana.
pub async fn check(ctx: &Ctx, index: &dyn IndexApi, input: &str) -> Result<NoveltyReport> {
    let title = input.trim();
    if title.chars().filter(|c| c.is_alphanumeric()).count() < 8 {
        return Err(Error::Invalid(
            "judul terlalu pendek untuk diperiksa".into(),
        ));
    }
    let local = index.similar_titles(title, 25).unwrap_or_default();
    let remote = openalex_similar(ctx, title).await.unwrap_or_default();
    let similar = merge_similar(local, remote, title);
    let density = topic_density(ctx, title).await;
    let keywords = index
        .keyword_stats(&title_tokens(title).join(" "))
        .unwrap_or_default();
    let keywords = if keywords.is_empty() {
        gap::keywords_for(ctx, index, &title_tokens(title).join(" ")).await
    } else {
        keywords
    };
    Ok(NoveltyReport {
        input_title: title.to_string(),
        tokens: title_tokens(title),
        density_label: density_label(density),
        density,
        similar,
        keywords,
        note: SIMILARITY_NOTE.to_string(),
    })
}

/// Jumlah kandidat di atas ambang "sangat mirip" (≥0,8) untuk ringkasan.
pub fn very_similar_count(r: &NoveltyReport) -> usize {
    r.similar.iter().filter(|s| s.similarity >= 0.8).count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use cendekia_types::{IndexStatus, KeywordCount, Result as CResult, ThesisFilter, ThesisHit};

    struct FakeIndex {
        hits: Vec<ThesisHit>,
    }

    impl IndexApi for FakeIndex {
        fn status(&self) -> IndexStatus {
            IndexStatus::default()
        }
        fn search_thesis(&self, _q: &str, _f: &ThesisFilter, _l: u32) -> CResult<Vec<ThesisHit>> {
            Ok(Vec::new())
        }
        fn similar_titles(&self, _t: &str, _l: u32) -> CResult<Vec<ThesisHit>> {
            Ok(self.hits.clone())
        }
        fn keyword_stats(&self, _topic: &str) -> CResult<Vec<KeywordCount>> {
            Ok(Vec::new())
        }
    }

    fn hit(title: &str, score: f32, repo: &str) -> ThesisHit {
        ThesisHit {
            id: "h1".into(),
            title: title.into(),
            authors: vec!["Siti".into()],
            year: Some(2022),
            repo: repo.into(),
            url: "https://repo.uji.ac.id/1".into(),
            doi: None,
            score,
        }
    }

    #[test]
    fn token_similarity_scores_matching_titles_high() {
        let s = token_similarity(
            "Analisis Kredit Mikro Perempuan di Aceh",
            "Analisis kredit mikro untuk perempuan di Aceh",
        );
        assert!(s > 0.7, "s={s}");
        let s2 = token_similarity("Analisis Kredit Mikro", "Sistem Tata Surya");
        assert!(s2 < 0.2, "s2={s2}");
    }

    #[test]
    fn merges_local_and_remote_and_dedups() {
        let local = vec![
            hit(
                "Analisis kredit mikro perempuan di Aceh",
                0.0,
                "Universitas Uji",
            ),
            hit("Topik yang sama sekali berbeda", 0.0, "Repo"),
        ];
        let remote = vec![SimilarTitle {
            title: "Analisis Kredit Mikro Perempuan Aceh".to_string(),
            year: Some(2023),
            campus: Some("Jurnal Uji".into()),
            repo: None,
            url: None,
            doi: Some("10.1/a".into()),
            similarity: 0.9,
            origin: "openalex".into(),
        }];
        let merged = merge_similar(local, remote, "Analisis kredit mikro perempuan di Aceh");
        // Judul yang identik lipat digabung satu entri (dedup setelah sort).
        assert_eq!(merged.len(), 1);
        assert!(merged[0].similarity >= 0.9);
        assert_eq!(merged[0].origin, "openalex");
    }

    #[test]
    fn labels_density_and_note_uses_similarity_language() {
        assert_eq!(density_label(0), "tidak ditemukan (jarang)");
        assert_eq!(density_label(10), "jarang");
        assert_eq!(density_label(50), "sedang");
        assert_eq!(density_label(500), "padat");
        assert!(SIMILARITY_NOTE.contains("kemiripan"));
        assert!(!SIMILARITY_NOTE.to_ascii_lowercase().contains("plagiat,"));
        assert!(SIMILARITY_NOTE.contains("bukan penilaian plagiat"));
    }

    #[tokio::test]
    async fn rejects_short_titles() {
        let http = std::sync::Arc::new(
            cendekia_net::HttpClient::new(
                cendekia_net::NetConfig::new("Cendekia/test".into()),
                None,
            )
            .unwrap(),
        );
        let ctx = cendekia_sources::Ctx::new(
            http,
            None,
            std::sync::Arc::new(cendekia_sources::MemorySettings::default()),
        );
        let idx = FakeIndex { hits: vec![] };
        assert!(check(&ctx, &idx, "abc").await.is_err());
    }

    #[test]
    fn very_similar_count_threshold() {
        let r = NoveltyReport {
            input_title: "x".into(),
            tokens: vec![],
            similar: vec![
                SimilarTitle {
                    title: "a".into(),
                    year: None,
                    campus: None,
                    repo: None,
                    url: None,
                    doi: None,
                    similarity: 0.85,
                    origin: "openalex".into(),
                },
                SimilarTitle {
                    title: "b".into(),
                    year: None,
                    campus: None,
                    repo: None,
                    url: None,
                    doi: None,
                    similarity: 0.6,
                    origin: "indeks".into(),
                },
            ],
            density: 5,
            density_label: "jarang".into(),
            keywords: vec![],
            note: SIMILARITY_NOTE.into(),
        };
        assert_eq!(very_similar_count(&r), 1);
    }
}
