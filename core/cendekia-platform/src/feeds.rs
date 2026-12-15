//! Umpan peluang (F44): parser RSS 2.0 dan Atom, ekstraksi tenggat sederhana, dan penyimpanan
//! di `plat_opportunity_feeds` / `plat_opportunities`. Pengambilan lewat `HttpClient` (TTL nol).

use cendekia_net::{GetOptions, HttpClient};
use cendekia_store::Store;
use cendekia_types::{Error, Result};
use quick_xml::events::Event;
use quick_xml::Reader;
use rusqlite::{params, OptionalExtension};
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FeedItem {
    pub title: String,
    pub link: String,
    pub published: Option<String>,
    pub summary: String,
    /// Tanggal tenggat dalam format `YYYY-MM-DD` bila ditemukan di judul atau ringkasan.
    pub deadline: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Title,
    Link,
    Published,
    Summary,
}

fn field_for(tag: &[u8]) -> Option<Field> {
    match tag {
        b"title" => Some(Field::Title),
        b"link" => Some(Field::Link),
        b"pubDate" | b"published" | b"updated" => Some(Field::Published),
        b"description" | b"summary" => Some(Field::Summary),
        _ => None,
    }
}

fn xml_err(e: impl std::fmt::Display) -> Error {
    Error::Invalid(format!("XML tidak valid: {e}"))
}

/// Mengurai RSS 2.0 (`<item>`) dan Atom (`<entry>`). Entri tanpa judul atau tautan dilewati.
pub fn parse_feed(xml: &[u8]) -> Result<Vec<FeedItem>> {
    let mut reader = Reader::from_reader(xml);
    reader.config_mut().trim_text(true);
    let mut items = Vec::new();
    let mut cur: Option<FeedItem> = None;
    let mut field: Option<(Field, Vec<u8>)> = None;
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf).map_err(xml_err)? {
            Event::Eof => break,
            Event::Start(e) => {
                let name = e.name().as_ref().to_vec();
                if name == b"item" || name == b"entry" {
                    cur = Some(FeedItem::default());
                } else if cur.is_some() {
                    if name == b"link" {
                        if let Some(item) = cur.as_mut() {
                            take_href(&e, item);
                        }
                        field = Some((Field::Link, name));
                    } else if let Some(f) = field_for(&name) {
                        field = Some((f, name));
                    }
                }
            }
            Event::Empty(e) => {
                if let (Some(item), true) = (cur.as_mut(), e.name().as_ref() == b"link") {
                    take_href(&e, item);
                }
            }
            Event::Text(t) => {
                if let (Some(item), Some((f, _))) = (cur.as_mut(), field.as_ref()) {
                    let text = t.unescape().map_err(xml_err)?;
                    append(item, *f, &text);
                }
            }
            Event::CData(c) => {
                if let (Some(item), Some((f, _))) = (cur.as_mut(), field.as_ref()) {
                    let text = String::from_utf8_lossy(&c.into_inner()).into_owned();
                    append(item, *f, &text);
                }
            }
            Event::End(e) => {
                let name = e.name().as_ref().to_vec();
                if name == b"item" || name == b"entry" {
                    if let Some(mut item) = cur.take() {
                        if !item.title.is_empty() && !item.link.is_empty() {
                            item.deadline =
                                find_deadline(&format!("{} {}", item.title, item.summary));
                            items.push(item);
                        }
                    }
                } else if field.as_ref().is_some_and(|(_, n)| *n == name) {
                    field = None;
                }
            }
            _ => {}
        }
        buf.clear();
    }
    Ok(items)
}

fn take_href(e: &quick_xml::events::BytesStart<'_>, item: &mut FeedItem) {
    if item.link.is_empty() {
        for attr in e.attributes().flatten() {
            if attr.key.as_ref() == b"href" {
                if let Ok(v) = attr.unescape_value() {
                    item.link = v.into_owned();
                }
            }
        }
    }
}

fn append(item: &mut FeedItem, f: Field, text: &str) {
    let target = match f {
        Field::Title => &mut item.title,
        Field::Link => &mut item.link,
        Field::Published => item.published.get_or_insert_with(String::new),
        Field::Summary => &mut item.summary,
    };
    if !target.is_empty() {
        target.push(' ');
    }
    target.push_str(text.trim());
}

const MONTHS: &[(&str, u32)] = &[
    ("january", 1),
    ("februari", 2),
    ("february", 2),
    ("maret", 3),
    ("march", 3),
    ("april", 4),
    ("mei", 5),
    ("may", 5),
    ("juni", 6),
    ("june", 6),
    ("juli", 7),
    ("july", 7),
    ("agustus", 8),
    ("august", 8),
    ("september", 9),
    ("oktober", 10),
    ("october", 10),
    ("november", 11),
    ("desember", 12),
    ("december", 12),
    ("januari", 1),
];

