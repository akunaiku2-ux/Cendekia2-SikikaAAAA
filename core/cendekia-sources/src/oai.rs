//! Parser OAI-PMH generik (dokumen 5.5): Identify, ListSets, ListRecords, GetRecord,
//! `resumptionToken`, `from`, `set`, `oai_dc`. Dipakai EPrints (`/cgi/oai2`), DSpace
//! (`/oai/request`), dan OJS (`/index.php/<jurnal>/oai`). Parser ini juga dipakai panen
//! massal Agen 1 — jangan diduplikasi di crate lain.

use crate::util::{year_of_date, TTL_METADATA};
use crate::{Ctx, Provider};
use async_trait::async_trait;
use cendekia_types::{
    AuthorMeta, Error, Ident, IdentKind, Kind, OaLocation, Provenance, Query, Record, Result, Sort,
};
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use std::collections::BTreeMap;

/// Satu rekaman OAI-PMH `oai_dc` (subset Dublin Core yang lazim).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct OaiRecord {
    pub identifier: String,
    pub datestamp: String,
    pub deleted: bool,
    pub set_specs: Vec<String>,
    pub titles: Vec<String>,
    pub creators: Vec<String>,
    pub dates: Vec<String>,
    pub types: Vec<String>,
    pub identifiers: Vec<String>,
    pub descriptions: Vec<String>,
    pub subjects: Vec<String>,
    pub languages: Vec<String>,
    pub publishers: Vec<String>,
    pub contributors: Vec<String>,
    pub rights: Vec<String>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct OaiPage {
    pub records: Vec<OaiRecord>,
    pub resumption_token: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct OaiIdentify {
    pub repository_name: Option<String>,
    pub base_url: Option<String>,
    pub protocol_version: Option<String>,
    pub earliest_datestamp: Option<String>,
    pub deleted_record_policy: Option<String>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct OaiSet {
    pub spec: String,
    pub name: String,
}

fn xml_err(e: impl std::fmt::Display) -> Error {
    Error::Invalid(format!("XML OAI tidak valid: {e}"))
}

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

fn take_text(stack: &[String], text: &str) {
    let _ = (stack, text);
}

/// Mengurai respons `ListRecords` / `ListIdentifiers` / `GetRecord`.
pub fn parse_records(xml: &[u8]) -> Result<OaiPage> {
    let mut reader = Reader::from_reader(xml);
    reader.config_mut().trim_text(true);
    let mut page = OaiPage::default();
    let mut stack: Vec<String> = Vec::new();
    let mut cur: Option<OaiRecord> = None;
    let mut in_metadata = false;
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf).map_err(xml_err)? {
            Event::Eof => break,
            Event::Start(e) => {
                let name = local(e.name().as_ref());
                match name.as_str() {
                    "record" => {
                        cur = Some(OaiRecord::default());
                        in_metadata = false;
                    }
                    "metadata" => in_metadata = true,
                    "header" => {
                        if let Some(r) = cur.as_mut() {
                            r.deleted = attr(&e, b"status").as_deref() == Some("deleted");
                        }
                    }
                    "error" => {
                        page.error = Some(attr(&e, b"code").unwrap_or_else(|| "unknown".into()));
                    }
                    "setSpec" => {
                        if let Some(r) = cur.as_mut() {
                            if !in_metadata {
                                if let Some(spec) = attr(&e, b"setSpec") {
                                    r.set_specs.push(spec);
                                }
                            }
                        }
                    }
                    _ => {}
                }
                stack.push(name);
            }
            Event::Empty(e) => {
                let name = local(e.name().as_ref());
                match name.as_str() {
                    "record" => page.records.push(OaiRecord::default()),
                    "header" => {
                        if let Some(r) = cur.as_mut() {
                            r.deleted = attr(&e, b"status").as_deref() == Some("deleted");
                        }
                    }
                    "error" => {
                        page.error = Some(attr(&e, b"code").unwrap_or_else(|| "unknown".into()));
                    }
                    "setSpec" => {
                        if let Some(r) = cur.as_mut() {
                            if !in_metadata {
                                if let Some(spec) = attr(&e, b"setSpec") {
                                    r.set_specs.push(spec);
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            Event::End(e) => {
                let name = local(e.name().as_ref());
                if name == "metadata" {
                    in_metadata = false;
                }
                if name == "record" {
                    if let Some(r) = cur.take() {
                        page.records.push(r);
                    }
                }
                stack.pop();
            }
            Event::Text(t) => {
                let text = t.unescape().map_err(xml_err)?.into_owned();
                assign(&stack, &text, in_metadata, &mut cur, &mut page);
            }
            Event::CData(c) => {
                let text = String::from_utf8_lossy(&c.into_inner()).into_owned();
                assign(&stack, &text, in_metadata, &mut cur, &mut page);
            }
            _ => {}
        }
        buf.clear();
    }
    if let Some(code) = page.error.clone() {
        if code != "noRecordsMatch" {
            return Err(Error::Network(format!("OAI error {code}")));
        }
        page.records.clear();
    }
    Ok(page)
}

fn assign(
    stack: &[String],
    text: &str,
    in_metadata: bool,
    cur: &mut Option<OaiRecord>,
    page: &mut OaiPage,
) {
    take_text(stack, text);
    let Some(leaf) = stack.last().map(String::as_str) else {
        return;
    };
    if leaf == "resumptionToken" {
        let t = text.trim();
        if !t.is_empty() {
            page.resumption_token = Some(t.to_string());
        }
        return;
    }
    let Some(r) = cur.as_mut() else {
        return;
    };
    let text = text.trim();
    if text.is_empty() {
        return;
    }
    if in_metadata {
        match leaf {
            "title" => r.titles.push(text.to_string()),
            "creator" => r.creators.push(text.to_string()),
            "date" => r.dates.push(text.to_string()),
            "type" => r.types.push(text.to_string()),
            "identifier" => r.identifiers.push(text.to_string()),
            "description" => r.descriptions.push(text.to_string()),
            "subject" => r.subjects.push(text.to_string()),
            "language" => r.languages.push(text.to_string()),
            "publisher" => r.publishers.push(text.to_string()),
            "contributor" => r.contributors.push(text.to_string()),
            "rights" => r.rights.push(text.to_string()),
            _ => {}
        }
    } else {
        match leaf {
            "identifier" => {
                if r.identifier.is_empty() {
                    r.identifier = text.to_string();
                }
            }
            "datestamp" => {
                if r.datestamp.is_empty() {
                    r.datestamp = text.to_string();
                }
            }
            _ => {}
        }
    }
}

/// Mengurai respons `Identify`.
pub fn parse_identify(xml: &[u8]) -> Result<OaiIdentify> {
    let mut reader = Reader::from_reader(xml);
    reader.config_mut().trim_text(true);
    let mut out = OaiIdentify::default();
    let mut stack: Vec<String> = Vec::new();
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf).map_err(xml_err)? {
            Event::Eof => break,
            Event::Start(e) => stack.push(local(e.name().as_ref())),
            Event::End(_) => {
                stack.pop();
            }
            Event::Text(t) => {
                let text = t.unescape().map_err(xml_err)?.into_owned();
                let text = text.trim();
                if text.is_empty() {
                    continue;
                }
                match stack.last().map(String::as_str) {
                    Some("repositoryName") => out.repository_name = Some(text.to_string()),
                    Some("baseURL") => out.base_url = Some(text.to_string()),
                    Some("protocolVersion") => out.protocol_version = Some(text.to_string()),
                    Some("earliestDatestamp") => out.earliest_datestamp = Some(text.to_string()),
                    Some("deletedRecord") => out.deleted_record_policy = Some(text.to_string()),
                    _ => {}
                }
            }
            _ => {}
        }
        buf.clear();
    }
    Ok(out)
}

/// Mengurai respons `ListSets`.
pub fn parse_sets(xml: &[u8]) -> Result<Vec<OaiSet>> {
    let mut reader = Reader::from_reader(xml);
    reader.config_mut().trim_text(true);
    let mut sets: Vec<OaiSet> = Vec::new();
    let mut cur: Option<OaiSet> = None;
    let mut stack: Vec<String> = Vec::new();
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf).map_err(xml_err)? {
            Event::Eof => break,
            Event::Start(e) => {
                let name = local(e.name().as_ref());
                if name == "set" {
                    cur = Some(OaiSet::default());
                }
                stack.push(name);
            }
            Event::End(e) => {
                if local(e.name().as_ref()) == "set" {
                    if let Some(s) = cur.take() {
                        if !s.spec.is_empty() {
                            sets.push(s);
                        }
                    }
                }
                stack.pop();
            }
            Event::Text(t) => {
                let text = t.unescape().map_err(xml_err)?.into_owned();
                let text = text.trim();
                if let Some(s) = cur.as_mut() {
                    match stack.last().map(String::as_str) {
                        Some("setSpec") => {
                            if s.spec.is_empty() {
                                s.spec = text.to_string();
                            }
                        }
                        Some("setName") => s.name = text.to_string(),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
        buf.clear();
    }
    Ok(sets)
}

/// Varian Jenis dari `dc:type`. Thesis/Disertasi/Skripsi → `Thesis`; `info:eu-repo/semantics/article` → Article.
pub fn kind_from_dc(types: &[String], sets: &[String]) -> Kind {
    let all = format!(
        "{} {}",
        types.join(" ").to_ascii_lowercase(),
        sets.join(" ").to_ascii_lowercase()
    );
    if all.contains("tesis")
        || all.contains("thesis")
        || all.contains("disertasi")
        || all.contains("dissertation")
        || all.contains("skripsi")
        || all.contains("bachelor")
        || all.contains("master")
        || all.contains("doctoral")
        || all.contains("doctor")
    {
        Kind::Thesis
    } else if all.contains("article") || all.contains("artikel") || all.contains("journal") {
        Kind::Article
    } else if all.contains("book") || all.contains("buku") {
        Kind::Book
    } else if all.contains("dataset") || all.contains("data") {
        Kind::Dataset
    } else if all.contains("preprint") {
        Kind::Preprint
    } else {
        Kind::Other
    }
}

/// Mengubah satu `OaiRecord` menjadi `Record`. `repo_id` menjadi `source_ids["oai:<repo>"]`.
/// Bila `identifier` berupa URL, ia dipakai sebagai tautan utama; DOI diambil dari
/// `dc:identifier` yang memuat `10.` atau `doi.org`.
pub fn to_record(
    rec: &OaiRecord,
    repo_id: &str,
    repo_url: &str,
    fetched_at: i64,
) -> Option<Record> {
    let title = rec
        .titles
        .first()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())?;
    let authors: Vec<AuthorMeta> = rec
        .creators
        .iter()
        .map(|name| AuthorMeta {
            name: name.trim().to_string(),
            ..Default::default()
        })
        .filter(|a| !a.name.is_empty())
        .collect();
    let year = rec.dates.iter().find_map(|d| year_of_date(d));
    let mut urls: Vec<String> = Vec::new();
    let mut doi: Option<String> = None;
    let mut isbn: Vec<String> = Vec::new();
    for ident in &rec.identifiers {
        let t = ident.trim();
        if t.starts_with("http://") || t.starts_with("https://") {
            if let Some(d) = crate::util::doi_from_url(t) {
                doi = Some(d.clone());
                urls.push(format!("https://doi.org/{d}"));
            } else if !urls.iter().any(|u| u == t) {
                urls.push(t.to_string());
            }
        } else if let Some(d) = t.strip_prefix("doi:") {
            let d = crate::util::norm_doi(d);
            doi = Some(d.clone());
            urls.push(format!("https://doi.org/{d}"));
        } else if t.to_ascii_lowercase().starts_with("10.") && t.contains('/') {
            let d = crate::util::norm_doi(t);
            doi = Some(d.clone());
            urls.push(format!("https://doi.org/{d}"));
        } else if looks_like_isbn(t) && !isbn.contains(&t.to_string()) {
            isbn.push(t.to_string());
        }
    }
    if urls.is_empty() {
        let fallback = if rec.identifier.starts_with("http") {
            rec.identifier.clone()
        } else {
            repo_url.trim_end_matches('/').to_string()
        };
        urls.push(fallback);
    }
    let url = urls[0].clone();
    let kind = kind_from_dc(&rec.types, &rec.set_specs);
    let id = format!("oai:{repo_id}:{}", rec.identifier);
    let mut source_ids = BTreeMap::new();
    source_ids.insert("oai".to_string(), rec.identifier.clone());
    let license = rec
        .rights
        .iter()
        .find(|r| r.to_ascii_lowercase().contains("creativecommons") || r.contains("CC "));
    let abstract_text = rec
        .descriptions
        .iter()
        .find(|d| !d.starts_with("http"))
        .cloned();
    Some(Record {
        id_internal: id.clone(),
        kind,
        title: title.clone(),
        authors,
        year,
        doi,
        isbn,
        urls,
        r#abstract: abstract_text,
        lang: rec.languages.first().cloned(),
        subjects: rec.subjects.clone(),
        oa_status: Some("green".into()),
        oa_locations: vec![OaLocation {
            url: url.clone(),
            version: Some("submitted".into()),
            license: license.cloned(),
            host: Some(repo_id.to_string()),
        }],
        license: license.cloned(),
        source_ids,
        fetched_at,
        provenance: vec![
            Provenance {
                field: "title".into(),
                source: format!("oai:{repo_id}"),
                fetched_at,
            },
            Provenance {
                field: "authors".into(),
                source: format!("oai:{repo_id}"),
                fetched_at,
            },
        ],
        ..Default::default()
    })
}

fn looks_like_isbn(t: &str) -> bool {
    let digits: String = t.chars().filter(|c| c.is_ascii_digit()).collect();
    let clean: String = t
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == 'X' || *c == 'x' || *c == '-')
        .collect();
    clean.len() == t.len() && (digits.len() == 10 || digits.len() == 13) && t.contains('-')
}

/// Membangun URL endpoint OAI-PMH dari URL dasar repositori dan perangkat lunak
/// (`eprints` → `/cgi/oai2`, `dspace` → `/oai/request`, `ojs` → `/index.php/<jurnal>/oai`).
pub fn default_endpoint(base_url: &str, software: &str, ojs_journal: Option<&str>) -> String {
    let base = base_url.trim_end_matches('/');
    match software.to_ascii_lowercase().as_str() {
        "eprints" => format!("{base}/cgi/oai2"),
        "dspace" => format!("{base}/oai/request"),
        "ojs" => match ojs_journal {
            Some(j) => format!("{base}/index.php/{j}/oai"),
            None => format!("{base}/index.php/oai"),
        },
        _ => format!("{base}/oai/request"),
    }
}

/// URL request OAI-PMH. `verb` salah satu dari Identify/ListSets/ListRecords/GetRecord.
pub fn request_url(endpoint: &str, params: &[(&str, &str)]) -> String {
    crate::util::qs(endpoint, params)
}

/// Mengambil satu halaman `ListRecords` (dengan `from`, `set`, `resumptionToken`).
pub async fn list_records(
    ctx: &Ctx,
    endpoint: &str,
    metadata_prefix: &str,
    from: Option<&str>,
    set: Option<&str>,
    resumption_token: Option<&str>,
) -> Result<OaiPage> {
    let mut params: Vec<(&str, &str)> = vec![("verb", "ListRecords")];
    if let Some(token) = resumption_token {
        params.push(("resumptionToken", token));
    } else {
        params.push(("metadataPrefix", metadata_prefix));
        if let Some(f) = from {
            params.push(("from", f));
        }
        if let Some(s) = set {
            params.push(("set", s));
        }
    }
    let url = request_url(endpoint, &params);
    let xml = crate::util::get_text(ctx, &url, TTL_METADATA, &[]).await?;
    parse_records(xml.as_bytes())
}

/// Mengambil satu rekaman `GetRecord`.
pub async fn get_record(
    ctx: &Ctx,
    endpoint: &str,
    metadata_prefix: &str,
    identifier: &str,
) -> Result<Option<OaiRecord>> {
    let url = request_url(
        endpoint,
        &[
            ("verb", "GetRecord"),
            ("metadataPrefix", metadata_prefix),
            ("identifier", identifier),
        ],
    );
    let xml = crate::util::get_text(ctx, &url, TTL_METADATA, &[]).await?;
    let page = parse_records(xml.as_bytes())?;
    Ok(page.records.into_iter().next())
}

/// Mengambil `Identify`.
pub async fn identify(ctx: &Ctx, endpoint: &str) -> Result<OaiIdentify> {
    let url = request_url(endpoint, &[("verb", "Identify")]);
    let xml = crate::util::get_text(ctx, &url, TTL_METADATA, &[]).await?;
    parse_identify(xml.as_bytes())
}

/// Mengambil `ListSets`.
pub async fn list_sets(ctx: &Ctx, endpoint: &str) -> Result<Vec<OaiSet>> {
    let url = request_url(endpoint, &[("verb", "ListSets")]);
    let xml = crate::util::get_text(ctx, &url, TTL_METADATA, &[]).await?;
    parse_sets(xml.as_bytes())
}

/// Penyedia OAI-PMH generik untuk satu repositori (dipakai F04 mode 1 dan F05).
pub struct OaiProvider {
    pub id: &'static str,
    pub repo_id: String,
    pub repo_name: String,
    pub endpoint: String,
    pub repo_url: String,
    pub kinds: &'static [Kind],
}

impl OaiProvider {
    pub fn new(
        id: &'static str,
        repo_id: &str,
        repo_name: &str,
        base_url: &str,
        software: &str,
        kinds: &'static [Kind],
    ) -> Self {
        Self {
            id,
            repo_id: repo_id.to_string(),
            repo_name: repo_name.to_string(),
            endpoint: default_endpoint(base_url, software, None),
            repo_url: base_url.to_string(),
            kinds,
        }
    }
}

#[async_trait]
impl Provider for OaiProvider {
    fn id(&self) -> &'static str {
        self.id
    }
    fn kinds(&self) -> &'static [Kind] {
        self.kinds
    }
    fn capabilities(&self) -> crate::Caps {
        crate::Caps {
            search: true,
            lookup_by_id: true,
            citations: false,
            oa_locations: true,
            requires_key: false,
        }
    }

    async fn search(&self, q: &Query, ctx: &Ctx) -> Result<Vec<Record>> {
        // OAI-PMH tidak punya pencarian kata kunci: ambil halaman `ListRecords` (dibatasi) lalu
        // saring secara lokal pada judul/abstrak/subjek. Lambat tetapi selalu mutakhir.
        let limit = q.page_size.clamp(1, 50) as usize;
        let page = list_records(ctx, &self.endpoint, "oai_dc", None, None, None).await?;
        let terms: Vec<String> = q
            .text
            .to_ascii_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|t| t.len() >= 3)
            .map(str::to_string)
            .collect();
        let fetched_at = cendekia_net::now_unix();
        let mut out: Vec<Record> = Vec::new();
        for r in &page.records {
            if r.deleted {
                continue;
            }
            let Some(rec) = to_record(r, &self.repo_id, &self.repo_url, fetched_at) else {
                continue;
            };
            if !q.kinds.is_empty() && !q.kinds.contains(&rec.kind) {
                continue;
            }
            if let (Some(yf), Some(y)) = (q.year_from, rec.year) {
                if y < yf {
                    continue;
                }
            }
            if let (Some(yt), Some(y)) = (q.year_to, rec.year) {
                if y > yt {
                    continue;
                }
            }
            if !terms.is_empty() {
                let hay = format!(
                    "{} {} {}",
                    rec.title.to_ascii_lowercase(),
                    rec.r#abstract
                        .clone()
                        .unwrap_or_default()
                        .to_ascii_lowercase(),
                    rec.subjects.join(" ").to_ascii_lowercase()
                );
                let matched = terms.iter().filter(|t| hay.contains(t.as_str())).count();
                if matched == 0 {
                    continue;
                }
            }
            out.push(rec);
            if out.len() >= limit {
                break;
            }
        }
        let _ = (q.lang.as_ref(), q.oa_only, q.sort == Sort::Newest);
        Ok(out)
    }

    async fn lookup(&self, ident: &Ident, ctx: &Ctx) -> Result<Option<Record>> {
        if ident.kind != IdentKind::Internal && ident.kind != IdentKind::Url {
            return Ok(None);
        }
        // Identifier OAI langsung (mis. `oai:repo:123`) atau URL halaman repositori.
        let oai_id = ident.value.trim();
        if oai_id.starts_with("oai:") {
            let rec = get_record(ctx, &self.endpoint, "oai_dc", oai_id).await?;
            return Ok(rec.and_then(|r| {
                to_record(&r, &self.repo_id, &self.repo_url, cendekia_net::now_unix())
            }));
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_list_records_with_token_and_deleted() {
        let xml = br#"<?xml version="1.0"?>
<OAI-PMH xmlns="http://www.openarchives.org/OAI/2.0/">
  <responseDate>2026-01-01T00:00:00Z</responseDate>
  <request verb="ListRecords">https://repo.example/oai/request</request>
  <ListRecords>
    <record>
      <header>
        <identifier>oai:repo.example:1001</identifier>
        <datestamp>2025-11-02</datestamp>
        <setSpec>thesis</setSpec>
      </header>
      <metadata>
        <oai_dc:dc xmlns:oai_dc="http://www.openarchives.org/OAI/2.0/oai_dc/">
          <dc:title>Analisis Kredit Mikro di Aceh</dc:title>
          <dc:creator>Siti Aminah</dc:creator>
          <dc:date>2021-05-03</dc:date>
          <dc:type>info:eu-repo/semantics/masterThesis</dc:type>
          <dc:identifier>https://repo.example/items/1001</dc:identifier>
          <dc:identifier>doi:10.1234/abc.EF</dc:identifier>
          <dc:description>Penelitian tentang kredit mikro.</dc:description>
          <dc:subject>ekonomi</dc:subject>
          <dc:subject>keuangan</dc:language>
          <dc:language>id</dc:language>
        </oai_dc:dc>
      </metadata>
    </record>
    <record>
      <header status="deleted">
        <identifier>oai:repo.example:1002</identifier>
        <datestamp>2025-11-03</datestamp>
      </header>
    </record>
    <resumptionToken>TOKEN-NEXT</resumptionToken>
  </ListRecords>
</OAI-PMH>"#;
        let page = parse_records(xml).expect("parse");
        assert_eq!(page.records.len(), 2);
        assert_eq!(page.resumption_token.as_deref(), Some("TOKEN-NEXT"));
        assert!(!page.records[0].deleted);
        assert!(page.records[1].deleted);
        let r = &page.records[0];
        assert_eq!(r.identifier, "oai:repo.example:1001");
        assert_eq!(r.set_specs, vec!["thesis".to_string()]);
        assert_eq!(r.titles, vec!["Analisis Kredit Mikro di Aceh".to_string()]);
        assert_eq!(
            r.types,
            vec!["info:eu-repo/semantics/masterThesis".to_string()]
        );
        let rec = to_record(r, "repo-a", "https://repo.example", 7).expect("record");
        assert_eq!(rec.kind, Kind::Thesis);
        assert_eq!(rec.year, Some(2021));
        assert_eq!(rec.doi.as_deref(), Some("10.1234/abc.ef"));
        assert_eq!(rec.id_internal, "oai:repo-a:oai:repo.example:1001");
        assert_eq!(rec.authors[0].name, "Siti Aminah");
    }

    #[test]
    fn records_without_title_are_dropped() {
        let r = OaiRecord {
            identifier: "oai:x:1".into(),
            ..Default::default()
        };
        assert!(to_record(&r, "x", "https://x.test", 0).is_none());
    }

    #[test]
    fn identifies_endpoint_shape_per_software() {
        assert_eq!(
            default_endpoint("https://repo.ac.id/", "eprints", None),
            "https://repo.ac.id/cgi/oai2"
        );
        assert_eq!(
            default_endpoint("https://repo.ac.id", "dspace", None),
            "https://repo.ac.id/oai/request"
        );
        assert_eq!(
            default_endpoint("https://jurnal.ac.id", "ojs", Some("sains")),
            "https://jurnal.ac.id/index.php/sains/oai"
        );
    }

    #[test]
    fn parses_identify_and_sets() {
        let xml = br#"<OAI-PMH><Identify><repositoryName>Repo Uji</repositoryName>
        <baseURL>https://repo.test/oai/request</baseURL><protocolVersion>2.0</protocolVersion>
        <earliestDatestamp>2010-01-01</earliestDatestamp><deletedRecord>no</deletedRecord>
        </Identify></OAI-PMH>"#;
        let id = parse_identify(xml).expect("identify");
        assert_eq!(id.repository_name.as_deref(), Some("Repo Uji"));
        assert_eq!(id.protocol_version.as_deref(), Some("2.0"));
        let sets_xml = br#"<OAI-PMH><ListSets><set><setSpec>01</setSpec>
        <setName>Tesis</setName></set></ListSets></OAI-PMH>"#;
        let sets = parse_sets(sets_xml).expect("sets");
        assert_eq!(sets.len(), 1);
        assert_eq!(sets[0].spec, "01");
        assert_eq!(sets[0].name, "Tesis");
    }

    #[test]
    fn oai_error_other_than_no_records_match_is_error() {
        let xml = br#"<OAI-PMH><error code="badVerb">x</error></OAI-PMH>"#;
        assert!(parse_records(xml).is_err());
        let ok = br#"<OAI-PMH><error code="noRecordsMatch">none</error></OAI-PMH>"#;
        assert!(parse_records(ok).expect("no records").records.is_empty());
    }
}
