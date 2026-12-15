//! Pencari calon pembimbing, penguji, dan kolaborator (F32): agregasi penulis OpenAlex untuk
//! sebuah topik, disaring aktif dalam 3 tahun terakhir, filter negara/institusi opsional.
//! Menampilkan afiliasi, topik utama, karya terbaru, ORCID, dan tautan keluar ke profil SINTA.
//! Tanpa "peringkat kualitas" peneliti — urutan = relevansi topik lalu keaktifan.

use cendekia_sources::util;
use cendekia_sources::{openalex, Ctx};
use cendekia_types::{Error, Result};
use serde::{Deserialize, Serialize};

/// Satu calon peneliti/pembimbing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Candidate {
    pub openalex_id: String,
    pub name: String,
    pub affiliation: Option<String>,
    pub country: Option<String>,
    pub orcid: Option<String>,
    pub topics: Vec<String>,
    pub works_count: u64,
    pub cited_by_count: u64,
    /// Tahun karya terbaru (bila diketahui).
    pub latest_year: Option<i32>,
    pub recent_titles: Vec<String>,
    /// Tautan keluar profil SINTA (pencarian nama, tanpa scraping).
    pub sinta_search_url: String,
    /// Skor relevansi topik sederhana (bukan peringkat kualitas).
    pub relevance: f32,
}

/// Permintaan F32.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SupervisorQuery {
    pub topic: String,
    /// Kode negara ISO2 (mis. `ID`).
    pub country: Option<String>,
    /// Nama/ID institusi (teks bebas; dicocokkan pada nama afiliasi).
    pub institution: Option<String>,
    pub limit: u32,
}

/// Batas umur keaktifan (tahun terakhir).
pub const ACTIVE_WITHIN_YEARS: i32 = 3;

/// Tautan keluar pencarian profil SINTA berdasarkan nama.
pub fn sinta_url(name: &str) -> String {
    format!(
        "https://sinta.kemdikbud.go.id/authors?q={}",
        util::enc(name.trim())
    )
}

/// Parsing satu objek author OpenAlex menjadi `Candidate` (bila lolos filter periode aktif).
pub fn parse_author(
    a: &serde_json::Value,
    now_year: i32,
    topic_terms: &[String],
) -> Option<Candidate> {
    let id_url = a.get("id").and_then(|x| x.as_str()).unwrap_or("");
    let openalex_id = id_url.rsplit('/').next().unwrap_or("").to_string();
    let name = a
        .get("display_name")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if openalex_id.is_empty() || name.is_empty() {
        return None;
    }
    let latest_year = a
        .get("counts_by_year")
        .and_then(|c| c.as_array())
        .and_then(|arr| {
            arr.iter()
                .filter(|e| e.get("works_count").and_then(|w| w.as_i64()).unwrap_or(0) > 0)
                .filter_map(|e| e.get("year").and_then(|y| y.as_i64()).map(|y| y as i32))
                .max()
        });
    // Aktif bila ada karya dalam ACTIVE_WITHIN_YEARS tahun terakhir.
    let recent_active = a
        .get("counts_by_year")
        .and_then(|c| c.as_array())
        .map(|arr| {
            arr.iter().any(|e| {
                let y = e.get("year").and_then(|y| y.as_i64()).unwrap_or(0) as i32;
                let w = e.get("works_count").and_then(|w| w.as_i64()).unwrap_or(0);
                y >= now_year - ACTIVE_WITHIN_YEARS && w > 0
            })
        })
        .unwrap_or(true);
    if !recent_active {
        return None;
    }
    let affiliation = openalex::author_affiliation(a);
    let country = a
        .get("last_known_institutions")
        .and_then(|arr| arr.as_array())
        .and_then(|arr| arr.first())
        .and_then(|i| i.get("country_code"))
        .and_then(|x| x.as_str())
        .map(str::to_string)
        .or_else(|| {
            a.get("affiliations")
                .and_then(|arr| arr.as_array())
                .and_then(|arr| arr.last())
                .and_then(|af| af.get("institution"))
                .and_then(|i| i.get("country_code"))
                .and_then(|x| x.as_str())
                .map(str::to_string)
        });
    let orcid = a
        .get("orcid")
        .and_then(|x| x.as_str())
        .map(|o| {
            o.trim_start_matches("https://orcid.org/")
                .trim_start_matches("http://orcid.org/")
                .to_string()
        })
        .filter(|o| !o.is_empty());
    let topics = openalex::author_topics(a);
    let works_count = a.get("works_count").and_then(|x| x.as_u64()).unwrap_or(0);
    let cited_by_count = a
        .get("cited_by_count")
        .and_then(|x| x.as_u64())
        .unwrap_or(0);
    // Relevansi topik: porsi topik penulis yang cocok dengan istilah kueri (0..1) + keaktifan.
    let all_topics: String = topics.join(" ").to_ascii_lowercase();
    let matches = topic_terms
        .iter()
        .filter(|t| all_topics.contains(t.as_str()))
        .count();
    let topic_score = if topic_terms.is_empty() {
        0.0
    } else {
        matches as f32 / topic_terms.len() as f32
    };
    let recency = latest_year
        .map(|y| 1.0 - ((now_year - y).max(0) as f32 / 10.0).min(0.9))
        .unwrap_or(0.5);
    let relevance = (0.7 * topic_score + 0.3 * recency).clamp(0.0, 1.0);
    Some(Candidate {
        openalex_id,
        name: name.clone(),
        affiliation,
        country,
        orcid,
        topics,
        works_count,
        cited_by_count,
        latest_year,
        recent_titles: Vec::new(),
        sinta_search_url: sinta_url(&name),
        relevance: (relevance * 1000.0).round() / 1000.0,
    })
}

