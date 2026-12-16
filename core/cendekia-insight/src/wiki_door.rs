//! Pintu masuk dari Wikipedia/Wikidata (F30): dari sebuah topik, ambil rujukan artikel Wikipedia
//! bahasa Indonesia dan Inggris yang memuat DOI/ISBN/URL (`prop=wikitext|externallinks`),
//! resolusikan ke rekaman (OpenAlex/Crossref/OpenLibrary), sertakan entitas Wikidata
//! (`wbsearchentities`) dan istilah terkait, lalu tampilkan sebagai "titik awal ke sumber primer".
//! Wikipedia bukan untuk dikutip; lisensi CC BY-SA dicantumkan.

use cendekia_sources::util;
use cendekia_sources::{crossref, openalex, openlibrary, Ctx};
use cendekia_types::{Error, Kind, Record, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Satu rujukan yang ditemukan pada artikel Wikipedia.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WikiReference {
    /// Teks rujukan mentah yang telah dibersihkan.
    pub raw: String,
    pub doi: Option<String>,
    pub isbn: Option<String>,
    pub url: Option<String>,
    /// `terresolusi`, `tidak ditemukan`, atau `tautan`.
    pub status: String,
    pub record: Option<Record>,
}

/// Entitas Wikidata untuk istilah topik.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WikidataEntity {
    pub qid: String,
    pub label: String,
    pub description: Option<String>,
    pub url: String,
}

/// Satu bahasa Wikipedia yang diperiksa.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WikiSource {
    pub lang: String,
    pub page_title: String,
    pub page_url: String,
    /// Jumlah rujukan mentah yang diambil.
    pub reference_count: usize,
    /// Teks artikel (ringkas) untuk konteks.
    pub extract: String,
}

/// Laporan F30.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WikiDoorReport {
    pub topic: String,
    pub sources: Vec<WikiSource>,
    pub references: Vec<WikiReference>,
    pub entities: Vec<WikidataEntity>,
    pub related_terms: Vec<String>,
    pub attribution: String,
    pub disclaimer: String,
}

