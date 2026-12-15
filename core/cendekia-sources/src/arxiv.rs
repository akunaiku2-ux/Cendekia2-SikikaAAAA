//! arXiv Atom API (`export.arxiv.org/api/query`): pencarian dengan `search_query`,
//! pencarian ID (`id_list`), dan penguraian entri Atom (judul, penulis, ringkasan, PDF).

use crate::util::{norm_doi, qs, TTL_METADATA, TTL_SEARCH};
use crate::{Caps, Ctx, Provider};
use async_trait::async_trait;
use cendekia_types::{
    AuthorMeta, Ident, IdentKind, Kind, OaLocation, Provenance, Query, Record, Result,
};
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use std::collections::BTreeMap;

fn local(name: &[u8]) -> String {
    let s = String::from_utf8_lossy(name);
    s.rsplit(':').next().unwrap_or("").to_string()
}

fn attr(e: &BytesStart<'_>, key: &[u8]) -> Option<String> {
    e.attributes()
        .flatten()
        .find(|a| a.key.as_ref() == key)
        .and_then(|a| a.unescape_value().ok().map(|v| v.into_owned()))
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ArxivEntry {
    pub id_url: String,
    pub title: String,
    pub summary: String,
    pub authors: Vec<String>,
    pub published: Option<String>,
    pub updated: Option<String>,
    pub categories: Vec<String>,
    pub doi: Option<String>,
    pub pdf_url: Option<String>,
    pub journal_ref: Option<String>,
}

/// ID arXiv pendek dari URL (`http://arxiv.org/abs/2001.00001v2` → `2001.00001`).
pub fn short_id(url: &str) -> String {
    let tail = url.rsplit("/abs/").next().unwrap_or(url);
    let tail = tail.rsplit("/pdf/").next().unwrap_or(tail);
    let tail = tail.trim_end_matches(".pdf");
    strip_version(tail)
}

fn strip_version(id: &str) -> String {
    if let Some((base, ver)) = id.rsplit_once('v') {
        if !ver.is_empty() && ver.chars().all(|c| c.is_ascii_digit()) {
            return base.to_string();
        }
    }
    id.to_string()
}

/// Mengurai respons Atom arXiv.
pub fn parse_atom(xml: &[u8]) -> Result<Vec<ArxivEntry>> {
    let mut reader = Reader::from_reader(xml);
    reader.config_mut().trim_text(true);
    let mut entries: Vec<ArxivEntry> = Vec::new();
    let mut cur: Option<ArxivEntry> = None;
    let mut stack: Vec<String> = Vec::new();
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Eof) => break,
            Ok(Event::Start(e)) => {
                let name = local(e.name().as_ref());
                if name == "entry" {
                    cur = Some(ArxivEntry::default());
                } else if name == "link" {
                    if let Some(entry) = cur.as_mut() {
                        let href = attr(&e, b"href").unwrap_or_default();
                        let title = attr(&e, b"title").unwrap_or_default();
                        let ty = attr(&e, b"type").unwrap_or_default();
                        if (title.eq_ignore_ascii_case("pdf") || ty.contains("pdf"))
                            && entry.pdf_url.is_none()
                            && href.starts_with("http")
                        {
                            entry.pdf_url = Some(href);
                        }
                    }
                }
                stack.push(name);
            }
            Ok(Event::End(e)) => {
                let name = local(e.name().as_ref());
                if name == "entry" {
                    if let Some(entry) = cur.take() {
                        if !entry.title.is_empty() {
                            entries.push(entry);
                        }
                    }
                }
                stack.pop();
            }
            Ok(Event::Text(t)) => {
                let text = t.unescape().map(|c| c.into_owned()).unwrap_or_default();
                let Some(entry) = cur.as_mut() else {
                    buf.clear();
                    continue;
                };
                let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
                match stack.last().map(String::as_str) {
                    Some("id") => {
                        if entry.id_url.is_empty() {
                            entry.id_url = text;
                        }
                    }
                    Some("title") => {
                        if !text.is_empty() {
                            if !entry.title.is_empty() {
                                entry.title.push(' ');
                            }
                            entry.title.push_str(&text);
                        }
                    }
                    Some("summary") => {
                        if !text.is_empty() {
                            if !entry.summary.is_empty() {
                                entry.summary.push(' ');
                            }
                            entry.summary.push_str(&text);
                        }
                    }
                    Some("name") if stack.iter().any(|s| s == "author") => {
                        if !text.is_empty() {
                            entry.authors.push(text);
                        }
                    }
                    Some("published") => entry.published = Some(text),
                    Some("doi") => entry.doi = Some(norm_doi(&text)),
                    Some("journal_ref") => entry.journal_ref = Some(text),
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                let name = local(e.name().as_ref());
                if name == "category" {
                    if let Some(entry) = cur.as_mut() {
                        if let Some(term) = attr(&e, b"term") {
                            if !entry.categories.contains(&term) {
                                entry.categories.push(term);
                            }
                        }
                    }
                } else if name == "link" {
                    if let Some(entry) = cur.as_mut() {
                        let href = attr(&e, b"href").unwrap_or_default();
                        let title = attr(&e, b"title").unwrap_or_default();
                        if title.eq_ignore_ascii_case("pdf")
                            && entry.pdf_url.is_none()
                            && href.starts_with("http")
                        {
                            entry.pdf_url = Some(href);
                        }
                    }
                }
            }
            Err(e) => {
                return Err(cendekia_types::Error::Invalid(format!(
                    "Atom arXiv tidak valid: {e}"
                )))
            }
            _ => {}
        }
        buf.clear();
    }
    Ok(entries)
}

