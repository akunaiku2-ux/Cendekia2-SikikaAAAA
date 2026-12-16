//! Open Library (`/search.json`, `/isbn/{isbn}.json`, `/works/{id}.json`) dan Internet Archive
//! (`advancedsearch.php`). Internet Archive hanya dipakai untuk item yang dapat dipinjam/diunduh
//! secara legal (flag `lending___is_lendable` atau `mediatype:texts` dengan `access-restricted-item=false`).

use crate::util::{i64_of, qs, s, TTL_METADATA, TTL_SEARCH};
use crate::{Caps, Ctx, Provider};
use async_trait::async_trait;
use cendekia_types::{
    AuthorMeta, Error, Ident, IdentKind, Kind, OaLocation, Provenance, Query, Record, Result,
};
use serde_json::Value;
use std::collections::BTreeMap;

/// Mengubah satu dokumen `search.json` Open Library menjadi `Record` (Kind::Book).
pub fn parse_doc(doc: &Value, fetched_at: i64) -> Option<Record> {
    let title = s(doc, "title")?;
    let key = s(doc, "key").unwrap_or_default();
    let ol_id = key.rsplit('/').next().unwrap_or(&key).to_string();
    let authors: Vec<AuthorMeta> = doc
        .get("author_name")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(|name| AuthorMeta {
                    name: name.to_string(),
                    ..Default::default()
                })
                .collect()
        })
        .unwrap_or_default();
    let year = i64_of(doc, "first_publish_year").map(|y| y as i32);
    let isbn: Vec<String> = doc
        .get("isbn")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .take(20)
                .collect()
        })
        .unwrap_or_default();
    let subjects: Vec<String> = doc
        .get("subject")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .take(10)
                .collect()
        })
        .unwrap_or_default();
    let mut urls = vec![format!("https://openlibrary.org{key}")];
    if let Some(ia) = doc
        .get("ia")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .and_then(Value::as_str)
    {
        let borrowable = s(doc, "ebook_access")
            .map(|e| e == "borrowable" || e == "public")
            .unwrap_or(false)
            || doc
                .get("ia_collection_s")
                .and_then(Value::as_str)
                .map(|c| c.contains("inlibrary") || c.contains("lending"))
                .unwrap_or(false);
        if borrowable {
            urls.push(format!("https://archive.org/details/{ia}"));
        }
    }
    // `language` berisi kode MARC ("ind", "eng"); dipetakan ke ISO 639-1 bila dikenali.
    let lang = doc
        .get("language")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .and_then(Value::as_str)
        .map(|l| match l {
            "ind" | "indonesian" => "id",
            "eng" | "english" => "en",
            other => other,
        })
        .map(str::to_string);
    let mut source_ids = BTreeMap::new();
    if !ol_id.is_empty() {
        source_ids.insert("openlibrary".to_string(), ol_id);
    }
    Some(Record {
        id_internal: format!("openlibrary:{key}"),
        kind: Kind::Book,
        title,
        authors,
        year,
        lang,
        isbn,
        subjects,
        urls,
        oa_locations: Vec::new(),
        source_ids,
        fetched_at,
        provenance: vec![Provenance {
            field: "all".into(),
            source: "openlibrary".into(),
            fetched_at,
        }],
        ..Default::default()
    })
}

pub fn parse_search(v: &Value, fetched_at: i64) -> Vec<Record> {
    v.get("docs")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|d| parse_doc(d, fetched_at))
                .collect()
        })
        .unwrap_or_default()
}

/// Pencarian buku via judul/penulis/ISBN.
pub async fn search(ctx: &Ctx, q: &Query) -> Result<Vec<Record>> {
    let base = format!("{}/search.json", ctx.endpoints.openlibrary);
    let limit = q.page_size.clamp(1, 50).to_string();
    let page = q.page.max(1).to_string();
    let text = q.text.trim();
    // ISBN (10/13 digit, boleh bertanda hubung) diperlakukan sebagai kueri `isbn:`.
    let clean_isbn: String = text
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == 'X' || *c == 'x')
        .collect();
    let query = if clean_isbn.len() == 10 || clean_isbn.len() == 13 {
        format!("isbn:{clean_isbn}")
    } else {
        text.to_string()
    };
    let url = qs(
        &base,
        &[
            ("q", &query),
            ("limit", &limit),
            ("page", &page),
            ("fields", "key,title,author_name,first_publish_year,isbn,subject,language,ia,ebook_access,ia_collection_s,edition_count"),
        ],
    );
    let Some(v) = crate::util::get_json(ctx, &url, TTL_SEARCH, &[]).await? else {
        return Ok(Vec::new());
    };
    let mut out = parse_search(&v, cendekia_net::now_unix());
    if let (Some(yf), Some(yt)) = (q.year_from, q.year_to) {
        out.retain(|r| r.year.map(|y| y >= yf && y <= yt).unwrap_or(true));
    }
    Ok(out)
}