/// Mencari calon pembimbing/penguji/kolaborator untuk topik.
pub async fn find_candidates(ctx: &Ctx, q: &SupervisorQuery) -> Result<Vec<Candidate>> {
    let topic = q.topic.trim();
    if topic.len() < 3 {
        return Err(Error::Invalid("topik terlalu pendek".into()));
    }
    let limit = if q.limit == 0 { 20 } else { q.limit.min(50) };
    let now_year = util::current_year();
    let terms: Vec<String> = topic
        .split_whitespace()
        .filter(|w| w.len() >= 3)
        .map(|w| w.to_ascii_lowercase())
        .collect();
    let authors = openalex::search_authors(
        ctx,
        topic,
        q.country.as_deref(),
        q.institution.as_deref(),
        limit * 2,
    )
    .await?;
    let mut out: Vec<Candidate> = Vec::new();
    for a in &authors {
        let Some(mut cand) = parse_author(a, now_year, &terms) else {
            continue;
        };
        if let Some(inst) = q.institution.as_deref().filter(|i| !i.trim().is_empty()) {
            let aff = cand
                .affiliation
                .clone()
                .unwrap_or_default()
                .to_ascii_lowercase();
            if !aff.contains(&inst.trim().to_ascii_lowercase()) {
                continue;
            }
        }
        // Karya terbaru: ambil 2 judul dari `display_name_alternatives`? tidak tersedia; pakai
        // `topics` dan biarkan kosong (diisi opsional oleh `attach_recent_works`).
        let _ = &mut cand;
        out.push(cand);
    }
    out.sort_by(|a, b| {
        b.relevance
            .partial_cmp(&a.relevance)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| b.latest_year.cmp(&a.latest_year))
            .then_with(|| a.name.cmp(&b.name))
    });
    out.truncate(limit as usize);
    Ok(out)
}