/// Membersihkan teks rujukan: buang templat/tag wikitext sederhana, rapikan spasi.
pub fn clean_reference(raw: &str) -> String {
    let mut out = String::new();
    let mut depth_braces = 0i32;
    let mut depth_brackets = 0i32;
    let chars: Vec<char> = raw.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied().unwrap_or(' ');
        if c == '{' && next == '{' {
            depth_braces += 1;
            i += 2;
            continue;
        }
        if c == '}' && next == '}' {
            depth_braces = (depth_braces - 1).max(0);
            i += 2;
            continue;
        }
        if c == '[' && next == '[' {
            depth_brackets += 1;
            i += 2;
            continue;
        }
        if c == ']' && next == ']' {
            depth_brackets = (depth_brackets - 1).max(0);
            i += 2;
            continue;
        }
        if c == '<' {
            if let Some(end) = chars[i..].iter().position(|&x| x == '>') {
                i += end + 1;
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    let _ = (depth_braces, depth_brackets);
    let cleaned: String = out
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim_matches(['|', ']', '[', ' '])
        .to_string();
    cleaned.chars().take(400).collect()
}

/// DOI pertama yang tampak di teks rujukan.
pub fn find_doi(text: &str) -> Option<String> {
    let low = text.to_ascii_lowercase();
    let idx = low.find("10.")?;
    let rest = &text[idx..];
    let candidate: String = rest
        .chars()
        .take_while(|c| !c.is_whitespace() && !matches!(c, '|' | '}' | ']' | '<' | '"' | ',' | ';'))
        .collect();
    let candidate = candidate.trim_end_matches('.');
    if candidate.contains('/') && candidate.len() >= 6 {
        Some(util::norm_doi(candidate))
    } else {
        None
    }
}

/// ISBN pertama yang tampak di teks (10/13 digit dengan pemisah opsional).
pub fn find_isbn(text: &str) -> Option<String> {
    let low = text.to_ascii_lowercase();
    let idx = low.find("isbn")?;
    let rest = text[idx + 4..].trim_start_matches(['=', ' ', ':', '\t', '\u{a0}']);
    let mut digits = String::new();
    let mut seps = 0usize;
    for c in rest.chars() {
        if c.is_ascii_digit() {
            digits.push(c);
            if digits.len() == 13 {
                return Some(digits);
            }
        } else if c == '-' || c == ' ' {
            seps += 1;
            if seps > 12 {
                break;
            }
        } else if c == 'x' || c == 'X' {
            if digits.len() == 9 {
                digits.push('X');
                return Some(digits);
            }
            break;
        } else {
            break;
        }
    }
    if digits.len() == 10 || digits.len() == 13 {
        Some(digits)
    } else {
        None
    }
}

/// URL eksternal pertama yang tampak di teks.
pub fn find_url(text: &str) -> Option<String> {
    for token in text.split(|c: char| c.is_whitespace() || matches!(c, '|' | '}' | ']' | '<' | '>'))
    {
        let t = token.trim_matches(['[', ']', '"', '\'']);
        let Some(start) = t.find("https://").or_else(|| t.find("http://")) else {
            continue;
        };
        let url = t[start..].trim_end_matches(['.', ',', ';']);
        if url.len() > 8 {
            return Some(url.to_string());
        }
    }
    None
}

/// Isi templat `{{cite ...}}`/`{{citation ...}}` dan `<ref>...</ref>` berisi identitas.
pub fn reference_blocks(wikitext: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let chars: Vec<char> = wikitext.chars().collect();
    let mut i = 0;
    let mut depth = 0i32;
    let mut buf = String::new();
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied().unwrap_or(' ');
        if c == '{' && next == '{' {
            if depth == 0 {
                buf.clear();
            }
            depth += 1;
            i += 2;
            continue;
        }
        if c == '}' && next == '}' {
            if depth > 0 {
                depth -= 1;
                if depth == 0 {
                    let b = buf.trim().to_string();
                    if b.starts_with("cite") || b.starts_with("citation") || b.contains("doi=") {
                        out.push(b);
                    }
                }
            }
            i += 2;
            continue;
        }
        if depth > 0 {
            buf.push(c);
        }
        i += 1;
    }
    // `<ref>...</ref>` yang bukan templat.
    let mut offset = 0usize;
    while offset < wikitext.len() {
        let rest = &wikitext[offset..];
        let Some(pos) = rest.find("<ref") else {
            break;
        };
        let start = offset + pos;
        let Some(gt) = wikitext[start..].find('>') else {
            break;
        };
        let body_start = start + gt + 1;
        let Some(end) = wikitext[body_start..].find("</ref>") else {
            break;
        };
        let body = &wikitext[body_start..body_start + end];
        if !body.contains("{{") && (body.contains("http") || body.contains("10.")) {
            out.push(body.trim().to_string());
        }
        offset = body_start + end + 6;
    }
    out.truncate(40);
    out
}

/// Wikitext + daftar rujukan mentah + metadata sumber dari satu halaman.
async fn fetch_page(
    page_title: &str,
    ctx: &Ctx,
    lang: &str,
) -> Result<Option<(WikiSource, String)>> {
    let base = if lang == "en" {
        &ctx.endpoints.wikipedia_en
    } else {
        &ctx.endpoints.wikipedia_id
    };
    let url = util::qs(
        &format!("{}/w/api.php", base),
        &[
            ("action", "parse"),
            ("page", page_title),
            ("prop", "wikitext|externallinks"),
            ("format", "json"),
            ("formatversion", "2"),
            ("redirects", "1"),
        ],
    );
    let Some(v) = util::get_json(ctx, &url, util::TTL_STATS, &[]).await? else {
        return Ok(None);
    };
    let Some(parse) = v.get("parse") else {
        return Ok(None);
    };
    let title = parse
        .get("title")
        .and_then(|t| t.as_str())
        .unwrap_or(page_title)
        .to_string();
    let wikitext = parse
        .get("wikitext")
        .and_then(|w| w.as_str())
        .map(str::to_string)
        .or_else(|| {
            parse
                .pointer("/wikitext/*")
                .and_then(|w| w.as_str())
                .map(str::to_string)
        })
        .unwrap_or_default();
    let mut extract: String = wikitext
        .lines()
        .filter(|l| {
            !l.trim_start()
                .starts_with(['=', '{', '|', '}', '!', '*', '#', '<'])
        })
        .collect::<Vec<_>>()
        .join(" ");
    extract = clean_reference(&extract);
    extract.truncate(600);
    let mut extra_refs = String::new();
    if let Some(links) = parse.get("externallinks").and_then(|l| l.as_array()) {
        for l in links {
            if let Some(u) = l.as_str() {
                extra_refs.push_str(&format!("tautan: {u}\n"));
            }
        }
    }
    let mut combined = wikitext.clone();
    combined.push_str("\n<ref>");
    combined.push_str(&extra_refs.replace('\n', "</ref>\n<ref>"));
    combined.push_str("</ref>");
    let refs = reference_blocks(&combined);
    let src = WikiSource {
        lang: lang.to_string(),
        page_title: title.clone(),
        page_url: format!(
            "https://{}.wikipedia.org/wiki/{}",
            if lang == "en" { "en" } else { "id" },
            util::enc(&title.replace(' ', "_"))
        ),
        reference_count: refs.len(),
        extract,
    };
    Ok(Some((src, combined)))
}

/// Mencari judul halaman pertama untuk istilah pada satu bahasa Wikipedia.
async fn search_title(ctx: &Ctx, term: &str, lang: &str) -> Option<String> {
    let base = if lang == "en" {
        &ctx.endpoints.wikipedia_en
    } else {
        &ctx.endpoints.wikipedia_id
    };
    let url = util::qs(
        &format!("{}/w/api.php", base),
        &[
            ("action", "query"),
            ("list", "search"),
            ("srsearch", term),
            ("srlimit", "1"),
            ("format", "json"),
        ],
    );
    let v = util::get_json(ctx, &url, util::TTL_STATS, &[])
        .await
        .ok()??;
    v.pointer("/query/search/0/title")
        .and_then(|x| x.as_str())
        .map(str::to_string)
}

/// Entitas Wikidata untuk istilah.
async fn wikidata_entities(ctx: &Ctx, term: &str, lang: &str) -> Vec<WikidataEntity> {
    let url = util::qs(
        &format!("{}/w/api.php", ctx.endpoints.wikidata),
        &[
            ("action", "wbsearchentities"),
            ("search", term),
            ("language", lang),
            ("uselang", lang),
            ("limit", "5"),
            ("format", "json"),
        ],
    );
    let Ok(Some(v)) = util::get_json(ctx, &url, util::TTL_STATS, &[]).await else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(arr) = v.get("search").and_then(|s| s.as_array()) {
        for e in arr {
            let Some(id) = e.get("id").and_then(|x| x.as_str()) else {
                continue;
            };
            let label = e
                .get("label")
                .and_then(|x| x.as_str())
                .unwrap_or(id)
                .to_string();
            let description = e
                .get("description")
                .and_then(|x| x.as_str())
                .map(str::to_string);
            out.push(WikidataEntity {
                qid: id.to_string(),
                url: format!("https://www.wikidata.org/wiki/{id}"),
                label,
                description,
            });
        }
    }
    out
}

/// Meresolusikan satu rujukan ke rekaman (DOI → OpenAlex/Crossref, ISBN → OpenLibrary, URL).
async fn resolve_ref(ctx: &Ctx, r: &WikiReference) -> WikiReference {
    let mut out = r.clone();
    if let Some(doi) = &r.doi {
        if let Ok(Some(rec)) = openalex::get_work(ctx, doi).await {
            out.record = Some(rec);
            out.status = "terresolusi".into();
            return out;
        }
        if let Ok(Some(rec)) = crossref::get_work(ctx, doi).await {
            out.record = Some(rec);
            out.status = "terresolusi".into();
            return out;
        }
        out.status = "tidak ditemukan".into();
        return out;
    }
    if let Some(isbn) = &r.isbn {
        if let Ok(Some(rec)) = openlibrary::by_isbn(ctx, isbn).await {
            out.record = Some(rec);
            out.status = "terresolusi".into();
            return out;
        }
        out.status = "tidak ditemukan".into();
        return out;
    }
    if let Some(url) = &r.url {
        let mut id_map = BTreeMap::new();
        id_map.insert("url".to_string(), url.clone());
        out.record = Some(Record {
            id_internal: format!("url:{url}"),
            kind: Kind::Other,
            title: r.raw.clone(),
            urls: vec![url.clone()],
            source_ids: id_map,
            fetched_at: cendekia_net::now_unix(),
            ..Default::default()
        });
        out.status = "tautan".into();
    }
    out
}

/// Mengubah satu blok rujukan menjadi `WikiReference`.
pub fn parse_reference_block(raw: &str) -> Option<WikiReference> {
    let cleaned = clean_reference(raw);
    if cleaned.is_empty() {
        return None;
    }
    let doi = find_doi(&cleaned).or_else(|| find_doi(raw));
    let isbn = find_isbn(&cleaned).or_else(|| find_isbn(raw));
    let url = find_url(&cleaned).or_else(|| find_url(raw));
    if doi.is_none() && isbn.is_none() && url.is_none() {
        return None;
    }
    Some(WikiReference {
        raw: cleaned,
        doi,
        isbn,
        url,
        status: "belum".into(),
        record: None,
    })
}

/// Laporan F30 lengkap untuk `topic`.
pub async fn report(ctx: &Ctx, topic: &str) -> Result<WikiDoorReport> {
    let t = topic.trim();
    if t.len() < 3 {
        return Err(Error::Invalid("topik terlalu pendek".into()));
    }
    let mut sources: Vec<WikiSource> = Vec::new();
    let mut raw_refs: Vec<String> = Vec::new();
    for lang in ["id", "en"] {
        let mut fetched = fetch_page(t, ctx, lang).await.unwrap_or(None);
        if fetched.is_none() {
            if let Some(hit) = search_title(ctx, t, lang).await {
                fetched = fetch_page(&hit, ctx, lang).await.unwrap_or(None);
            }
        }
        if let Some((src, combined)) = fetched {
            raw_refs.extend(reference_blocks(&combined));
            sources.push(src);
        }
    }
    let mut references: Vec<WikiReference> = Vec::new();
    let mut seen_doi: Vec<String> = Vec::new();
    let mut seen_isbn: Vec<String> = Vec::new();
    for raw in raw_refs {
        let Some(r) = parse_reference_block(&raw) else {
            continue;
        };
        if let Some(d) = &r.doi {
            if seen_doi.contains(d) {
                continue;
            }
            seen_doi.push(d.clone());
        }
        if let Some(i) = &r.isbn {
            if seen_isbn.contains(i) {
                continue;
            }
            seen_isbn.push(i.clone());
        }
        references.push(r);
        if references.len() >= 25 {
            break;
        }
    }
    let mut resolved: Vec<WikiReference> = Vec::new();
    for r in references {
        resolved.push(resolve_ref(ctx, &r).await);
    }
    let entities = wikidata_entities(ctx, t, "id").await;
    let mut related_terms: Vec<String> = Vec::new();
    for e in &entities {
        if !related_terms.contains(&e.label) {
            related_terms.push(e.label.clone());
        }
    }
    for s in &sources {
        if !related_terms.contains(&s.page_title) {
            related_terms.push(s.page_title.clone());
        }
    }
    Ok(WikiDoorReport {
        topic: t.to_string(),
        sources,
        references: resolved,
        entities,
        related_terms,
        attribution: "Teks Wikipedia berlisensi CC BY-SA 4.0; entitas dari Wikidata (CC0). Sumber asli tercantum pada setiap rujukan.".into(),
        disclaimer: "Wikipedia bukan sumber yang dikutip dalam karya ilmiah; halaman ini adalah titik awal menuju sumber primer.".into(),
    })
}

/// Jumlah rujukan yang terresolusi ke rekaman.
pub fn resolved_count(r: &WikiDoorReport) -> usize {
    r.references
        .iter()
        .filter(|x| x.status == "terresolusi")
        .count()
}

/// Ringkasan untuk kartu: (total rujukan, terresolusi, entitas Wikidata).
pub fn stats(r: &WikiDoorReport) -> (usize, usize, usize) {
    (r.references.len(), resolved_count(r), r.entities.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_wikitext_and_finds_identifiers() {
        let raw = "{{cite journal |last=Smith |title=Kredit mikro |doi=10.1000/ABC.123 |url=https://example.org/a }}";
        let cleaned = clean_reference(raw);
        assert!(!cleaned.contains("{{"));
        assert_eq!(find_doi(raw).as_deref(), Some("10.1000/abc.123"));
        assert_eq!(find_url(raw).as_deref(), Some("https://example.org/a"));
        let isbn = "Buku contoh ISBN 978-602-1234-56-7 terbitan Uji";
        assert_eq!(find_isbn(isbn).as_deref(), Some("9786021234567"));
        assert_eq!(
            find_isbn("ISBN 0-306-40615-2"),
            Some("0306406152".to_string())
        );
        assert!(find_doi("tanpa doi").is_none());
    }

    #[test]
    fn extracts_reference_blocks_from_wikitext() {
        let wt = r#"Artikel tentang kredit mikro.
== Referensi ==
{{cite journal |title=Studi A |doi=10.1/a}}
<ref>Lihat https://example.org/b</ref>
<ref name="x">tanpa tautan</ref>
{{citation |title=Studi B |isbn=9786021234567}}
"#;
        let blocks = reference_blocks(wt);
        assert!(blocks.len() >= 2);
        let refs: Vec<WikiReference> = blocks
            .iter()
            .filter_map(|b| parse_reference_block(b))
            .collect();
        assert!(refs.iter().any(|r| r.doi.as_deref() == Some("10.1/a")));
        assert!(refs
            .iter()
            .any(|r| r.isbn.as_deref() == Some("9786021234567")));
        assert!(refs
            .iter()
            .any(|r| r.url.as_deref() == Some("https://example.org/b")));
    }

    #[test]
    fn resolves_url_reference_locally() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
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
            let r = WikiReference {
                raw: "tautan: https://example.org/paper".into(),
                doi: None,
                isbn: None,
                url: Some("https://example.org/paper".into()),
                status: "belum".into(),
                record: None,
            };
            let out = resolve_ref(&ctx, &r).await;
            assert_eq!(out.status, "tautan");
            assert_eq!(
                out.record.unwrap().urls,
                vec!["https://example.org/paper".to_string()]
            );
        });
    }

    #[test]
    fn report_rejects_short_topic_and_stats_shape() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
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
            assert!(report(&ctx, "ab").await.is_err());
            let empty = WikiDoorReport {
                topic: "t".into(),
                sources: vec![],
                references: vec![],
                entities: vec![],
                related_terms: vec![],
                attribution: String::new(),
                disclaimer: String::new(),
            };
            assert_eq!(stats(&empty), (0, 0, 0));
        });
    }
}