/// Ambil metadata edisi lewat ISBN (`/isbn/{isbn}.json`).
pub async fn by_isbn(ctx: &Ctx, isbn: &str) -> Result<Option<Record>> {
    let clean: String = isbn
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == 'X' || *c == 'x')
        .collect();
    if clean.len() != 10 && clean.len() != 13 {
        return Err(Error::Invalid("ISBN harus 10 atau 13 digit".into()));
    }
    let url = format!(
        "{}/isbn/{}.json",
        ctx.endpoints.openlibrary,
        crate::util::enc(&clean)
    );
    let Some(v) = crate::util::get_json(ctx, &url, TTL_METADATA, &[]).await? else {
        return Ok(None);
    };
    let Some(title) = s(&v, "title") else {
        return Ok(None);
    };
    let authors = v
        .get("by_statement")
        .and_then(Value::as_str)
        .map(|b| {
            b.split(";")
                .map(|n| AuthorMeta {
                    name: n.trim().to_string(),
                    ..Default::default()
                })
                .filter(|a| !a.name.is_empty())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let mut source_ids = BTreeMap::new();
    source_ids.insert("openlibrary".to_string(), clean.clone());
    Ok(Some(Record {
        id_internal: format!("isbn:{}", clean.replace('-', "")),
        kind: Kind::Book,
        title,
        authors,
        isbn: vec![clean.clone()],
        urls: vec![format!("https://openlibrary.org/isbn/{clean}")],
        source_ids,
        fetched_at: cendekia_net::now_unix(),
        provenance: vec![Provenance {
            field: "all".into(),
            source: "openlibrary".into(),
            fetched_at: cendekia_net::now_unix(),
        }],
        ..Default::default()
    }))
}

/// Query string dengan nama parameter berulang (`fl[]` beberapa kali).
fn qs_multi(base: &str, params: &[(&str, &str)]) -> String {
    let mut out = String::from(base);
    for (i, (k, v)) in params.iter().enumerate() {
        out.push(if i == 0 {
            if base.contains('?') {
                '&'
            } else {
                '?'
            }
        } else {
            '&'
        });
        out.push_str(&crate::util::enc(k));
        out.push('=');
        out.push_str(&crate::util::enc(v));
    }
    out
}

/// Internet Archive advancedsearch: hanya item teks yang dapat dipinjam/diunduh legal.
pub async fn archive_search(ctx: &Ctx, text: &str, limit: u32) -> Result<Vec<Record>> {
    let base = format!("{}/advancedsearch.php", ctx.endpoints.archive_org);
    let safe = text.replace('"', " ");
    let q = format!(
        "(title:(\"{safe}\") OR creator:(\"{safe}\")) AND mediatype:texts AND access-restricted-item:false"
    );
    let rows = limit.clamp(1, 50).to_string();
    let url = qs_multi(
        &base,
        &[
            ("q", &q),
            ("fl[]", "identifier"),
            ("fl[]", "title"),
            ("fl[]", "creator"),
            ("fl[]", "date"),
            ("fl[]", "licenseurl"),
            ("rows", &rows),
            ("output", "json"),
        ],
    );
    let Some(v) = crate::util::get_json(ctx, &url, TTL_SEARCH, &[]).await? else {
        return Ok(Vec::new());
    };
    Ok(parse_archive(&v, cendekia_net::now_unix()))
}

pub fn parse_archive(v: &Value, fetched_at: i64) -> Vec<Record> {
    let mut out = Vec::new();
    let Some(docs) = v
        .get("response")
        .and_then(|r| r.get("docs"))
        .and_then(Value::as_array)
    else {
        return out;
    };
    for d in docs {
        let Some(title) = s(d, "title") else { continue };
        let Some(ident) = s(d, "identifier") else {
            continue;
        };
        let creators: Vec<AuthorMeta> = match d.get("creator") {
            Some(Value::String(c)) => vec![AuthorMeta {
                name: c.clone(),
                ..Default::default()
            }],
            Some(Value::Array(arr)) => arr
                .iter()
                .filter_map(Value::as_str)
                .map(|c| AuthorMeta {
                    name: c.to_string(),
                    ..Default::default()
                })
                .collect(),
            _ => Vec::new(),
        };
        let year =
            s(d, "date").and_then(|dt| dt.chars().take(4).collect::<String>().parse::<i32>().ok());
        let license = s(d, "licenseurl");
        let url = format!("https://archive.org/details/{ident}");
        let mut source_ids = BTreeMap::new();
        source_ids.insert("archive_org".to_string(), ident.clone());
        out.push(Record {
            id_internal: format!("ia:{ident}"),
            kind: Kind::Book,
            title,
            authors: creators,
            year,
            license: license.clone(),
            urls: vec![url.clone()],
            oa_locations: vec![OaLocation {
                url,
                version: Some("published".into()),
                license,
                host: Some("archive.org".into()),
            }],
            source_ids,
            fetched_at,
            provenance: vec![Provenance {
                field: "all".into(),
                source: "archive_org".into(),
                fetched_at,
            }],
            ..Default::default()
        });
    }
    out
}

/// Penyedia buku: Open Library (pencarian utama) + Internet Archive.
pub struct OpenLibraryProvider;

#[async_trait]
impl Provider for OpenLibraryProvider {
    fn id(&self) -> &'static str {
        "openlibrary"
    }
    fn kinds(&self) -> &'static [Kind] {
        &[Kind::Book]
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
        match id.kind {
            IdentKind::Isbn => by_isbn(ctx, &id.value).await,
            IdentKind::Internal => {
                let v = id.value.trim();
                if let Some(isbn) = v.strip_prefix("isbn:") {
                    by_isbn(ctx, isbn).await
                } else if let Some(ol) = v.strip_prefix("openlibrary:") {
                    let url = format!("{}/search.json", ctx.endpoints.openlibrary);
                    let url = qs(
                        &url,
                        &[("q", &format!("key:{ol}")), ("fields", "key,title,author_name,first_publish_year,isbn,subject,language,ia,ebook_access")],
                    );
                    let Some(v) = crate::util::get_json(ctx, &url, TTL_METADATA, &[]).await? else {
                        return Ok(None);
                    };
                    Ok(parse_search(&v, cendekia_net::now_unix())
                        .into_iter()
                        .next())
                } else {
                    Ok(None)
                }
            }
            _ => Ok(None),
        }
    }
}