fn entry_to_record(entry: &ArxivEntry, fetched_at: i64) -> Option<Record> {
    let id = short_id(&entry.id_url);
    if id.is_empty() || entry.title.is_empty() {
        return None;
    }
    let year = entry
        .published
        .as_deref()
        .and_then(|d| d.chars().take(4).collect::<String>().parse::<i32>().ok());
    let pdf = entry
        .pdf_url
        .clone()
        .or_else(|| Some(format!("https://arxiv.org/pdf/{id}.pdf")));
    let mut urls = vec![format!("https://arxiv.org/abs/{id}")];
    if let Some(p) = &pdf {
        if !urls.contains(p) {
            urls.push(p.clone());
        }
    }
    let mut source_ids = BTreeMap::new();
    source_ids.insert("arxiv".to_string(), id.clone());
    Some(Record {
        id_internal: match &entry.doi {
            Some(d) => format!("doi:{d}"),
            None => format!("arxiv:{id}"),
        },
        kind: Kind::Preprint,
        title: entry.title.clone(),
        authors: entry
            .authors
            .iter()
            .map(|name| AuthorMeta {
                name: name.clone(),
                ..Default::default()
            })
            .collect(),
        year,
        date: entry
            .published
            .as_deref()
            .map(|d| d.chars().take(10).collect::<String>()),
        venue: entry
            .journal_ref
            .clone()
            .or_else(|| Some("arXiv".to_string())),
        doi: entry.doi.clone(),
        urls,
        r#abstract: Some(entry.summary.clone()).filter(|s| !s.is_empty()),
        subjects: entry.categories.clone(),
        oa_status: Some("green".into()),
        oa_locations: pdf
            .iter()
            .map(|u| OaLocation {
                url: u.clone(),
                version: Some("submitted".into()),
                license: None,
                host: Some("arxiv".into()),
            })
            .collect(),
        source_ids,
        fetched_at,
        provenance: vec![Provenance {
            field: "all".into(),
            source: "arxiv".into(),
            fetched_at,
        }],
        ..Default::default()
    })
}

fn atom_search_query(text: &str) -> String {
    let words: Vec<String> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| format!("all:{w}"))
        .collect();
    if words.is_empty() {
        return "all:".to_string() + text;
    }
    words.join(" AND ")
}

/// Pencarian arXiv.
pub async fn search(ctx: &Ctx, q: &Query) -> Result<Vec<Record>> {
    let base = format!("{}/api/query", ctx.endpoints.arxiv);
    let start = (q.page.max(1).saturating_sub(1) * q.page_size.clamp(1, 50)).to_string();
    let max = q.page_size.clamp(1, 50).to_string();
    let search_query = match q.text.trim().starts_with("10.") {
        true => format!("doi:\"{}\"", q.text.trim()),
        false => atom_search_query(q.text.trim()),
    };
    let url = qs(
        &base,
        &[
            ("search_query", &search_query),
            ("start", &start),
            ("max_results", &max),
            ("sortBy", "relevance"),
            ("sortOrder", "descending"),
        ],
    );
    let xml = crate::util::get_text(ctx, &url, TTL_SEARCH, &[]).await?;
    let entries = parse_atom(xml.as_bytes())?;
    let fetched_at = cendekia_net::now_unix();
    let mut out: Vec<Record> = entries
        .iter()
        .filter_map(|e| entry_to_record(e, fetched_at))
        .collect();
    if let (Some(yf), Some(yt)) = (q.year_from, q.year_to) {
        out.retain(|r| r.year.map(|y| y >= yf && y <= yt).unwrap_or(true));
    }
    Ok(out)
}