/// Mencari tanggal sesudah kata kunci tenggat (`deadline`, `batas`, `closing`, `tenggat`, `due`).
/// Mengenali `YYYY-MM-DD` dan `D Bulan YYYY` (Indonesia/Inggris). Tanpa kata kunci, hasilnya `None`.
pub fn find_deadline(text: &str) -> Option<String> {
    let lower = text.to_lowercase();
    let keys = ["deadline", "batas", "closing", "tenggat", "due"];
    let start = keys.iter().filter_map(|k| lower.find(k)).min()?;
    let window: String = lower[start..].chars().take(80).collect();
    let tokens: Vec<&str> = window
        .split(|c: char| !c.is_alphanumeric() && c != '-')
        .filter(|t| !t.is_empty())
        .collect();
    for (i, tok) in tokens.iter().enumerate() {
        if let Some(d) = parse_iso(tok) {
            return Some(d);
        }
        if let (Ok(day), Some(month), Some(year)) = (
            tok.parse::<u32>(),
            tokens
                .get(i + 1)
                .and_then(|m| MONTHS.iter().find(|(n, _)| n == m)),
            tokens.get(i + 2).and_then(|y| y.parse::<u32>().ok()),
        ) {
            if (1..=31).contains(&day) && (1900..=2999).contains(&year) {
                return Some(format!("{year:04}-{:02}-{day:02}", month.1));
            }
        }
    }
    None
}

fn parse_iso(tok: &str) -> Option<String> {
    let parts: Vec<&str> = tok.split('-').collect();
    if parts.len() != 3 || parts[0].len() != 4 {
        return None;
    }
    let (y, m, d) = (
        parts[0].parse::<u32>().ok()?,
        parts[1].parse::<u32>().ok()?,
        parts[2].parse::<u32>().ok()?,
    );
    ((1..=12).contains(&m) && (1..=31).contains(&d)).then(|| format!("{y:04}-{m:02}-{d:02}"))
}

/// Penyimpanan umpan peluang. Hanya HTTPS dan hanya URL yang ditambahkan pengguna.
pub struct OpportunityFeeds {
    store: Arc<Store>,
}

impl OpportunityFeeds {
    pub fn new(store: Arc<Store>) -> Self {
        Self { store }
    }

    pub fn add_feed(&self, url: &str, title: &str) -> Result<()> {
        if !url.starts_with("https://") {
            return Err(Error::Invalid("umpan harus memakai HTTPS".into()));
        }
        let now = cendekia_net::now_unix();
        self.store.with_conn(|c| {
            c.execute(
                "INSERT OR IGNORE INTO plat_opportunity_feeds (url, title, enabled, added_at)
                 VALUES (?1, ?2, 1, ?3)",
                params![url, title, now],
            )
        })?;
        Ok(())
    }

    pub fn remove_feed(&self, url: &str) -> Result<()> {
        self.store.with_conn(|c| {
            c.execute("DELETE FROM plat_opportunities WHERE feed_url = ?1", [url])?;
            c.execute("DELETE FROM plat_opportunity_feeds WHERE url = ?1", [url])
        })?;
        Ok(())
    }

    pub fn feed_urls(&self) -> Result<Vec<String>> {
        self.store.with_conn(|c| {
            let mut stmt = c.prepare(
                "SELECT url FROM plat_opportunity_feeds WHERE enabled = 1 ORDER BY added_at, url",
            )?;
            let rows: rusqlite::Result<Vec<String>> =
                stmt.query_map([], |r| r.get::<_, String>(0))?.collect();
            rows
        })
    }

