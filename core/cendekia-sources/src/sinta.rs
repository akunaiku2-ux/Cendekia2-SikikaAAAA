//! Lencana SINTA (F14/F05) dari berkas statis opsional `data/sinta_journals.json`, dibundel lewat
//! [`SintaIndex::bundled`]. Berkas hanya boleh diisi dari sumber yang lisensi/syaratnya mengizinkan
//! penggunaan ulang (dokumen 5.6); bila kosong (`[]`), lencana tidak ditampilkan.

use cendekia_types::{Badge, Error, Result};
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Debug, Clone, Default, Deserialize)]
pub struct SintaEntry {
    #[serde(default)]
    pub issn: Option<String>,
    #[serde(default, alias = "eissn", alias = "e_issn")]
    pub e_issn: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub akreditasi: Option<String>,
    #[serde(default)]
    pub peringkat: Option<String>,
    #[serde(default)]
    pub sumber: Option<String>,
    #[serde(default)]
    pub tanggal: Option<String>,
}

#[derive(Debug, Default)]
pub struct SintaIndex {
    by_issn: HashMap<String, SintaEntry>,
}

/// Normalisasi ISSN: buang non-alfanumerik, huruf kecil, `X` di posisi akhir.
pub fn norm_issn(raw: &str) -> Option<String> {
    let clean: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    let check_ok = clean
        .as_bytes()
        .get(7)
        .map(|c| c.is_ascii_digit() || *c == b'X')
        .unwrap_or(false);
    if clean.len() == 8 && clean[..7].chars().all(|c| c.is_ascii_digit()) && check_ok {
        Some(format!("{}-{}", &clean[..4], &clean[4..]))
    } else {
        None
    }
}

/// Validasi digit pemeriksa ISSN (bobot 8..2 atas 7 digit pertama, `X` = 10).
pub fn issn_is_valid(raw: &str) -> bool {
    let Some(norm) = norm_issn(raw) else {
        return false;
    };
    let digits: Vec<u32> = norm
        .chars()
        .filter_map(|c| c.to_digit(10))
        .take(7)
        .collect();
    if digits.len() != 7 {
        return false;
    }
    let check = norm.chars().last().unwrap_or('0');
    let check_val = if check == 'X' {
        10
    } else {
        check.to_digit(10).unwrap_or(0)
    };
    let sum: u32 = digits
        .iter()
        .enumerate()
        .map(|(i, d)| d * (8 - i as u32))
        .sum();
    let rem = (11 - (sum % 11)) % 11;
    rem == check_val
}

/// Berkas data statis SINTA yang dibundel (lihat `data/discovery/sinta_journals.source.md`).
pub const BUNDLED_JSON: &str = include_str!("../../../data/sinta_journals.json");

impl SintaIndex {
    /// Indeks dari berkas statis yang dibundel; kosong bila berkas `[]`.
    pub fn bundled() -> Self {
        Self::parse(BUNDLED_JSON).unwrap_or_default()
    }

    /// Jumlah jurnal dalam indeks.
    pub fn len(&self) -> usize {
        self.by_issn.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_issn.is_empty()
    }

    pub fn parse(json: &str) -> Result<Self> {
        let trimmed = json.trim();
        if trimmed.is_empty() {
            return Ok(Self::default());
        }
        let value: serde_json::Value =
            serde_json::from_str(trimmed).map_err(|e| Error::Invalid(format!("sinta: {e}")))?;
        let arr = match &value {
            serde_json::Value::Array(a) => a.clone(),
            serde_json::Value::Object(o) => o
                .get("journals")
                .or_else(|| o.get("items"))
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        let mut by_issn = HashMap::new();
        for item in arr {
            if let Ok(entry) = serde_json::from_value::<SintaEntry>(item) {
                for issn in [&entry.issn, &entry.e_issn].into_iter().flatten() {
                    if let Some(n) = norm_issn(issn) {
                        by_issn.insert(n, entry.clone());
                    }
                }
            }
        }
        Ok(Self { by_issn })
    }

    pub fn lookup_issn(&self, issn: &str) -> Option<&SintaEntry> {
        norm_issn(issn).and_then(|n| self.by_issn.get(&n))
    }

    /// Lencana SINTA untuk sebuah ISSN, bila berkas statis memuatnya.
    pub fn badge_for_issn(&self, issn: &str) -> Option<Badge> {
        let e = self.lookup_issn(issn)?;
        let grade = e.akreditasi.clone().or_else(|| e.peringkat.clone())?;
        Some(Badge {
            kind: "sinta".into(),
            label: format!("SINTA {grade}"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn issn_validation_checks_digit() {
        assert!(issn_is_valid("0378-5955"));
        assert!(issn_is_valid("2049-3630"));
        assert!(issn_is_valid("0000-0019"));
        assert!(!issn_is_valid("0378-5954"));
        assert!(!issn_is_valid("1234"));
        assert_eq!(norm_issn("03785955").as_deref(), Some("0378-5955"));
        assert_eq!(norm_issn("2049-363x").as_deref(), Some("2049-363X"));
    }

    #[test]
    fn bundled_file_is_empty_and_shows_no_badges() {
        let idx = SintaIndex::bundled();
        assert!(idx.is_empty());
        assert!(idx.badge_for_issn("0378-5955").is_none());
    }

    #[test]
    fn sinta_badge_lookup_by_issn() {
        let idx = SintaIndex::parse(
            r#"[{"issn":"0378-5955","name":"Jurnal Uji","akreditasi":"S2","sumber":"uji","tanggal":"2026-01-01"}]"#,
        )
        .expect("parse");
        let badge = idx.badge_for_issn("03785955").expect("badge");
        assert_eq!(badge.label, "SINTA S2");
        assert!(idx.badge_for_issn("2049-3630").is_none());
    }
}
