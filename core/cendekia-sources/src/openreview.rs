//! OpenReview API v2 (`api2.openreview.net`): submisi publik dan ulasan sejawat terbuka (F18).
//! Pencarian: `GET /notes/search?term=...&type=terms&content=all`; catatan forum:
//! `GET /notes?forum=<id>&details=replies`.

use crate::util::{i64_of, qs, s, strip_tags, TTL_METADATA, TTL_SEARCH};
use crate::{Caps, Ctx, Provider};
use async_trait::async_trait;
use cendekia_types::{AuthorMeta, Ident, IdentKind, Kind, Provenance, Query, Record, Result};
use serde_json::Value;
use std::collections::BTreeMap;

/// Konten note OpenReview bisa berbentuk `{"value": "..."}` (v2) atau string langsung.
pub fn content_str(content: &Value, key: &str) -> Option<String> {
    let v = content.get(key)?;
    if let Some(sv) = v.as_str() {
        return Some(sv.trim().to_string()).filter(|x| !x.is_empty());
    }
    if let Some(inner) = v.get("value") {
        if let Some(sv) = inner.as_str() {
            return Some(sv.trim().to_string()).filter(|x| !x.is_empty());
        }
        if let Some(arr) = inner.as_array() {
            let joined = arr
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(", ");
            return Some(joined).filter(|x| !x.is_empty());
        }
    }
    None
}

pub fn content_str_list(content: &Value, key: &str) -> Vec<String> {
    let Some(v) = content.get(key) else {
        return Vec::new();
    };
    let inner = v.get("value").unwrap_or(v);
    match inner {
        Value::Array(arr) => arr
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect(),
        Value::String(sv) => sv
            .split(',')
            .map(|x| x.trim().to_string())
            .filter(|x| !x.is_empty())
            .collect(),
        _ => Vec::new(),
    }
}

/// Mengubah satu note submisi menjadi `Record`.
pub fn note_to_record(note: &Value, fetched_at: i64) -> Option<Record> {
    let content = note.get("content")?;
    let title = content_str(content, "title")?;
    let id = s(note, "forum").or_else(|| s(note, "id"))?;
    let authors: Vec<AuthorMeta> = content_str_list(content, "authors")
        .into_iter()
        .map(|name| AuthorMeta {
            name,
            ..Default::default()
        })
        .collect();
    let abstract_text = content_str(content, "abstract").map(|a| strip_tags(&a));
    let keywords = content_str_list(content, "keywords");
    let year = i64_of(note, "cdate")
        .map(|ms| (ms / 1000) as i64)
        .map(|secs| crate::util::iso_date(secs))
        .and_then(|d| d.chars().take(4).collect::<String>().parse::<i32>().ok());
    let invitation = note
        .get("invitations")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| s(note, "invitation"));
    let venue = invitation
        .as_deref()
        .map(|v| v.split("/-/").next().unwrap_or(v).to_string());
    let url = format!("https://openreview.net/forum?id={id}");
    let mut source_ids = BTreeMap::new();
    source_ids.insert("openreview".to_string(), id.clone());
    Some(Record {
        id_internal: format!("openreview:{id}"),
        kind: Kind::Preprint,
        title,
        authors,
        year,
        venue,
        urls: vec![url],
        r#abstract: abstract_text,
        subjects: keywords,
        oa_status: Some("green".into()),
        source_ids,
        fetched_at,
        provenance: vec![Provenance {
            field: "all".into(),
            source: "openreview".into(),
            fetched_at,
        }],
        ..Default::default()
    })
}

pub fn parse_notes(v: &Value, fetched_at: i64) -> Vec<Record> {
    v.get("notes")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|n| note_to_record(n, fetched_at))
                .collect()
        })
        .unwrap_or_default()
}

/// Pencarian submisi OpenReview.
pub async fn search(ctx: &Ctx, q: &Query) -> Result<Vec<Record>> {
    let base = format!("{}/notes/search", ctx.endpoints.openreview);
    let limit = q.page_size.clamp(1, 50).to_string();
    let offset = (q.page.max(1).saturating_sub(1) * q.page_size.clamp(1, 50)).to_string();
    let url = qs(
        &base,
        &[
            ("term", q.text.trim()),
            ("type", "terms"),
            ("content", "all"),
            ("group", "all"),
            ("source", "forum"),
            ("limit", &limit),
            ("offset", &offset),
        ],
    );
    let Some(v) = crate::util::get_json(ctx, &url, TTL_SEARCH, &[]).await? else {
        return Ok(Vec::new());
    };
    Ok(parse_notes(&v, cendekia_net::now_unix()))
}

/// Satu ulasan terbuka OpenReview.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenReviewComment {
    pub invitation: String,
    pub kind: String,
    pub signature: Option<String>,
    pub text: String,
    pub rating: Option<String>,
}

fn reply_kind(note: &Value) -> String {
    let inv = note
        .get("invitations")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .and_then(Value::as_str)
        .or_else(|| note.get("invitation").and_then(Value::as_str))
        .unwrap_or("reply");
    inv.rsplit('/').next().unwrap_or("reply").to_string()
}