/// Pencarian Internet Archive yang memakai `fl[]` berulang. Tidak lewat `Provider`; dipanggil
/// `cendekia-search` mode Buku bila pengguna mengaktifkan arsip.
pub async fn archive_search_fixed(ctx: &Ctx, text: &str, limit: u32) -> Result<Vec<Record>> {
    archive_search(ctx, text, limit).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_openlibrary_search_doc() {
        let v = json!({"docs": [{
            "key": "/works/OL123W",
            "title": "Ekonomi Mikro",
            "author_name": ["Siti Aminah", "Budi"],
            "first_publish_year": 2015,
            "isbn": ["9789791234567"],
            "subject": ["Economics"],
            "language": ["ind"],
            "ia": ["ekonomimikro00"],
            "ebook_access": "borrowable",
            "ia_collection_s": "inlibrary;printdisabled"
        }]});
        let recs = parse_search(&v, 1);
        assert_eq!(recs.len(), 1);
        let r = &recs[0];
        assert_eq!(r.id_internal, "openlibrary:/works/OL123W");
        assert_eq!(r.kind, Kind::Book);
        assert_eq!(r.authors.len(), 2);
        assert_eq!(r.year, Some(2015));
        assert_eq!(r.lang.as_deref(), Some("id"));
        assert!(r
            .urls
            .iter()
            .any(|u| u.contains("archive.org/details/ekonomimikro00")));
    }

    #[test]
    fn parses_archive_docs() {
        let v = json!({"response": {"docs": [
            {"identifier": "buku-1", "title": "Buku Arsip", "creator": "Penulis A", "date": "1999-01-01",
             "licenseurl": "https://creativecommons.org/publicdomain/mark/1.0/"}
        ]}});
        let recs = parse_archive(&v, 2);
        assert_eq!(recs.len(), 1);
        assert_eq!(recs[0].year, Some(1999));
        assert_eq!(
            recs[0].license.as_deref(),
            Some("https://creativecommons.org/publicdomain/mark/1.0/")
        );
        assert_eq!(recs[0].urls[0], "https://archive.org/details/buku-1");
    }

    #[test]
    fn repeated_fl_params_are_encoded() {
        let u = qs_multi(
            "https://archive.org/advancedsearch.php",
            &[("q", "a b"), ("fl[]", "title"), ("fl[]", "date")],
        );
        assert!(u.contains("fl%5B%5D=title"));
        assert!(u.contains("fl%5B%5D=date"));
    }
}