/// Mengisi `recent_titles` untuk kandidat teratas dengan karya OpenAlex 3 tahun terakhir.
pub async fn attach_recent_works(ctx: &Ctx, candidates: &mut [Candidate]) -> Result<()> {
    let now_year = util::current_year();
    let from = now_year - ACTIVE_WITHIN_YEARS;
    for c in candidates.iter_mut() {
        let base = format!("{}/works", ctx.endpoints.openalex);
        let url = util::with_mailto(
            util::qs(
                &base,
                &[
                    (
                        "filter",
                        &format!(
                            "author.id:{},from_publication_date:{from}-01-01",
                            c.openalex_id
                        ),
                    ),
                    ("per-page", "3"),
                    ("sort", "publication_date:desc"),
                ],
            ),
            ctx.settings.polite_email().as_deref(),
        );
        if let Ok(Some(v)) = util::get_json(ctx, &url, util::TTL_SEARCH, &[]).await {
            let titles: Vec<String> = v
                .get("results")
                .and_then(|r| r.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|w| w.get("title").and_then(|t| t.as_str()))
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            if let Some(first_year) = v
                .get("results")
                .and_then(|r| r.as_array())
                .and_then(|a| a.first())
                .and_then(|w| w.get("publication_year"))
                .and_then(|y| y.as_i64())
            {
                c.latest_year = Some(first_year as i32);
            }
            c.recent_titles = titles;
        }
    }
    Ok(())
}

/// Catatan netral untuk layar (tanpa peringkat kualitas).
pub const RANKING_NOTE: &str =
    "Urutan berdasarkan relevansi topik dan keaktifan 3 tahun terakhir, bukan penilaian kualitas peneliti.";

/// Filter negara yang dikenali untuk pilihan cepat UI.
pub const COUNTRY_CHOICES: &[(&str, &str)] = &[
    ("ID", "Indonesia"),
    ("MY", "Malaysia"),
    ("SG", "Singapura"),
    ("AU", "Australia"),
    ("NL", "Belanda"),
    ("US", "Amerika Serikat"),
    ("GB", "Inggris"),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn author_json() -> serde_json::Value {
        serde_json::json!({
            "id": "https://openalex.org/A123",
            "display_name": "Dr. Siti Aminah",
            "orcid": "https://orcid.org/0000-0002-1825-0097",
            "works_count": 42,
            "cited_by_count": 300,
            "last_known_institutions": [{"display_name": "Universitas Syiah Kuala", "country_code": "ID"}],
            "topics": [{"display_name": "Kredit mikro"}, {"display_name": "Poverty"}],
            "counts_by_year": [
                {"year": 2025, "works_count": 3},
                {"year": 2023, "works_count": 1},
                {"year": 2018, "works_count": 2}
            ]
        })
    }

    #[test]
    fn parses_active_author_and_relevance() {
        let now = 2026;
        let terms = vec!["kredit".to_string(), "mikro".to_string()];
        let c = parse_author(&author_json(), now, &terms).expect("candidate");
        assert_eq!(c.openalex_id, "A123");
        assert_eq!(c.orcid.as_deref(), Some("0000-0002-1825-0097"));
        assert_eq!(c.country.as_deref(), Some("ID"));
        assert_eq!(c.affiliation.as_deref(), Some("Universitas Syiah Kuala"));
        assert_eq!(c.latest_year, Some(2025));
        assert!(c.relevance > 0.8, "rel={}", c.relevance);
        assert!(c
            .sinta_search_url
            .contains("sinta.kemdikbud.go.id/authors?q="));
        assert!(c.sinta_search_url.contains("Siti"));
        assert!(RANKING_NOTE.contains("bukan penilaian kualitas"));
    }

    #[test]
    fn excludes_inactive_authors() {
        let mut a = author_json();
        a["counts_by_year"] = serde_json::json!([{"year": 2015, "works_count": 2}]);
        assert!(parse_author(&a, 2026, &[]).is_none());
        // Tanpa counts_by_year → dianggap aktif (data minim tetap ditampilkan).
        let mut b = author_json();
        b.as_object_mut().unwrap().remove("counts_by_year");
        assert!(parse_author(&b, 2026, &[]).is_some());
    }

    #[test]
    fn sinta_url_encodes_name() {
        let u = sinta_url("Budi Santoso");
        assert_eq!(u, "https://sinta.kemdikbud.go.id/authors?q=Budi%20Santoso");
        assert_eq!(COUNTRY_CHOICES[0].0, "ID");
    }

    #[tokio::test]
    async fn rejects_short_topic() {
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
        let q = SupervisorQuery {
            topic: "ab".into(),
            ..Default::default()
        };
        assert!(find_candidates(&ctx, &q).await.is_err());
    }
}
