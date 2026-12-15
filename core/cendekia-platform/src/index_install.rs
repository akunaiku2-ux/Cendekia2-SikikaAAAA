//! Pemasangan indeks statis di aplikasi (F56, sisi perangkat).
//!
//! Alur: `plan` memilih shard dari `manifest.json` → unduhan lewat antrean F45 (`requests`) →
//! `install_file` memverifikasi sha256 dan memvalidasi shard sebelum menukarnya secara atomik →
//! `activate` membuang shard yang tidak ada lagi di manifest → `open` memberi `ShardIndex` nyata.
//! Keadaan disimpan di `state.json` di dalam direktori indeks.

use cendekia_index::manifest::{self, Manifest, ShardEntry};
use cendekia_index::ShardIndex;
use cendekia_types::{DownloadRequest, Error, IndexApi, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Aset rilis `index-latest` di repositori ini.
pub const RELEASE_BASE: &str =
    "https://github.com/akunaiku2-ux/Cendekia2-SikikaAAAA/releases/download/index-latest";
const STATE_FILE: &str = "state.json";
const SHARDS_DIR: &str = "shards";
pub const DOWNLOAD_OWNER: &str = "index";
const MANIFEST_FILE: &str = "manifest.json";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct State {
    pub generated_at: Option<String>,
    pub installed: Vec<ShardEntry>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IndexUsage {
    pub shards: usize,
    pub records: u64,
    pub bytes: u64,
    pub generated_at: Option<String>,
}

pub struct IndexInstaller {
    root: PathBuf,
}

fn storage(e: impl std::fmt::Display) -> Error {
    Error::Storage(e.to_string())
}

/// Nama aman: hanya huruf, angka, titik, strip, dan garis bawah; wajib berakhiran `.sqlite.zst`.
pub fn safe_shard_name(name: &str) -> Result<()> {
    let ok = !name.is_empty()
        && name.len() <= 120
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        && name.ends_with(".sqlite.zst");
    if ok {
        Ok(())
    } else {
        Err(Error::Invalid(format!("nama shard tidak aman: {name}")))
    }
}

/// URL unduhan aset shard dari rilis `index-latest`.
pub fn asset_url(name: &str) -> Result<String> {
    safe_shard_name(name)?;
    Ok(format!("{RELEASE_BASE}/{name}"))
}

/// Shard yang perlu diunduh: berada di kelompok terpilih (kosong = semua) dan belum terpasang dengan sha sama.
pub fn plan(manifest: &Manifest, groups: &[String], state: &State) -> Vec<ShardEntry> {
    manifest
        .shards
        .iter()
        .filter(|s| groups.is_empty() || groups.contains(&s.group))
        .filter(|s| {
            !state
                .installed
                .iter()
                .any(|i| i.name == s.name && i.sha256 == s.sha256)
        })
        .cloned()
        .collect()
}

/// Permintaan unduhan untuk antrean F45 (hanya HTTPS, dibatasi ukuran manifest).
pub fn download_requests(entries: &[ShardEntry]) -> Result<Vec<DownloadRequest>> {
    entries
        .iter()
        .map(|e| {
            Ok(DownloadRequest {
                url: asset_url(&e.name)?,
                dest_name: e.name.clone(),
                expected_mime: Some("application/zstd".into()),
                max_bytes: Some(e.bytes),
                owner: DOWNLOAD_OWNER.into(),
            })
        })
        .collect()
}

impl IndexInstaller {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    fn shards_dir(&self) -> PathBuf {
        self.root.join(SHARDS_DIR)
    }

    pub fn state(&self) -> Result<State> {
        let path = self.root.join(STATE_FILE);
        if !path.exists() {
            return Ok(State::default());
        }
        let raw = std::fs::read_to_string(&path).map_err(storage)?;
        serde_json::from_str(&raw).map_err(|e| Error::Storage(format!("state indeks rusak: {e}")))
    }

    fn write_state(&self, state: &State) -> Result<()> {
        std::fs::create_dir_all(&self.root).map_err(storage)?;
        let json =
            serde_json::to_string_pretty(state).map_err(|e| Error::Invalid(e.to_string()))?;
        let tmp = self.root.join(format!("{STATE_FILE}.tmp"));
        std::fs::write(&tmp, json).map_err(storage)?;
        std::fs::rename(&tmp, self.root.join(STATE_FILE)).map_err(storage)
    }

    /// Memverifikasi `zst` terhadap entri manifest, lalu memasang shard secara atomik.
    pub fn install_bytes(&self, entry: &ShardEntry, zst: &[u8]) -> Result<()> {
        safe_shard_name(&entry.name)?;
        if manifest::sha256_hex(zst) != entry.sha256.to_ascii_lowercase() {
            return Err(Error::Invalid(format!("sha256 {} tidak cocok", entry.name)));
        }
        let raw = manifest::decompress(zst)?;
        let shards = self.shards_dir();
        std::fs::create_dir_all(&shards).map_err(storage)?;
        let stem = entry.name.trim_end_matches(".zst");
        let tmp = shards.join(format!(".{stem}.part"));
        std::fs::write(&tmp, &raw).map_err(storage)?;
        // Validasi: harus SQLite dengan tabel thesis_fts yang bisa dihitung.
        let check = ShardIndex::open(std::slice::from_ref(&tmp), None);
        if check.map(|idx| idx.status().record_count).is_err() {
            let _ = std::fs::remove_file(&tmp);
            return Err(Error::Invalid(format!(
                "{} bukan shard indeks yang valid",
                entry.name
            )));
        }
        std::fs::rename(&tmp, shards.join(stem)).map_err(storage)?;
        let mut state = self.state()?;
        state.installed.retain(|i| i.name != entry.name);
        state.installed.push(entry.clone());
        self.write_state(&state)
    }

    /// Memasang dari berkas hasil unduhan F45.
    pub fn install_file(&self, entry: &ShardEntry, zst_path: &Path) -> Result<()> {
        let bytes = std::fs::read(zst_path).map_err(storage)?;
        self.install_bytes(entry, &bytes)
    }

    /// Menetapkan manifest aktif: shard yang tidak ada lagi di manifest (atau sha-nya berubah) dihapus dari disk.
    pub fn activate(&self, manifest: &Manifest) -> Result<usize> {
        let mut state = self.state()?;
        let (keep, stale_list): (Vec<ShardEntry>, Vec<ShardEntry>) =
            state.installed.into_iter().partition(|i| {
                manifest
                    .shards
                    .iter()
                    .any(|m| m.name == i.name && m.sha256 == i.sha256)
            });
        for stale in &stale_list {
            let _ =
                std::fs::remove_file(self.shards_dir().join(stale.name.trim_end_matches(".zst")));
        }
        let count = keep.len();
        state.installed = keep;
        state.generated_at = Some(manifest.generated_at.clone());
        self.write_state(&state)?;
        Ok(count)
    }

    /// Menyimpan manifest yang diunduh dan merencanakan shard yang perlu diunduh untuk `groups`.
    /// Mengembalikan (shard yang diantrekan, jumlah shard terpilih yang sudah sesuai).
    pub fn stage_manifest(
        &self,
        text: &str,
        groups: &[String],
    ) -> Result<(Vec<ShardEntry>, usize)> {
        let manifest = Manifest::parse(text)?;
        let state = self.state()?;
        let planned = plan(&manifest, groups, &state);
        let selected = manifest
            .shards
            .iter()
            .filter(|s| groups.is_empty() || groups.contains(&s.group))
            .count();
        std::fs::create_dir_all(&self.root).map_err(storage)?;
        std::fs::write(self.root.join(MANIFEST_FILE), text).map_err(storage)?;
        let up_to_date = selected.saturating_sub(planned.len());
        Ok((planned, up_to_date))
    }

    /// Memasang shard yang sudah terunduh dari `downloads` sesuai manifest tersimpan, lalu mengaktifkannya.
    /// Shard dengan sha yang tidak cocok dilewati (berkas lama) dan tetap bisa diunduh ulang.
    pub fn apply_downloads(&self, downloads: &Path) -> Result<usize> {
        let path = self.root.join(MANIFEST_FILE);
        if !path.exists() {
            return Ok(0);
        }
        let raw = std::fs::read_to_string(&path).map_err(storage)?;
        let manifest = Manifest::parse(&raw)?;
        let mut installed = 0;
        for entry in plan(&manifest, &[], &self.state()?) {
            let file = downloads.join(&entry.name);
            if file.exists() && self.install_file(&entry, &file).is_ok() {
                installed += 1;
            }
        }
        self.activate(&manifest)?;
        Ok(installed)
    }

    /// Menghapus shard dari kelompok tertentu (mis. satu provinsi) dari disk.
    pub fn remove_groups(&self, groups: &[String]) -> Result<usize> {
        let mut state = self.state()?;
        let (gone, keep): (Vec<ShardEntry>, Vec<ShardEntry>) = state
            .installed
            .into_iter()
            .partition(|i| groups.contains(&i.group));
        for g in &gone {
            let _ = std::fs::remove_file(self.shards_dir().join(g.name.trim_end_matches(".zst")));
        }
        state.installed = keep;
        self.write_state(&state)?;
        Ok(gone.len())
    }

    /// Menghapus seluruh indeks terpasang dari disk. Mengembalikan jumlah shard yang dihapus.
    pub fn remove_all(&self) -> Result<usize> {
        let state = self.state()?;
        let count = state.installed.len();
        for shard in &state.installed {
            let _ =
                std::fs::remove_file(self.shards_dir().join(shard.name.trim_end_matches(".zst")));
        }
        self.write_state(&State::default())?;
        Ok(count)
    }

    /// `ShardIndex` dari shard terpasang; `None` bila belum ada shard.
    pub fn open(&self) -> Result<Option<ShardIndex>> {
        let state = self.state()?;
        if state.installed.is_empty() {
            return Ok(None);
        }
        let paths: Vec<PathBuf> = state
            .installed
            .iter()
            .map(|i| self.shards_dir().join(i.name.trim_end_matches(".zst")))
            .collect();
        ShardIndex::open(&paths, state.generated_at).map(Some)
    }

    pub fn usage(&self) -> Result<IndexUsage> {
        let state = self.state()?;
        let mut usage = IndexUsage {
            shards: state.installed.len(),
            records: state.installed.iter().map(|i| i.records).sum(),
            bytes: 0,
            generated_at: state.generated_at.clone(),
        };
        for i in &state.installed {
            let path = self.shards_dir().join(i.name.trim_end_matches(".zst"));
            usage.bytes += std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        }
        Ok(usage)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cendekia_index::shard::{ShardRow, ShardWriter};

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cendekia-idx-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).expect("mkdir");
        d
    }

    /// Membuat shard `.sqlite.zst` beserta entri manifestnya.
    fn make_shard(dir: &Path, name: &str, group: &str, judul: &str) -> (ShardEntry, Vec<u8>) {
        let raw_path = dir.join(format!("{name}.raw"));
        let w = ShardWriter::create(&raw_path).expect("create");
        w.insert(&ShardRow {
            id: format!("{name}-1"),
            judul: judul.into(),
            penulis: vec!["Tester".into()],
            tahun: Some(2022),
            jenis: "thesis".into(),
            repositori: "repo".into(),
            url: "https://example.org/1".into(),
            doi: None,
            abstrak: String::new(),
            subjek: vec!["ekonomi".into()],
            bahasa: "id".into(),
        })
        .expect("insert");
        w.finish().expect("finish");
        let raw = std::fs::read(&raw_path).expect("read");
        let zst = zstd::stream::encode_all(&raw[..], 3).expect("zst");
        let entry = ShardEntry {
            name: format!("{name}.sqlite.zst"),
            group: group.into(),
            records: 1,
            bytes: zst.len() as u64,
            sha256: manifest::sha256_hex(&zst),
        };
        (entry, zst)
    }

    fn manifest_of(shards: Vec<ShardEntry>) -> Manifest {
        Manifest {
            version: 1,
            generated_at: "2026-12-14".into(),
            total_records: shards.iter().map(|s| s.records).sum(),
            shards,
            repos: vec![],
        }
    }

    #[test]
    fn install_activate_open_and_search() {
        let dir = tmp("ok");
        let (entry, zst) = make_shard(&dir, "aceh-001", "aceh", "Kredit Mikro Aceh");
        let inst = IndexInstaller::new(dir.join("index"));
        inst.install_bytes(&entry, &zst).expect("install");
        let m = manifest_of(vec![entry.clone()]);
        assert_eq!(inst.activate(&m).expect("activate"), 1);
        let idx = inst.open().expect("open").expect("some");
        let hits = idx
            .search_thesis("kredit", &cendekia_types::ThesisFilter::default(), 5)
            .expect("search");
        assert_eq!(hits.len(), 1);
        assert_eq!(idx.status().built_at.as_deref(), Some("2026-12-14"));
        assert_eq!(inst.usage().expect("usage").shards, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn checksum_mismatch_installs_nothing() {
        let dir = tmp("sha");
        let (mut entry, zst) = make_shard(&dir, "x-1", "aceh", "Judul");
        entry.sha256 = "0".repeat(64);
        let inst = IndexInstaller::new(dir.join("index"));
        assert!(inst.install_bytes(&entry, &zst).is_err());
        assert!(inst.open().expect("open").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_unsafe_names_and_non_shard_payloads() {
        assert!(safe_shard_name("../evil.sqlite.zst").is_err());
        assert!(safe_shard_name("ok.zip").is_err());
        assert!(asset_url("a/b.sqlite.zst").is_err());
        let dir = tmp("junk");
        let junk = b"bukan sqlite".to_vec();
        let zst = zstd::stream::encode_all(&junk[..], 3).expect("zst");
        let entry = ShardEntry {
            name: "junk.sqlite.zst".into(),
            group: "g".into(),
            records: 0,
            bytes: zst.len() as u64,
            sha256: manifest::sha256_hex(&zst),
        };
        assert!(IndexInstaller::new(dir.join("index"))
            .install_bytes(&entry, &zst)
            .is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn plan_filters_groups_and_installed() {
        let dir = tmp("plan");
        let (a, zst_a) = make_shard(&dir, "a-1", "aceh", "A");
        let (b, _) = make_shard(&dir, "b-1", "jawa", "B");
        let inst = IndexInstaller::new(dir.join("index"));
        inst.install_bytes(&a, &zst_a).expect("install");
        let m = manifest_of(vec![a.clone(), b.clone()]);
        let st = inst.state().expect("state");
        assert_eq!(plan(&m, &[], &st), vec![b.clone()]);
        assert_eq!(
            plan(&m, &[String::from("aceh")], &st),
            Vec::<ShardEntry>::new()
        );
        let reqs = download_requests(&[b]).expect("reqs");
        assert!(reqs[0].url.starts_with("https://"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stage_then_apply_downloads_installs_and_activates() {
        let dir = tmp("apply");
        let (a, zst_a) = make_shard(&dir, "a-1", "aceh", "A");
        let inst = IndexInstaller::new(dir.join("index"));
        let text = serde_json::to_string(&manifest_of(vec![a.clone()])).expect("json");
        assert_eq!(
            inst.apply_downloads(&dir.join("downloads")).expect("none"),
            0
        );
        let (planned, up) = inst.stage_manifest(&text, &[]).expect("stage");
        assert_eq!((planned.len(), up), (1, 0));
        let dl = dir.join("downloads");
        std::fs::create_dir_all(&dl).expect("mkdir");
        std::fs::write(dl.join(&a.name), &zst_a).expect("write");
        assert_eq!(inst.apply_downloads(&dl).expect("apply"), 1);
        assert!(inst.open().expect("open").is_some());
        let (planned, up) = inst.stage_manifest(&text, &[]).expect("restage");
        assert_eq!((planned.len(), up), (0, 1));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn remove_all_clears_everything() {
        let dir = tmp("removeall");
        let (a, zst_a) = make_shard(&dir, "a-1", "aceh", "A");
        let inst = IndexInstaller::new(dir.join("index"));
        inst.install_bytes(&a, &zst_a).expect("install");
        assert_eq!(inst.remove_all().expect("remove"), 1);
        assert!(inst.open().expect("open").is_none());
        assert_eq!(inst.remove_all().expect("again"), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn activate_drops_shards_missing_from_manifest() {
        let dir = tmp("drop");
        let (a, zst_a) = make_shard(&dir, "a-1", "aceh", "A");
        let inst = IndexInstaller::new(dir.join("index"));
        inst.install_bytes(&a, &zst_a).expect("install");
        assert_eq!(inst.activate(&manifest_of(vec![])).expect("activate"), 0);
        assert!(inst.open().expect("open").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
