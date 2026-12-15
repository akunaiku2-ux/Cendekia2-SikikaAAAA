//! Ulasan sejawat terbuka (F18): Crossref tipe `peer-review` (termasuk relasi ke DOI) dan forum
//! OpenReview (cocok judul). Menampilkan atribusi & lisensi bila ada; bila tidak ditemukan,
//! pemanggil menampilkan "tidak ada ulasan terbuka yang ditemukan".

use cendekia_sources::crossref;
use cendekia_sources::openreview::{self, OpenReviewComment};
use cendekia_sources::Ctx;
use cendekia_types::{Record, Result};

/// Satu ulasan terbuka di UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewEntry {
    /// `crossref` atau `openreview`.
    pub origin: String,
    pub title: String,
    pub url: String,
    pub doi: Option<String>,
    pub text: Option<String>,
    pub license: Option<String>,
    pub author: Option<String>,
    pub kind: String,
}

/// Mengubah ulasan Crossref menjadi `ReviewEntry`.
pub fn from_crossref(item: &serde_json::Value) -> Option<ReviewEntry> {
    let r = crossref::review_from_crossref(item)?;
    Some(ReviewEntry {
        origin: "crossref".into(),
        title: r.title,
        url: r.url,
        doi: r.doi,
        text: r.text,
        license: r.license,
        author: r.author,
        kind: "peer_review".into(),
    })
}

/// Mengubah ulasan OpenReview menjadi `ReviewEntry`.
pub fn from_openreview(c: &OpenReviewComment, forum_url: &str) -> ReviewEntry {
    ReviewEntry {
        origin: "openreview".into(),
        title: format!("Ulasan OpenReview ({})", c.kind),
        url: forum_url.to_string(),
        doi: None,
        text: Some(c.text.clone()),
        license: Some("CC BY 4.0".into()),
        author: c.signature.clone(),
        kind: c.kind.clone(),
    }
}

/// Mencari ulasan untuk satu rekaman: Crossref (berdasarkan DOI, lalu judul) dan OpenReview
/// (berdasarkan judul).
pub async fn find_for_record(ctx: &Ctx, rec: &Record) -> Result<Vec<ReviewEntry>> {
    let mut out: Vec<ReviewEntry> = Vec::new();
    // 1. Crossref peer-review untuk DOI.
    if let Some(doi) = &rec.doi {
        if let Ok(items) = crossref::peer_reviews_for_doi(ctx, doi, 10).await {
            for item in items {
                if let Some(e) = from_crossref(&item) {
                    out.push(e);
                }
            }
        }
    }
    // 2. Crossref peer-review berdasarkan judul (bila DOI tidak menghasilkan).
    if out.is_empty() && rec.title.trim().len() >= 8 {
        if let Ok(items) = crossref::peer_reviews(ctx, &rec.title, 5).await {
            for item in items {
                if let Some(e) = from_crossref(&item) {
                    out.push(e);
                }
            }
        }
    }
    // 3. OpenReview: cocokkan judul lalu ambil replies forum.
    if rec.title.trim().len() >= 8 {
        if let Ok(comments) = openreview::find_reviews_by_title(ctx, &rec.title).await {
            let forum_url = format!(
                "https://openreview.net/forum?id={}",
                cendekia_sources::util::enc(rec.title.trim())
            );
            for c in comments {
                out.push(from_openreview(&c, &forum_url));
            }
        }
    }
    // Dedup berdasarkan URL + judul.
    let mut seen: Vec<(String, String)> = Vec::new();
    out.retain(|e| {
        let key = (e.url.clone(), e.title.clone());
        if seen.contains(&key) {
            false
        } else {
            seen.push(key);
            true
        }
    });
    Ok(out)
}

/// Pesan baku saat tidak ada ulasan terbuka (cakupan terbatas).
pub const NO_REVIEWS_NOTE: &str =
    "Tidak ada ulasan terbuka yang ditemukan. Cakupan ulasan terbuka masih terbatas pada Crossref dan OpenReview.";

/// Ringkasan jumlah per asal.
pub fn counts_by_origin(entries: &[ReviewEntry]) -> (usize, usize) {
    let cr = entries.iter().filter(|e| e.origin == "crossref").count();
    let or = entries.iter().filter(|e| e.origin == "openreview").count();
    (cr, or)
}

/// Apakah ada kutipan teks ulasan yang bisa ditampilkan.
pub fn has_text(entries: &[ReviewEntry]) -> bool {
    entries.iter().any(|e| {
        e.text
            .as_ref()
            .map(|t| !t.trim().is_empty())
            .unwrap_or(false)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_crossref_review_item() {
        let v = serde_json::json!({
            "DOI": "10.1000/REVIEW.1",
            "title": ["Review of X"],
            "review": "<p>Metode perlu diperkuat.</p>",
            "license": [{"URL": "https://creativecommons.org/licenses/by/4.0/"}],
            "author": [{"name": "Reviewer A"}]
        });
        let e = from_crossref(&v).expect("entry");
        assert_eq!(e.origin, "crossref");
        assert_eq!(e.doi.as_deref(), Some("10.1000/review.1"));
        assert!(e.text.as_deref().unwrap().contains("Metode"));
        assert_eq!(e.author.as_deref(), Some("Reviewer A"));
        assert!(from_crossref(&serde_json::json!({"title": ["x"]})).is_none());
    }

    #[test]
    fn converts_openreview_comment() {
        let c = OpenReviewComment {
            invitation: "ICLR.cc/2025/Conference/Paper1/-/Official_Review".into(),
            kind: "Official_Review".into(),
            signature: Some("Reviewer_1".into()),
            text: "summary: Baik".into(),
            rating: Some("8".into()),
        };
        let e = from_openreview(&c, "https://openreview.net/forum?id=abc");
        assert_eq!(e.origin, "openreview");
        assert_eq!(e.kind, "Official_Review");
        assert_eq!(e.author.as_deref(), Some("Reviewer_1"));
        assert!(e.title.contains("Official_Review"));
    }

    #[test]
    fn counts_and_text_detection() {
        let entries = vec![
            ReviewEntry {
                origin: "crossref".into(),
                title: "a".into(),
                url: "u".into(),
                doi: None,
                text: Some("isi".into()),
                license: None,
                author: None,
                kind: "peer_review".into(),
            },
            ReviewEntry {
                origin: "openreview".into(),
                title: "b".into(),
                url: "v".into(),
                doi: None,
                text: None,
                license: None,
                author: None,
                kind: "k".into(),
            },
        ];
        assert_eq!(counts_by_origin(&entries), (1, 1));
        assert!(has_text(&entries));
        assert!(!has_text(&entries[1..]));
        assert!(NO_REVIEWS_NOTE.contains("Tidak ada ulasan terbuka"));
    }
}