/// Mengambil entri lewat `id_list`.
pub async fn by_ids(ctx: &Ctx, ids: &[String]) -> Result<Vec<Record>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let base = format!("{}/api/query", ctx.endpoints.arxiv);
    let url = qs(&base, &[("id_list", &ids.join(",")), ("max_results", "50")]);
    let xml = crate::util::get_text(ctx, &url, TTL_METADATA, &[]).await?;
    let entries = parse_atom(xml.as_bytes())?;
    let fetched_at = cendekia_net::now_unix();
    Ok(entries
        .iter()
        .filter_map(|e| entry_to_record(e, fetched_at))
        .collect())
}

/// Penyedia arXiv.
pub struct ArxivProvider;

#[async_trait]
impl Provider for ArxivProvider {
    fn id(&self) -> &'static str {
        "arxiv"
    }
    fn kinds(&self) -> &'static [Kind] {
        &[Kind::Preprint, Kind::Article]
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
    async fn lookup(&self, ident: &Ident, ctx: &Ctx) -> Result<Option<Record>> {
        let id = match ident.kind {
            IdentKind::Arxiv => strip_version(ident.value.trim()),
            IdentKind::Internal => {
                let v = ident.value.trim();
                if let Some(a) = v.strip_prefix("arxiv:") {
                    strip_version(a)
                } else {
                    return Ok(None);
                }
            }
            _ => return Ok(None),
        };
        Ok(by_ids(ctx, &[id]).await?.into_iter().next())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &[u8] = br#"<feed xmlns="http://www.w3.org/2005/Atom">
<entry>
  <id>http://arxiv.org/abs/2001.00001v2</id>
  <published>2020-01-01T00:00:00Z</published>
  <title>Kredit Mikro  in  Aceh</title>
  <summary>We study microcredit.</summary>
  <author><name>Siti Aminah</name></author>
  <author><name>Budi Santoso</name></author>
  <link href="http://arxiv.org/pdf/2001.00001v2" rel="related" title="pdf"/>
  <category term="econ.GN"/>
  <arxiv:doi xmlns:arxiv="http://arxiv.org/schemas/atom">10.1000/ABC</arxiv:doi>
  <arxiv:journal_ref xmlns:arxiv="http://arxiv.org/schemas/atom">Jurnal Uji</arxiv:journal_ref>
</entry>
</feed>"#;

    #[test]
    fn parses_atom_entry() {
        let entries = parse_atom(SAMPLE).expect("atom");
        assert_eq!(entries.len(), 1);
        let e = &entries[0];
        assert_eq!(short_id(&e.id_url), "2001.00001");
        assert_eq!(e.title, "Kredit Mikro in Aceh");
        assert_eq!(
            e.authors,
            vec!["Siti Aminah".to_string(), "Budi Santoso".to_string()]
        );
        assert_eq!(
            e.pdf_url.as_deref(),
            Some("http://arxiv.org/pdf/2001.00001v2")
        );
        assert_eq!(e.doi.as_deref(), Some("10.1000/abc"));
        assert_eq!(e.categories, vec!["econ.GN".to_string()]);
        let r = entry_to_record(e, 1).expect("record");
        assert_eq!(r.id_internal, "doi:10.1000/abc");
        assert_eq!(r.year, Some(2020));
        assert_eq!(r.kind, Kind::Preprint);
        assert_eq!(
            r.source_ids.get("arxiv").map(String::as_str),
            Some("2001.00001")
        );
        assert_eq!(r.venue.as_deref(), Some("Jurnal Uji"));
        assert_eq!(r.oa_locations[0].url, "http://arxiv.org/pdf/2001.00001v2");
    }

    #[test]
    fn builds_boolean_search_query() {
        assert_eq!(
            atom_search_query("kredit mikro"),
            "all:kredit AND all:mikro"
        );
        assert_eq!(short_id("https://arxiv.org/abs/2101.12345v1"), "2101.12345");
    }
}
