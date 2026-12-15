//! Manifest indeks (F56): versi, tanggal, jumlah, dan sha256 per shard, serta status panen per repositori.

use cendekia_types::{Error, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;

pub const MANIFEST_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub version: u32,
    pub generated_at: String,
    pub total_records: u64,
    pub shards: Vec<ShardEntry>,
    pub repos: Vec<RepoState>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShardEntry {
    /// Nama berkas `.sqlite.zst` di release.
    pub name: String,
    /// Kelompok (provinsi atau `delta-<tanggal>`) untuk pemilihan oleh pengguna.
    pub group: String,
    pub records: u64,
    pub bytes: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoState {
    pub id: String,
    /// Tanggal `YYYY-MM-DD` terakhir yang sudah dipanen; panen berikutnya memakai `from=` ini.
    pub last_datestamp: Option<String>,
    /// `ok`, atau alasan dilewati/galat.
    pub status: String,
}

impl Manifest {
    pub fn parse(json: &str) -> Result<Self> {
        let m: Manifest = serde_json::from_str(json)
            .map_err(|e| Error::Invalid(format!("manifest tidak valid: {e}")))?;
        if m.version != MANIFEST_VERSION {
            return Err(Error::Invalid(format!(
                "versi manifest {} tidak didukung",
                m.version
            )));
        }
        Ok(m)
    }

    pub fn shard(&self, name: &str) -> Option<&ShardEntry> {
        self.shards.iter().find(|s| s.name == name)
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// Memeriksa sha256 berkas sebelum shard dipasang (F56: verifikasi lalu tukar atomik).
pub fn verify_file(path: &Path, expected_sha256: &str) -> Result<()> {
    let bytes = std::fs::read(path).map_err(|e| Error::Storage(e.to_string()))?;
    if sha256_hex(&bytes) == expected_sha256.to_ascii_lowercase() {
        Ok(())
    } else {
        Err(Error::Invalid(format!(
            "sha256 {} tidak cocok",
            path.display()
        )))
    }
}

/// Membuka shard `.sqlite.zst` ke buffer SQLite mentah.
pub fn decompress(zst: &[u8]) -> Result<Vec<u8>> {
    zstd::stream::decode_all(zst).map_err(|e| Error::Storage(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_rejects_unknown_version() {
        let json =
            r#"{"version":2,"generated_at":"2026-12-14","total_records":0,"shards":[],"repos":[]}"#;
        assert!(Manifest::parse(json).is_err());
    }

    #[test]
    fn sha256_matches_known_value() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
