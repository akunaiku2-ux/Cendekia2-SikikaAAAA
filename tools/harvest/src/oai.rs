//! Parser respons OAI-PMH `ListRecords` (oai_dc) dan pemeriksaan `robots.txt` (F56).

use cendekia_types::{Error, Result};
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Dc {
    pub titles: Vec<String>,
    pub creators: Vec<String>,
    pub dates: Vec<String>,
    pub types: Vec<String>,
    pub identifiers: Vec<String>,
    pub descriptions: Vec<String>,
    pub subjects: Vec<String>,
    pub languages: Vec<String>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct OaiRecord {
    pub identifier: String,
    pub datestamp: String,
    pub deleted: bool,
    pub dc: Dc,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct ListPage {
    pub records: Vec<OaiRecord>,
    pub resumption_token: Option<String>,
}

fn xml_err(e: impl std::fmt::Display) -> Error {
    Error::Invalid(format!("XML OAI tidak valid: {e}"))
}

/// Nama lokal tanpa prefiks namespace (`dc:title` → `title`).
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

/// Mengurai satu halaman. `noRecordsMatch` menghasilkan halaman kosong (bukan galat).
pub fn parse_list_records(xml: &[u8]) -> Result<ListPage> {
    let mut reader = Reader::from_reader(xml);
    reader.config_mut().trim_text(true);
    let mut page = ListPage::default();
    let mut stack: Vec<String> = Vec::new();
    let mut cur: Option<OaiRecord> = None;
    let mut error: Option<String> = None;
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf).map_err(xml_err)? {
            Event::Eof => break,
            Event::Start(e) => {
                let name = local(e.name().as_ref());
                start(&name, &e, &mut cur, &mut error);
                stack.push(name);
            }
            Event::Empty(e) => {
                let name = local(e.name().as_ref());
                start(&name, &e, &mut cur, &mut error);
            }
            Event::End(e) => {
                let name = local(e.name().as_ref());
                stack.pop();
                if name == "record" {
                    if let Some(r) = cur.take() {
                        page.records.push(r);
                    }
                }
            }
            Event::Text(t) => {
                let text = t.unescape().map_err(xml_err)?.into_owned();
                assign(&stack, &text, &mut cur, &mut page);
            }
            Event::CData(c) => {
                let text = String::from_utf8_lossy(&c.into_inner()).into_owned();
                assign(&stack, &text, &mut cur, &mut page);
            }
            _ => {}
        }
        buf.clear();
    }
    if let Some(code) = error {
        if code != "noRecordsMatch" {
            return Err(Error::Network(format!("OAI error {code}")));
        }
    }
    Ok(page)
}

fn start(name: &str, e: &BytesStart<'_>, cur: &mut Option<OaiRecord>, error: &mut Option<String>) {
    match name {
        "record" => *cur = Some(OaiRecord::default()),
        "header" => {
            if let Some(r) = cur.as_mut() {
                r.deleted = attr(e, b"status").as_deref() == Some("deleted");
            }
        }
        "error" => *error = Some(attr(e, b"code").unwrap_or_else(|| "unknown".into())),
        _ => {}
    }
}

fn assign(stack: &[String], text: &str, cur: &mut Option<OaiRecord>, page: &mut ListPage) {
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
    let in_header = stack.iter().any(|s| s == "header");
    let in_metadata = stack.iter().any(|s| s == "metadata");
    if in_header {
        match leaf {
            "identifier" => r.identifier = text.to_string(),
            "datestamp" => r.datestamp = text.to_string(),
            _ => {}
        }
    } else if in_metadata {
        let list = match leaf {
            "title" => &mut r.dc.titles,
            "creator" => &mut r.dc.creators,
            "date" => &mut r.dc.dates,
            "type" => &mut r.dc.types,
            "identifier" => &mut r.dc.identifiers,
            "description" => &mut r.dc.descriptions,
            "subject" => &mut r.dc.subjects,
            "language" => &mut r.dc.languages,
            _ => return,
        };
        list.push(text.to_string());
    }
}

/// Memeriksa `Disallow` untuk grup `*` atau `CendekiaHarvest`. Konservatif: `Allow` diabaikan.
pub fn robots_allows(robots: &str, path: &str) -> bool {
    let mut group_applies = false;
    let mut prev_was_agent = false;
    for raw in robots.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        let value = value.trim();
        if key == "user-agent" {
            if !prev_was_agent {
                group_applies = false;
            }
            if value == "*" || value.eq_ignore_ascii_case("cendekiaharvest") {
                group_applies = true;
            }
            prev_was_agent = true;
            continue;
        }
        prev_was_agent = false;
        if group_applies && key == "disallow" && !value.is_empty() && path.starts_with(value) {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_record_fields_deleted_flag_and_token() {
        let page =
            parse_list_records(include_bytes!("../tests/fixtures/list_page1.xml")).expect("parse");
        assert_eq!(page.resumption_token.as_deref(), Some("TOKEN-ABC-2"));
        assert_eq!(page.records.len(), 2);
        let r = &page.records[0];
        assert_eq!(r.identifier, "oai:repo.example.ac.id:1001");
        assert_eq!(r.datestamp, "2026-11-02");
        assert!(!r.deleted);
        assert_eq!(r.dc.titles, vec!["Analisis Kredit Mikro di Aceh"]);
        assert_eq!(r.dc.subjects, vec!["ekonomi", "keuangan"]);
        assert_eq!(
            r.dc.descriptions,
            vec!["Penelitian tentang kredit mikro & UMKM."]
        );
        assert!(page.records[1].deleted);
    }

    #[test]
    fn no_records_match_is_empty_page() {
        let page =
            parse_list_records(include_bytes!("../tests/fixtures/list_empty.xml")).expect("parse");
        assert!(page.records.is_empty());
        assert!(page.resumption_token.is_none());
    }

    #[test]
    fn robots_respects_wildcard_disallow() {
        let robots = "User-agent: *\nDisallow: /oai\n\nUser-agent: Googlebot\nDisallow: /\n";
        assert!(!robots_allows(robots, "/oai/request"));
        assert!(robots_allows(robots, "/repository/item/1"));
        assert!(robots_allows("", "/oai"));
    }
}
