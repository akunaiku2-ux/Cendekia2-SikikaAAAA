//! Glosarium id↔en (F33). Data dibangun oleh `tools/glossary` dari Wikidata dan dibundel sebagai CSV.
//! Dilarang menulis entri dari ingatan: setiap baris wajib punya `sumber` dan `tanggal`.

use cendekia_types::{Error, GlossaryApi, Lang, Result};
use std::collections::BTreeMap;

/// `data/glossary_id_en.csv`, dibundel saat kompilasi.
pub const BUNDLED_CSV: &str = include_str!("../../../data/glossary_id_en.csv");
pub const HEADER: &str = "id,en,sumber,tanggal";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub en: String,
    pub sumber: String,
    pub tanggal: String,
}

#[derive(Debug, Default)]
pub struct CsvGlossary {
    entries: Vec<Entry>,
    by_id: BTreeMap<String, Vec<usize>>,
    by_en: BTreeMap<String, Vec<usize>>,
}

/// Normalisasi kunci pencarian: huruf kecil dan spasi tunggal.
fn key(term: &str) -> String {
    term.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Mengurai satu baris CSV dengan dukungan tanda kutip ganda (`""` sebagai kutip literal).
pub fn parse_line(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match (quoted, c) {
            (true, '"') if chars.peek() == Some(&'"') => {
                cur.push('"');
                chars.next();
            }
            (true, '"') => quoted = false,
            (true, _) => cur.push(c),
            (false, '"') => quoted = true,
            (false, ',') => fields.push(std::mem::take(&mut cur)),
            (false, _) => cur.push(c),
        }
    }
    fields.push(cur);
    fields
}

/// Escape satu kolom untuk CSV (dipakai penulis di `tools/glossary` dan tes).
pub fn escape_field(field: &str) -> String {
    if field.contains([',', '"', '\n']) {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_string()
    }
}

impl CsvGlossary {
    pub fn parse(csv: &str) -> Result<Self> {
        let mut lines = csv.lines().map(str::trim_end).filter(|l| !l.is_empty());
        match lines.next() {
            Some(h) if h == HEADER => {}
            _ => {
                return Err(Error::Invalid(format!(
                    "header glosarium harus \"{HEADER}\""
                )))
            }
        }
        let mut g = Self::default();
        for (n, line) in lines.enumerate() {
            let f = parse_line(line);
            if f.len() != 4 || f.iter().take(2).any(|x| x.trim().is_empty()) {
                return Err(Error::Invalid(format!(
                    "baris glosarium {} tidak valid",
                    n + 2
                )));
            }
            if f[2].trim().is_empty() || f[3].trim().is_empty() {
                return Err(Error::Invalid(format!(
                    "baris {} tanpa sumber/tanggal",
                    n + 2
                )));
            }
            let idx = g.entries.len();
            g.by_id.entry(key(&f[0])).or_default().push(idx);
            g.by_en.entry(key(&f[1])).or_default().push(idx);
            g.entries.push(Entry {
                id: f[0].trim().to_string(),
                en: f[1].trim().to_string(),
                sumber: f[2].trim().to_string(),
                tanggal: f[3].trim().to_string(),
            });
        }
        Ok(g)
    }

    /// Glosarium yang dibundel dalam biner.
    pub fn bundled() -> Result<Self> {
        Self::parse(BUNDLED_CSV)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Pencarian luring untuk layar "Kamus istilah": cocok sebagian pada kedua bahasa.
    pub fn search(&self, query: &str, limit: usize) -> Vec<&Entry> {
        let q = key(query);
        if q.is_empty() {
            return Vec::new();
        }
        self.entries
            .iter()
            .filter(|e| key(&e.id).contains(&q) || key(&e.en).contains(&q))
            .take(limit)
            .collect()
    }
}

impl GlossaryApi for CsvGlossary {
    fn expand(&self, term: &str, from: Lang, to: Lang) -> Vec<String> {
        if from == to {
            return vec![term.trim().to_string()];
        }
        let map = match from {
            Lang::Id => &self.by_id,
            Lang::En => &self.by_en,
        };
        let pick = |e: &Entry| {
            if from == Lang::Id {
                e.en.clone()
            } else {
                e.id.clone()
            }
        };
        let mut out: Vec<String> = Vec::new();
        for &i in map.get(&key(term)).into_iter().flatten() {
            let t = pick(&self.entries[i]);
            if !out.contains(&t) {
                out.push(t);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "id,en,sumber,tanggal\n\
        kredit mikro,\"micro-credit, microfinance\",wikidata:Q123,2026-12-01\n\
        \"tanda \"\"kutip\"\"\",quotation mark,wikidata:Q9,2026-12-01\n";

    #[test]
    fn expands_both_ways_and_keeps_quoted_commas() {
        let g = CsvGlossary::parse(SAMPLE).expect("parse");
        assert_eq!(
            g.expand("Kredit  Mikro", Lang::Id, Lang::En),
            vec!["micro-credit, microfinance"]
        );
        assert_eq!(
            g.expand("quotation mark", Lang::En, Lang::Id),
            vec!["tanda \"kutip\""]
        );
        assert!(g.expand("tidak ada", Lang::Id, Lang::En).is_empty());
        assert_eq!(g.expand("x", Lang::En, Lang::En), vec!["x"]);
    }

    #[test]
    fn rejects_missing_source_and_bad_header() {
        assert!(CsvGlossary::parse("salah,header\n").is_err());
        assert!(CsvGlossary::parse("id,en,sumber,tanggal\na,b,,2026-01-01\n").is_err());
    }

    #[test]
    fn search_matches_both_languages() {
        let g = CsvGlossary::parse(SAMPLE).expect("parse");
        assert_eq!(g.search("micro", 10).len(), 1);
        assert_eq!(g.search("KUTIP", 10).len(), 1);
        assert!(g.search("  ", 10).is_empty());
    }

    #[test]
    fn bundled_glossary_is_valid_and_sourced() {
        let g = CsvGlossary::bundled().expect("bundled");
        assert!(!g.is_empty());
        for line in BUNDLED_CSV.lines().skip(1).filter(|l| !l.trim().is_empty()) {
            let fields = parse_line(line);
            assert_eq!(fields.len(), 4, "baris harus punya 4 kolom: {line}");
            assert!(!fields[2].trim().is_empty(), "sumber wajib: {line}");
            assert!(!fields[3].trim().is_empty(), "tanggal wajib: {line}");
        }
    }

    #[test]
    fn escape_roundtrips() {
        let raw = "a,\"b\"";
        assert_eq!(parse_line(&escape_field(raw)), vec![raw.to_string()]);
    }
}