pub fn parse_replies(v: &Value) -> Vec<OpenReviewComment> {
    let mut out = Vec::new();
    let Some(arr) = v.get("notes").and_then(Value::as_array) else {
        return out;
    };
    for note in arr {
        let Some(content) = note.get("content") else {
            continue;
        };
        let kind = reply_kind(note);
        let mut parts: Vec<String> = Vec::new();
        for key in [
            "summary",
            "strengths",
            "weaknesses",
            "review",
            "comment",
            "questions",
            "metareview",
            "decision",
        ] {
            if let Some(t) = content_str(content, key) {
                parts.push(format!("{key}: {t}"));
            }
        }
        if parts.is_empty() {
            continue;
        }
        out.push(OpenReviewComment {
            invitation: s(note, "invitations")
                .or_else(|| s(note, "invitation"))
                .unwrap_or_default(),
            kind,
            signature: note
                .get("signatures")
                .and_then(Value::as_array)
                .and_then(|a| a.first())
                .and_then(Value::as_str)
                .map(str::to_string),
            text: parts.join("\n"),
            rating: content_str(content, "rating")
                .or_else(|| content_str(content, "recommendation")),
        });
    }
    out
}

/// Ulasan (replies) untuk sebuah forum/submisi OpenReview.
pub async fn forum_replies(ctx: &Ctx, forum_id: &str) -> Result<Vec<OpenReviewComment>> {
    let url = qs(
        &format!("{}/notes", ctx.endpoints.openreview),
        &[
            ("forum", forum_id),
            ("details", "replies"),
            ("limit", "100"),
        ],
    );
    let Some(v) = crate::util::get_json(ctx, &url, TTL_METADATA, &[]).await? else {
        return Ok(Vec::new());
    };
    Ok(parse_replies(&v))
}

/// Mencocokkan judul ke forum OpenReview (`/notes/search?term=...&source=forum`), lalu
/// mengambil ulasannya. Dipakai F18 saat DOI Crossref tidak tersedia.
pub async fn find_reviews_by_title(ctx: &Ctx, title: &str) -> Result<Vec<OpenReviewComment>> {
    let url = qs(
        &format!("{}/notes/search", ctx.endpoints.openreview),
        &[("term", title.trim()), ("source", "forum"), ("limit", "1")],
    );
    let Some(v) = crate::util::get_json(ctx, &url, TTL_SEARCH, &[]).await? else {
        return Ok(Vec::new());
    };
    let Some(forum) = v
        .get("notes")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .and_then(|n| s(n, "forum").or_else(|| s(n, "id")))
    else {
        return Ok(Vec::new());
    };
    forum_replies(ctx, &forum).await
}

/// Penyedia OpenReview.
pub struct OpenReviewProvider;

#[async_trait]
impl Provider for OpenReviewProvider {
    fn id(&self) -> &'static str {
        "openreview"
    }
    fn kinds(&self) -> &'static [Kind] {
        &[Kind::Preprint, Kind::Article]
    }
    fn capabilities(&self) -> Caps {
        Caps {
            search: true,
            lookup_by_id: true,
            citations: false,
            oa_locations: false,
            requires_key: false,
        }
    }
    async fn search(&self, q: &Query, ctx: &Ctx) -> Result<Vec<Record>> {
        search(ctx, q).await
    }
    async fn lookup(&self, id: &Ident, ctx: &Ctx) -> Result<Option<Record>> {
        if let IdentKind::Internal = id.kind {
            if let Some(forum) = id.value.trim().strip_prefix("openreview:") {
                let url = qs(
                    &format!("{}/notes", ctx.endpoints.openreview),
                    &[("forum", forum), ("limit", "1")],
                );
                if let Some(v) = crate::util::get_json(ctx, &url, TTL_METADATA, &[]).await? {
                    return Ok(parse_notes(&v, cendekia_net::now_unix()).into_iter().next());
                }
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_openreview_forum_notes() {
        let v = json!({"notes": [{
            "id": "abc",
            "forum": "abc",
            "invitations": ["ICLR.cc/2025/Conference/-/Submission"],
            "cdate": 1_700_000_000_000i64,
            "content": {
                "title": {"value": "Kredit Mikro dan Pertumbuhan"},
                "authors": {"value": ["Siti Aminah", "Budi Santoso"]},
                "abstract": {"value": "<p>Ringkasan.</p>"},
                "keywords": {"value": ["economics"]}
            }
        }]});
        let recs = parse_notes(&v, 3);
        assert_eq!(recs.len(), 1);
        let r = &recs[0];
        assert_eq!(r.title, "Kredit Mikro dan Pertumbuhan");
        assert_eq!(r.authors.len(), 2);
        assert_eq!(r.year, Some(2023));
        assert_eq!(r.venue.as_deref(), Some("ICLR.cc/2025/Conference"));
        assert_eq!(r.urls[0], "https://openreview.net/forum?id=abc");
    }

    #[test]
    fn parses_replies_with_kinds_and_ratings() {
        let v = json!({"notes": [
            {"invitations": ["ICLR.cc/2025/Conference/Paper1/-/Official_Review"],
             "signatures": ["Reviewer_1"],
             "content": {"summary": {"value": "Baik"}, "rating": {"value": "8"}}},
            {"invitations": ["ICLR.cc/2025/Conference/Paper1/-/Rebuttal"],
             "content": {"comment": {"value": "Terima kasih"}}}
        ]});
        let c = parse_replies(&v);
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].kind, "Official_Review");
        assert_eq!(c[0].rating.as_deref(), Some("8"));
        assert!(c[0].text.contains("summary: Baik"));
        assert_eq!(c[1].kind, "Rebuttal");
    }
}