    /// Mengambil satu umpan dan menyimpan itemnya. Mengembalikan jumlah item yang diproses.
    pub async fn refresh(&self, http: &HttpClient, url: &str) -> Result<usize> {
        let resp = http.get(url, GetOptions::default()).await?;
        if resp.status != 200 {
            return Err(Error::Network(format!("HTTP {}", resp.status)));
        }
        let items = parse_feed(&resp.body)?;
        let now = cendekia_net::now_unix();
        self.store.with_conn(|c| {
            for it in &items {
                c.execute(
                    "INSERT INTO plat_opportunities
                     (feed_url, item_url, title, deadline, published, fetched_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                     ON CONFLICT(feed_url, item_url) DO UPDATE SET
                       title = excluded.title, deadline = excluded.deadline,
                       published = excluded.published, fetched_at = excluded.fetched_at",
                    params![url, it.link, it.title, it.deadline, it.published, now],
                )?;
            }
            Ok(())
        })?;
        Ok(items.len())
    }

    /// Daftar peluang, diurutkan tenggat terdekat (tanpa tenggat di akhir). `keyword` opsional.
    pub fn list(&self, keyword: Option<&str>) -> Result<Vec<(String, String, Option<String>)>> {
        let pattern = format!("%{}%", keyword.unwrap_or("").to_lowercase());
        self.store.with_conn(|c| {
            let mut stmt = c.prepare(
                "SELECT title, item_url, deadline FROM plat_opportunities
                 WHERE missed = 0 AND lower(title) LIKE ?1
                 ORDER BY deadline IS NULL, deadline, title",
            )?;
            let rows: rusqlite::Result<Vec<_>> = stmt
                .query_map([pattern], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, Option<String>>(2)?,
                    ))
                })?
                .collect();
            rows
        })
    }

    /// URL peluang yang sedang diikuti.
    pub fn followed(&self) -> Result<Vec<String>> {
        self.store.with_conn(|c| {
            let mut stmt =
                c.prepare("SELECT item_url FROM plat_opportunities WHERE followed = 1")?;
            let rows: rusqlite::Result<Vec<String>> =
                stmt.query_map([], |r| r.get::<_, String>(0))?.collect();
            rows
        })
    }

    pub fn set_followed(&self, item_url: &str, followed: bool) -> Result<()> {
        self.store.with_conn(|c| {
            c.execute(
                "UPDATE plat_opportunities SET followed = ?1 WHERE item_url = ?2",
                params![followed as i64, item_url],
            )
        })?;
        Ok(())
    }

    /// Menandai peluang yang tenggatnya sudah lewat sebagai terlewat (sekali per pemanggilan).
    pub fn mark_expired(&self, today_iso: &str) -> Result<usize> {
        self.store.with_conn(|c| {
            let n = c.execute(
                "UPDATE plat_opportunities SET missed = 1
                 WHERE missed = 0 AND deadline IS NOT NULL AND deadline < ?1",
                [today_iso],
            )?;
            Ok(n)
        })
    }

    pub fn is_known(&self, feed_url: &str) -> Result<bool> {
        self.store.with_conn(|c| {
            c.query_row(
                "SELECT 1 FROM plat_opportunity_feeds WHERE url = ?1",
                [feed_url],
                |_| Ok(()),
            )
            .optional()
            .map(|o| o.is_some())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cendekia_store::MIGRATIONS;

    #[test]
    fn parses_rss_items_and_deadlines() {
        let items = parse_feed(include_bytes!("../tests/fixtures/rss_sample.xml")).expect("rss");
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].link, "https://example.org/cfp/2027");
        assert_eq!(items[0].deadline.as_deref(), Some("2027-03-15"));
        assert_eq!(items[1].deadline.as_deref(), Some("2027-02-10"));
        assert!(items[0].published.is_some());
    }

    #[test]
    fn parses_atom_entries_and_skips_self_link() {
        let items = parse_feed(include_bytes!("../tests/fixtures/atom_sample.xml")).expect("atom");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].link, "https://example.org/lomba");
        assert_eq!(items[0].deadline.as_deref(), Some("2027-06-30"));
    }

    #[test]
    fn deadline_requires_keyword() {
        assert_eq!(find_deadline("Terbit 2027-01-01 saja"), None);
        assert_eq!(
            find_deadline("Due: 5 January 2027").as_deref(),
            Some("2027-01-05")
        );
    }

    #[test]
    fn only_https_feeds_are_accepted_and_expiry_marks_items() {
        let store = Arc::new(Store::open_in_memory(MIGRATIONS).expect("store"));
        let feeds = OpportunityFeeds::new(store.clone());
        assert!(feeds.add_feed("http://example.org/a.xml", "a").is_err());
        feeds
            .add_feed("https://example.org/a.xml", "a")
            .expect("add");
        assert!(feeds.is_known("https://example.org/a.xml").expect("known"));
        store
            .with_conn(|c| {
                c.execute(
                    "INSERT INTO plat_opportunities (feed_url, item_url, title, deadline, fetched_at)
                     VALUES ('https://example.org/a.xml', 'https://example.org/x', 'X', '2020-01-01', 0)",
                    [],
                )
            })
            .expect("insert");
        assert_eq!(feeds.mark_expired("2026-12-14").expect("expire"), 1);
        assert!(feeds.list(None).expect("list").is_empty());
    }
}
