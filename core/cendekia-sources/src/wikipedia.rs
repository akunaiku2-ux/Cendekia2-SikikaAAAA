//! Wikipedia (id/en) dan Wikidata untuk kartu glosarium konteks pada halaman detail rekaman
//! (F12): ringkasan istilah, tautan artikel, dan padanan bahasa lain. Lisensi CC BY-SA;
//! sumber selalu dicantumkan saat dipakai.

use crate::util::{qs, s, strip_tags, TTL_STATS};
use crate::Ctx;
use cendekia_types::{Badge, Error, Result};
use serde_json::Value;

/// Kartu glosarium: judul, ekstrak ringkas, URL artikel, sumber.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlossaryCard {
    pub term: String,
    pub extract: String,
    pub url: String,
    pub language: String,
    pub source: &'static str,
    pub fetched_at: i64,
}

/// Mencari ringkasan Wikipedia untuk istilah (bahasa `id` atau `en`).
pub async fn summary(ctx: &Ctx, term: &str, lang: &str) -> Result<Option<GlossaryCard>> {
    let base = if lang == "en" {
        &ctx.endpoints.wikipedia_en
    } else {
        &ctx.endpoints.wikipedia_id
    };
    let url = qs(
        &format!(
            "{}/api/rest_v1/page/summary/{}",
            base,
            crate::util::enc(term)
        ),
        &[],
    );
    let Some(v) = crate::util::get_json(ctx, &url, TTL_STATS, &[]).await? else {
        return Ok(None);
    };
    Ok(parse_summary(&v, term, lang, cendekia_net::now_unix()))
}

pub fn parse_summary(v: &Value, term: &str, lang: &str, fetched_at: i64) -> Option<GlossaryCard> {
    if s(v, "type").as_deref() == Some("disambiguation") {
        return None;
    }
    let extract = s(v, "extract")?;
    let title = s(v, "title").unwrap_or_else(|| term.to_string());
    let url = v
        .pointer("/content_urls/desktop/page")
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| {
            format!(
                "https://{}.wikipedia.org/wiki/{}",
                lang,
                crate::util::enc(&title)
            )
        });
    Some(GlossaryCard {
        term: title,
        extract,
        url,
        language: lang.to_string(),
        source: "Wikipedia",
        fetched_at,
    })
}

/// Kode bahasa artikel Wikipedia lain untuk istilah yang sama (F12 lintas bahasa).
pub async fn other_languages(ctx: &Ctx, term: &str, lang: &str) -> Result<Vec<GlossaryCard>> {
    let base = if lang == "en" {
        &ctx.endpoints.wikipedia_en
    } else {
        &ctx.endpoints.wikipedia_id
    };
    let url = qs(
        &format!("{}/w/api.php", base),
        &[
            ("action", "query"),
            ("prop", "langlinks"),
            ("titles", term),
            ("lllimit", "10"),
            ("format", "json"),
            ("origin", "*"),
        ],
    );
    let Some(v) = crate::util::get_json(ctx, &url, TTL_STATS, &[]).await? else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    if let Some(pages) = v.pointer("/query/pages").and_then(Value::as_object) {
        for page in pages.values() {
            if let Some(links) = page.get("langlinks").and_then(Value::as_array) {
                for l in links {
                    let lang_code = s(l, "lang");
                    let title = s(l, "*");
                    if let (Some("en" | "id"), Some(t)) = (lang_code.as_deref(), title) {
                        if lang_code.as_deref() == Some(lang) {
                            continue;
                        }
                        out.push(GlossaryCard {
                            term: t.clone(),
                            extract: String::new(),
                            url: format!(
                                "https://{}.wikipedia.org/wiki/{}",
                                lang_code.as_deref().unwrap_or_default(),
                                crate::util::enc(&t)
                            ),
                            language: lang_code.clone().unwrap_or_default(),
                            source: "Wikipedia",
                            fetched_at: cendekia_net::now_unix(),
                        });
                    }
                }
            }
        }
    }
    Ok(out)
}

/// Terjemahan label Wikipedia dari Wikidata (`wbgetentities?props=labels|descriptions`).
pub async fn wikidata_labels(ctx: &Ctx, qid: &str, langs: &[&str]) -> Result<Vec<Badge>> {
    let url = qs(
        &format!("{}/w/api.php", ctx.endpoints.wikidata),
        &[
            ("action", "wbgetentities"),
            ("ids", qid),
            ("props", "labels|descriptions"),
            ("languages", &langs.join("|")),
            ("format", "json"),
        ],
    );
    let Some(v) = crate::util::get_json(ctx, &url, TTL_STATS, &[]).await? else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    if let Some(labels) = v
        .pointer(&format!("/entities/{qid}/labels"))
        .and_then(Value::as_object)
    {
        for (lang, label) in labels {
            if let Some(val) = s(label, "value") {
                out.push(Badge {
                    kind: format!("label:{lang}"),
                    label: val,
                });
            }
        }
    }
    Ok(out)
}

/// Normalisasi istilah dari subjek rekaman: buang tanda kurung, angka, kata umum.
pub fn clean_term(raw: &str) -> Option<String> {
    let t = raw
        .split(['(', '[', ',', ';'])
        .next()
        .unwrap_or("")
        .trim()
        .to_string();
    if t.len() < 3 || t.len() > 60 {
        return None;
    }
    let low = t.to_ascii_lowercase();
    let stop = [
        "the", "and", "for", "of", "in", "on", "a", "an", "dan", "yang", "di", "ke", "dari",
        "study", "research", "analysis",
    ];
    if stop.contains(&low.as_str()) {
        return None;
    }
    Some(t)
}

/// Galat bila kartu glosarium tidak tersedia (dipakai UI untuk menampilkan "tidak tersedia").
pub fn not_found(term: &str) -> Error {
    Error::Unavailable(format!("glosarium: {term} tidak ditemukan"))
}

/// Membersihkan ekstrak agar tidak membawa HTML.
pub fn clean_extract(raw: &str) -> String {
    strip_tags(raw)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_summary_and_rejects_disambiguation() {
        let v = json!({
            "type": "standard",
            "title": "Kredit mikro",
            "extract": "Kredit mikro adalah pinjaman kecil.",
            "content_urls": {"desktop": {"page": "https://id.wikipedia.org/wiki/Kredit_mikro"}}
        });
        let card = parse_summary(&v, "Kredit mikro", "id", 1).expect("card");
        assert_eq!(card.term, "Kredit mikro");
        assert_eq!(card.url, "https://id.wikipedia.org/wiki/Kredit_mikro");
        assert_eq!(card.source, "Wikipedia");
        let dis = json!({"type": "disambiguation", "extract": "x"});
        assert!(parse_summary(&dis, "x", "id", 1).is_none());
        assert!(parse_summary(&json!({"type": "standard"}), "x", "id", 1).is_none());
    }

    #[test]
    fn cleans_subject_terms() {
        assert_eq!(
            clean_term("Microfinance (economics)").as_deref(),
            Some("Microfinance")
        );
        assert!(clean_term("the").is_none());
        assert!(clean_term("ab").is_none());
    }
}
