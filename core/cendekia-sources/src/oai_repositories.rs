//! Daftar repositori OAI-PMH (F04). Sumber utama: `data/oai_repositories.json` (milik Agen 1);
//! bila kosong, dipakai daftar kurasi lokal `data/discovery/oai_repositories_curated.json` (Agen 2).

use crate::oai::{default_endpoint, OaiProvider};
use cendekia_types::{Error, Kind, Result};
use serde::Deserialize;

/// Satu baris `data/oai_repositories.json`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct RepoEntry {
    #[serde(default, alias = "nama")]
    pub name: String,
    #[serde(default, alias = "url_dasar", alias = "baseUrl", alias = "url")]
    pub base_url: String,
    #[serde(default, alias = "perangkat_lunak", alias = "software")]
    pub software: String,
    #[serde(default, alias = "provinsi")]
    pub provinsi: Option<String>,
    #[serde(default, alias = "jenis", alias = "type")]
    pub jenis: Option<String>,
    #[serde(default, alias = "status")]
    pub status: Option<String>,
    #[serde(default, alias = "tanggal_cek", alias = "last_checked")]
    pub last_checked: Option<String>,
    #[serde(default, alias = "endpoint")]
    pub oai_endpoint: Option<String>,
    /// Sub-jurnal untuk OJS (`/index.php/<jurnal>/oai`).
    #[serde(default)]
    pub ojs_journal: Option<String>,
    #[serde(default)]
    pub id: Option<String>,
}

impl RepoEntry {
    pub fn id_or_slug(&self) -> String {
        if let Some(id) = &self.id {
            if !id.trim().is_empty() {
                return id.trim().to_string();
            }
        }
        let host = self
            .base_url
            .split("://")
            .nth(1)
            .unwrap_or(&self.base_url)
            .split('/')
            .next()
            .unwrap_or("repo");
        host.trim_start_matches("www.").to_string()
    }

    pub fn endpoint(&self) -> String {
        if let Some(ep) = &self.oai_endpoint {
            if !ep.trim().is_empty() {
                return ep.trim().to_string();
            }
        }
        default_endpoint(&self.base_url, &self.software, self.ojs_journal.as_deref())
    }

    pub fn is_alive(&self) -> bool {
        !matches!(
            self.status
                .as_deref()
                .map(|s| s.to_ascii_lowercase())
                .as_deref(),
            Some("mati") | Some("dead") | Some("down")
        )
    }

    /// Jenis utama repositori: `thesis` → Thesis, `journal` → Article, selain itu Other.
    pub fn kinds(&self) -> &'static [Kind] {
        match self
            .jenis
            .as_deref()
            .map(|j| j.to_ascii_lowercase())
            .as_deref()
        {
            Some("thesis") | Some("tesis") | Some("skripsi") | Some("repositori tesis") => {
                &[Kind::Thesis]
            }
            Some("journal") | Some("jurnal") | Some("ojs") => &[Kind::Article, Kind::Journal],
            _ => &[Kind::Thesis, Kind::Article, Kind::Other],
        }
    }
}

/// Mengurai berkas JSON daftar repositori. Toleran: array langsung atau `{ "repositories": [...] }`.
pub fn parse_repositories(json: &str) -> Result<Vec<RepoEntry>> {
    let trimmed = json.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let value: serde_json::Value =
        serde_json::from_str(trimmed).map_err(|e| Error::Invalid(format!("daftar repo: {e}")))?;
    let arr = match &value {
        serde_json::Value::Array(a) => a.clone(),
        serde_json::Value::Object(o) => o
            .get("repositories")
            .or_else(|| o.get("repos"))
            .or_else(|| o.get("items"))
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    let mut out = Vec::new();
    for item in arr {
        if let Ok(entry) = serde_json::from_value::<RepoEntry>(item) {
            if !entry.base_url.trim().is_empty() && !entry.name.trim().is_empty() {
                out.push(entry);
            }
        }
    }
    Ok(out)
}

/// Daftar repo yang layak dipakai: entri `status` bukan mati.
pub fn alive(entries: &[RepoEntry]) -> Vec<RepoEntry> {
    entries.iter().filter(|e| e.is_alive()).cloned().collect()
}

/// Membentuk penyedia OAI-PMH untuk satu entri.
pub fn provider_for(entry: &RepoEntry) -> OaiProvider {
    let mut p = OaiProvider::new(
        "oai",
        &entry.id_or_slug(),
        &entry.name,
        &entry.base_url,
        &entry.software,
        entry.kinds(),
    );
    p.endpoint = entry.endpoint();
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_entries_with_aliases_and_endpoint_defaults() {
        let json = r#"[
            {"nama":"Repo Tesis Uji","url_dasar":"https://repo.uji.ac.id","perangkat_lunak":"dspace","provinsi":"Aceh","jenis":"thesis","status":"sehat"},
            {"name":"Jurnal Uji","base_url":"https://jurnal.uji.ac.id","software":"ojs","ojs_journal":"sains","jenis":"journal","status":"mati"}
        ]"#;
        let entries = parse_repositories(json).expect("parse");
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].endpoint(), "https://repo.uji.ac.id/oai/request");
        assert_eq!(entries[0].id_or_slug(), "repo.uji.ac.id");
        assert_eq!(entries[0].kinds(), &[Kind::Thesis]);
        assert_eq!(
            entries[1].endpoint(),
            "https://jurnal.uji.ac.id/index.php/sains/oai"
        );
        assert!(!entries[1].is_alive());
        assert_eq!(alive(&entries).len(), 1);
    }

    #[test]
    fn empty_array_is_empty_list() {
        assert!(parse_repositories("[]").expect("empty").is_empty());
        assert!(parse_repositories("").expect("blank").is_empty());
    }
}
