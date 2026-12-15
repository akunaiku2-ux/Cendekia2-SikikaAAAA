//! Memetakan rekaman Dublin Core ke baris shard indeks (F56). Rekaman tanpa judul atau tautan dilewati.

use crate::oai::{Dc, OaiRecord};
use cendekia_index::shard::{kind_label, ShardRow};
use cendekia_types::Kind;

/// Mengambil DOI `10.xxxx/...` dari identifier `doi:` atau URL doi.org.
pub fn extract_doi(identifier: &str) -> Option<String> {
    let start = identifier.find("10.")?;
    let doi = identifier[start..].trim().trim_end_matches(['.', ',', ';']);
    let slash = doi.find('/')?;
    let prefix = &doi[3..slash];
    (!prefix.is_empty() && prefix.chars().all(|c| c.is_ascii_digit() || c == '.'))
        .then(|| doi.to_string())
}

/// Tahun pertama 1900–2199 yang muncul di salah satu tanggal.
pub fn extract_year(dates: &[String]) -> Option<i32> {
    for d in dates {
        for w in d.as_bytes().windows(4) {
            if w.iter().all(u8::is_ascii_digit) && (w[0] == b'1' || w[0] == b'2') {
                let year: i32 = std::str::from_utf8(w).ok()?.parse().ok()?;
                if (1900..2200).contains(&year) {
                    return Some(year);
                }
            }
        }
    }
    None
}

/// Menebak jenis dari `dc:type` dan judul. Tidak diketahui → `Other`.
pub fn classify(types: &[String], title: &str) -> Kind {
    let t = types.join(" ").to_lowercase();
    let title = title.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| t.contains(w));
    if has(&["thesis", "skripsi", "tesis", "disertasi", "dissertation"]) {
        Kind::Thesis
    } else if has(&["dataset", "data set"]) {
        Kind::Dataset
    } else if has(&["preprint", "working paper"]) {
        Kind::Preprint
    } else if has(&["book", "buku"]) {
        Kind::Book
    } else if has(&["journal", "jurnal"]) {
        Kind::Journal
    } else if has(&["article", "artikel", "journal article"]) {
        Kind::Article
    } else if title.contains("skripsi") || title.contains("tesis") {
        Kind::Thesis
    } else {
        Kind::Other
    }
}

fn dedup_nonempty(values: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for v in values.iter().map(|v| v.trim()).filter(|v| !v.is_empty()) {
        if !out.iter().any(|o| o == v) {
            out.push(v.to_string());
        }
    }
    out
}

/// Mengubah satu rekaman menjadi baris shard. `None` bila terhapus, tanpa judul, atau tanpa tautan.
pub fn to_row(rec: &OaiRecord, repo_id: &str) -> Option<ShardRow> {
    if rec.deleted {
        return None;
    }
    let dc: &Dc = &rec.dc;
    let judul = dc
        .titles
        .iter()
        .map(|t| t.trim())
        .find(|t| !t.is_empty())?
        .to_string();
    let doi = dc.identifiers.iter().find_map(|i| extract_doi(i));
    let url = dc
        .identifiers
        .iter()
        .map(|i| i.trim())
        .find(|i| (i.starts_with("http://") || i.starts_with("https://")) && !i.contains("doi.org"))
        .map(str::to_string)
        .or_else(|| doi.as_ref().map(|d| format!("https://doi.org/{d}")))?;
    let kind = classify(&dc.types, &judul);
    Some(ShardRow {
        id: format!("{repo_id}|{}", rec.identifier),
        judul,
        penulis: dedup_nonempty(&dc.creators),
        tahun: extract_year(&dc.dates),
        jenis: kind_label(&kind).to_string(),
        repositori: repo_id.to_string(),
        url,
        doi,
        abstrak: dc
            .descriptions
            .iter()
            .map(|d| d.trim())
            .find(|d| !d.is_empty())
            .unwrap_or("")
            .to_string(),
        subjek: dedup_nonempty(&dc.subjects),
        bahasa: dc
            .languages
            .iter()
            .map(|l| l.trim())
            .find(|l| !l.is_empty())
            .unwrap_or("")
            .to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oai::parse_list_records;

    #[test]
    fn maps_fixture_record_to_row() {
        let page =
            parse_list_records(include_bytes!("../tests/fixtures/list_page1.xml")).expect("parse");
        let row = to_row(&page.records[0], "repo-a").expect("row");
        assert_eq!(row.id, "repo-a|oai:repo.example.ac.id:1001");
        assert_eq!(row.tahun, Some(2021));
        assert_eq!(row.jenis, "thesis");
        assert_eq!(row.doi.as_deref(), Some("10.1234/abc.2021.001"));
        assert_eq!(row.url, "https://repo.example.ac.id/1001");
        assert_eq!(row.subjek, vec!["ekonomi", "keuangan"]);
        assert!(
            to_row(&page.records[1], "repo-a").is_none(),
            "rekaman terhapus dilewati"
        );
    }

    #[test]
    fn doi_and_year_extraction() {
        assert_eq!(
            extract_doi("https://doi.org/10.5555/xyz.1."),
            Some("10.5555/xyz.1".into())
        );
        assert_eq!(extract_doi("tanpa doi"), None);
        assert_eq!(extract_year(&["Juni 2019".into()]), Some(2019));
        assert_eq!(extract_year(&["tanpa tahun".into()]), None);
    }
}
