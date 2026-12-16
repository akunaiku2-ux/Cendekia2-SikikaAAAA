//! Project Gutenberg lewat Gutendex (`gutendex.com/books?search=`) dan Google Books API
//! (cadangan metadata ISBN, tanpa kunci).

use crate::util::{qs, s, TTL_METADATA, TTL_SEARCH};
use crate::{Caps, Ctx, Provider};
use async_trait::async_trait;
use cendekia_types::{
    AuthorMeta, Ident, IdentKind, Kind, OaLocation, Provenance, Query, Record, Result,
};
use serde_json::Value;
use std::collections::BTreeMap;

fn gutenberg_authors(v: &Value) -> Vec<AuthorMeta> {
    v.get("authors")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|a| {
                    let name = s(a, "name")?;
                    // Gutendex memberi nama terbalik "Aminah, Siti".
                    let name = match name.split_once(',') {
                        Some((last, first)) if !first.trim().is_empty() => {
                            format!("{} {}", first.trim(), last.trim())
                        }
                        _ => name,
                    };
                    Some(AuthorMeta {
                        name,
                        ..Default::default()
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn parse_gutendex(v: &Value, fetched_at: i64) -> Vec<Record> {
    let mut out = Vec::new();
    let Some(arr) = v.get("results").and_then(Value::as_array) else {
        return out;
    };
    for b in arr {
        let Some(title) = s(b, "title") else { continue };
        let id = b.get("id").and_then(Value::as_i64).unwrap_or(0);
        let mut urls = Vec::new();
        let mut oa = Vec::new();
        if let Some(formats) = b.get("formats").and_then(Value::as_object) {
            for (mime, url) in formats {
                if let Some(u) = url.as_str() {
                    if u.starts_with("http") {
                        if mime.contains("html")
                            && !urls.iter().any(|x: &String| x.contains("gutenberg.org"))
                        {
                            urls.insert(0, u.to_string());
                        }
                        if mime.contains("text/plain") && oa.len() < 2 {
                            oa.push(OaLocation {
                                url: u.to_string(),
                                version: Some("published".into()),
                                license: None,
                                host: Some("gutenberg.org".into()),
                            });
                        }
                    }
                }
            }
        }
        if urls.is_empty() {
            urls.push(format!("https://www.gutenberg.org/ebooks/{id}"));
        }
        let year = b
            .get("authors")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .and_then(|x| x.get("birth_year").or_else(|| x.get("death_year")))
            .and_then(Value::as_i64)
            .map(|y| y as i32);
        let _ = year;
        let mut source_ids = BTreeMap::new();
        source_ids.insert("gutenberg".to_string(), id.to_string());
        out.push(Record {
            id_internal: format!("gutenberg:{id}"),
            kind: Kind::Book,
            title,
            authors: gutenberg_authors(b),
            lang: b
                .get("languages")
                .and_then(Value::as_array)
                .and_then(|a| a.first())
                .and_then(Value::as_str)
                .map(str::to_string),
            subjects: b
                .get("subjects")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .take(6)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default(),
            urls,
            oa_status: Some("public-domain".into()),
            oa_locations: oa,
            license: Some("Public domain".into()),
            source_ids,
            fetched_at,
            provenance: vec![Provenance {
                field: "all".into(),
                source: "gutenberg".into(),
                fetched_at,
            }],
            ..Default::default()
        });
    }
    out
}

pub async fn search(ctx: &Ctx, q: &Query) -> Result<Vec<Record>> {
    let base = format!("{}/books", ctx.endpoints.gutendex);
    let url = qs(&base, &[("search", q.text.trim())]);
    let Some(v) = crate::util::get_json(ctx, &url, TTL_SEARCH, &[]).await? else {
        return Ok(Vec::new());
    };
    let mut out = parse_gutendex(&v, cendekia_net::now_unix());
    out.truncate(q.page_size.clamp(1, 50) as usize);
    Ok(out)
}

/// Penyedia Project Gutenberg.
pub struct GutenbergProvider;

#[async_trait]
impl Provider for GutenbergProvider {
    fn id(&self) -> &'static str {
        "gutenberg"
    }
    fn kinds(&self) -> &'static [Kind] {
        &[Kind::Book]
    }
    fn capabilities(&self) -> Caps {
        Caps {
            search: true,
            lookup_by_id: true,
            citations: false,
            oa_locations: true,
            requires_key: false,
        }
    }
    async fn search(&self, q: &Query, ctx: &Ctx) -> Result<Vec<Record>> {
        search(ctx, q).await
    }
    async fn lookup(&self, id: &Ident, ctx: &Ctx) -> Result<Option<Record>> {
        if let IdentKind::Internal = id.kind {
            if let Some(gid) = id.value.trim().strip_prefix("gutenberg:") {
                let url = format!("{}/books/{}", ctx.endpoints.gutendex, crate::util::enc(gid));
                if let Some(v) = crate::util::get_json(ctx, &url, TTL_METADATA, &[]).await? {
                    let single = serde_json::json!({"results": [v]});
                    return Ok(parse_gutendex(&single, cendekia_net::now_unix())
                        .into_iter()
                        .next());
                }
            }
        }
        Ok(None)
    }
}

/// Google Books API sebagai cadangan metadata ISBN (opsional, tanpa kunci).
pub async fn google_books_isbn(ctx: &Ctx, isbn: &str) -> Result<Vec<Record>> {
    let clean: String = isbn
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == 'X' || *c == 'x')
        .collect();
    let url = qs(
        &format!("{}/books/v1/volumes", ctx.endpoints.google_books),
        &[("q", &format!("isbn:{clean}"))],
    );
    let Some(v) = crate::util::get_json(ctx, &url, TTL_METADATA, &[]).await? else {
        return Ok(Vec::new());
    };
    Ok(parse_google_books(&v, cendekia_net::now_unix(), &clean))
}

pub fn parse_google_books(v: &Value, fetched_at: i64, isbn_hint: &str) -> Vec<Record> {
    let mut out = Vec::new();
    let Some(arr) = v.get("items").and_then(Value::as_array) else {
        return out;
    };
    for item in arr {
        let vi = item.get("volumeInfo").unwrap_or(&Value::Null);
        let Some(title) = s(vi, "title") else {
            continue;
        };
        let authors = vi
            .get("authors")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(|n| AuthorMeta {
                        name: n.to_string(),
                        ..Default::default()
                    })
                    .collect()
            })
            .unwrap_or_default();
        let year = s(vi, "publishedDate")
            .and_then(|d| d.chars().take(4).collect::<String>().parse::<i32>().ok());
        let isbn: Vec<String> = vi
            .get("industryIdentifiers")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|x| s(x, "identifier")).collect())
            .unwrap_or_else(|| vec![isbn_hint.to_string()]);
        let mut source_ids = BTreeMap::new();
        if let Some(id) = s(item, "id") {
            source_ids.insert("google_books".to_string(), id);
        }
        out.push(Record {
            id_internal: format!("googlebooks:{}", s(item, "id").unwrap_or_default()),
            kind: Kind::Book,
            title,
            authors,
            year,
            venue: s(vi, "publisher"),
            isbn,
            r#abstract: s(vi, "description"),
            subjects: vi
                .get("categories")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default(),
            lang: s(vi, "language"),
            urls: s(vi, "infoLink")
                .into_iter()
                .filter(|u| u.starts_with("http"))
                .collect(),
            source_ids,
            fetched_at,
            provenance: vec![Provenance {
                field: "all".into(),
                source: "google_books".into(),
                fetched_at,
            }],
            ..Default::default()
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_gutendex_results() {
        let v = json!({"results": [{
            "id": 1342,
            "title": "Pride and Prejudice",
            "authors": [{"name": "Austen, Jane", "birth_year": 1775, "death_year": 1817}],
            "languages": ["en"],
            "subjects": ["Courtship -- Fiction"],
            "formats": {
                "text/html": "https://www.gutenberg.org/files/1342/1342-h/1342-h.htm",
                "text/plain; charset=utf-8": "https://www.gutenberg.org/files/1342/1342-0.txt"
            }
        }]});
        let recs = parse_gutendex(&v, 1);
        assert_eq!(recs.len(), 1);
        assert_eq!(recs[0].title, "Pride and Prejudice");
        assert_eq!(recs[0].authors[0].name, "Jane Austen");
        assert_eq!(recs[0].lang.as_deref(), Some("en"));
        assert!(recs[0].urls[0].contains("gutenberg.org"));
        assert_eq!(recs[0].id_internal, "gutenberg:1342");
    }

    #[test]
    fn parses_google_books_isbn_fallback() {
        let v = json!({"items": [{"id": "vol1", "volumeInfo": {
            "title": "Ekonomi Mikro", "authors": ["Siti Aminah"], "publishedDate": "2015-03",
            "industryIdentifiers": [{"type": "ISBN_13", "identifier": "9789791234567"}],
            "publisher": "Penerbit Uji", "language": "id",
            "infoLink": "https://books.google.com/books?id=vol1"
        }}]});
        let recs = parse_google_books(&v, 3, "9789791234567");
        assert_eq!(recs.len(), 1);
        assert_eq!(recs[0].year, Some(2015));
        assert_eq!(recs[0].isbn, vec!["9789791234567".to_string()]);
        assert_eq!(recs[0].venue.as_deref(), Some("Penerbit Uji"));
    }
}
