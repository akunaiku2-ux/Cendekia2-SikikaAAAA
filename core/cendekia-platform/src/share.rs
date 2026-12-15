//! Berbagi tanpa server (F54).
//!
//! - Berkas `.cendekia`: JSON `Envelope` dimampatkan zstd. Impor memakai `DataPorter.import` per domain.
//! - Kode QR: satu referensi kecil muat dalam satu bingkai; payload besar dibagi menjadi bingkai berurutan
//!   `CDQ|<indeks>|<total>|<sha256 paket 16 hex>|<sha256 bingkai 8 hex>|<base64 potongan>`.
//!   Pemindaian (ML Kit) dan pembuatan gambar QR (zxing-core) dilakukan di Android; Rust hanya menyusun bingkai.

use cendekia_types::{DataPorter, Error, ExportScope, ImportReport, MergeMode, PortBundle, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::Read;
use std::sync::Arc;

pub const SHARE_EXTENSION: &str = "cendekia";
pub const SHARE_FORMAT: &str = "cendekia-share";
pub const SHARE_VERSION: u32 = 1;
/// Batas ukuran berkas terkompresi dan isi terdekompresi (melindungi dari zip bomb).
pub const MAX_SHARE_BYTES: u64 = 64 * 1024 * 1024;
pub const QR_CHUNK_CHARS: usize = 1200;
const QR_PREFIX: &str = "CDQ";
const QR_MAX_FRAMES: usize = 5000;
const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

#[derive(Debug, Serialize, Deserialize)]
struct Envelope {
    format: String,
    version: u32,
    created_unix: i64,
    bundles: Vec<PortBundle>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharePreview {
    pub created_unix: i64,
    /// Domain dan jumlah item (jumlah elemen seluruh larik di `items`).
    pub domains: Vec<(String, usize)>,
}

fn invalid(msg: impl Into<String>) -> Error {
    Error::Invalid(msg.into())
}

/// Mengekspor semua porter menjadi isi berkas `.cendekia`.
pub fn export_share(porters: &[Arc<dyn DataPorter>], created_unix: i64) -> Result<Vec<u8>> {
    let mut bundles = Vec::with_capacity(porters.len());
    for p in porters {
        bundles.push(p.export(&ExportScope::default())?);
    }
    encode(&Envelope {
        format: SHARE_FORMAT.into(),
        version: SHARE_VERSION,
        created_unix,
        bundles,
    })
}

fn encode(env: &Envelope) -> Result<Vec<u8>> {
    let json = serde_json::to_vec(env).map_err(|e| invalid(e.to_string()))?;
    let z = zstd::stream::encode_all(&json[..], 9).map_err(|e| Error::Storage(e.to_string()))?;
    if z.len() as u64 > MAX_SHARE_BYTES {
        return Err(invalid("berkas terlalu besar untuk dibagikan"));
    }
    Ok(z)
}

fn decode(bytes: &[u8]) -> Result<Envelope> {
    if bytes.len() as u64 > MAX_SHARE_BYTES {
        return Err(invalid("berkas terlalu besar"));
    }
    let decoder = zstd::stream::Decoder::new(bytes)
        .map_err(|e| invalid(format!("bukan berkas zstd: {e}")))?;
    let mut limited = decoder.take(MAX_SHARE_BYTES + 1);
    let mut json = Vec::new();
    limited
        .read_to_end(&mut json)
        .map_err(|e| invalid(format!("berkas rusak: {e}")))?;
    if json.len() as u64 > MAX_SHARE_BYTES {
        return Err(invalid("isi berkas terlalu besar"));
    }
    let env: Envelope = serde_json::from_slice(&json).map_err(|e| invalid(e.to_string()))?;
    if env.format != SHARE_FORMAT {
        return Err(invalid("format berkas bukan cendekia-share"));
    }
    if env.version != SHARE_VERSION {
        return Err(invalid(format!(
            "versi berkas {} tidak didukung",
            env.version
        )));
    }
    Ok(env)
}

fn count_items(items: &serde_json::Value) -> usize {
    items
        .as_object()
        .map(|m| m.values().map(|v| v.as_array().map_or(0, Vec::len)).sum())
        .unwrap_or(0)
}

/// Pratinjau sebelum impor: domain dan jumlah item.
pub fn preview(bytes: &[u8]) -> Result<SharePreview> {
    let env = decode(bytes)?;
    Ok(SharePreview {
        created_unix: env.created_unix,
        domains: env
            .bundles
            .iter()
            .map(|b| (b.domain.clone(), count_items(&b.items)))
            .collect(),
    })
}

/// Mengimpor berkas ke porter yang cocok. Galat per domain dilaporkan, tidak menghentikan domain lain.
pub fn import_share(
    porters: &[Arc<dyn DataPorter>],
    bytes: &[u8],
    mode: MergeMode,
) -> Result<Vec<(String, ImportReport)>> {
    let env = decode(bytes)?;
    let mut out = Vec::with_capacity(env.bundles.len());
    for bundle in env.bundles {
        let domain = bundle.domain.clone();
        let report = match porters.iter().find(|p| p.domain() == domain.as_str()) {
            Some(p) => p.import(bundle, mode).unwrap_or_else(|e| ImportReport {
                errors: vec![e.to_string()],
                ..Default::default()
            }),
            None => ImportReport {
                errors: vec!["domain tidak dikenal di aplikasi ini".into()],
                ..Default::default()
            },
        };
        out.push((domain, report));
    }
    Ok(out)
}

fn digest_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// Membagi berkas menjadi bingkai QR berurutan. Berkas kecil menjadi satu bingkai.
pub fn to_qr_frames(payload: &[u8]) -> Result<Vec<String>> {
    let digest = digest_hex(payload)[..16].to_string();
    let b64 = base64_encode(payload);
    let chunks: Vec<String> = if b64.is_empty() {
        vec![String::new()]
    } else {
        b64.as_bytes()
            .chunks(QR_CHUNK_CHARS)
            .map(|c| String::from_utf8_lossy(c).into_owned())
            .collect()
    };
    let n = chunks.len();
    if n > QR_MAX_FRAMES {
        return Err(invalid("data terlalu besar untuk QR"));
    }
    Ok(chunks
        .iter()
        .enumerate()
        .map(|(i, chunk)| {
            format!(
                "{QR_PREFIX}|{}|{n}|{digest}|{}|{chunk}",
                i + 1,
                &digest_hex(chunk.as_bytes())[..8]
            )
        })
        .collect())
}

/// Hasil dorongan satu bingkai.
#[derive(Debug, PartialEq, Eq)]
pub enum QrProgress {
    Partial { received: usize, total: usize },
    Complete(Vec<u8>),
}

/// Menyusun ulang paket dari bingkai yang datang tidak berurutan. Bingkai ganda diabaikan bila identik.
#[derive(Debug, Default)]
pub struct QrAssembler {
    total: Option<usize>,
    digest: Option<String>,
    parts: BTreeMap<usize, String>,
}

impl QrAssembler {
    pub fn push(&mut self, frame: &str) -> Result<QrProgress> {
        let f: Vec<&str> = frame.splitn(6, '|').collect();
        if f.len() != 6 || f[0] != QR_PREFIX {
            return Err(invalid("bukan bingkai QR cendekia"));
        }
        let idx: usize = f[1]
            .parse()
            .map_err(|_| invalid("indeks bingkai tidak valid"))?;
        let n: usize = f[2]
            .parse()
            .map_err(|_| invalid("total bingkai tidak valid"))?;
        if n == 0 || n > QR_MAX_FRAMES || idx == 0 || idx > n {
            return Err(invalid("nomor bingkai di luar rentang"));
        }
        let (digest, chk, chunk) = (f[3], f[4], f[5]);
        if digest.len() != 16 {
            return Err(invalid("checksum paket tidak valid"));
        }
        if digest_hex(chunk.as_bytes())[..8] != *chk {
            return Err(invalid("checksum bingkai tidak cocok"));
        }
        if let (Some(t), Some(d)) = (self.total, &self.digest) {
            if t != n || d != digest {
                return Err(invalid("bingkai berasal dari paket lain"));
            }
        }
        self.total = Some(n);
        self.digest = Some(digest.to_string());
        match self.parts.get(&idx).cloned() {
            Some(old) if old != chunk => {
                return Err(invalid("bingkai bentrok dengan nomor yang sama"))
            }
            Some(_) => {}
            None => {
                self.parts.insert(idx, chunk.to_string());
            }
        }
        if self.parts.len() < n {
            return Ok(QrProgress::Partial {
                received: self.parts.len(),
                total: n,
            });
        }
        let b64: String = self.parts.values().map(String::as_str).collect();
        let bytes = base64_decode(&b64)?;
        if digest_hex(&bytes)[..16] != *digest {
            return Err(invalid("checksum paket gagal; pindai ulang"));
        }
        Ok(QrProgress::Complete(bytes))
    }
}

fn base64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let b0 = u32::from(c[0]);
        let b1 = u32::from(*c.get(1).unwrap_or(&0));
        let b2 = u32::from(*c.get(2).unwrap_or(&0));
        let n = (b0 << 16) | (b1 << 8) | b2;
        for i in 0..4 {
            if i <= c.len() {
                out.push(B64[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn base64_decode(s: &str) -> Result<Vec<u8>> {
    let bytes = s.as_bytes();
    if !bytes.len().is_multiple_of(4) {
        return Err(invalid("panjang base64 tidak valid"));
    }
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    let quads = bytes.len() / 4;
    for (qi, quad) in bytes.chunks(4).enumerate() {
        let last = qi + 1 == quads;
        let mut n: u32 = 0;
        let mut pad = 0usize;
        for (i, &ch) in quad.iter().enumerate() {
            let v = if ch == b'=' {
                if !last || i < 2 {
                    return Err(invalid("padding base64 tidak valid"));
                }
                pad += 1;
                0
            } else {
                if pad > 0 {
                    return Err(invalid("padding base64 tidak valid"));
                }
                B64.iter()
                    .position(|&x| x == ch)
                    .ok_or_else(|| invalid("karakter base64 tidak valid"))? as u32
            };
            n = (n << 6) | v;
        }
        out.push((n >> 16) as u8);
        if pad < 2 {
            out.push((n >> 8) as u8);
        }
        if pad < 1 {
            out.push(n as u8);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cendekia_types::{Error as E, Result as R};
    use serde_json::json;
    use std::sync::Mutex;

    /// Porter uji: menyimpan jumlah item yang diimpor.
    struct FakePorter {
        domain: &'static str,
        imported: Mutex<Vec<usize>>,
    }

    impl DataPorter for FakePorter {
        fn domain(&self) -> &'static str {
            self.domain
        }
        fn export(&self, _scope: &ExportScope) -> R<PortBundle> {
            Ok(PortBundle {
                schema_version: 1,
                domain: self.domain.into(),
                items: json!({"rows": [1, 2, 3], "feeds": [{"url": "x"}]}),
                files: Vec::new(),
            })
        }
        fn import(&self, bundle: PortBundle, _mode: MergeMode) -> R<ImportReport> {
            let n = count_items(&bundle.items);
            self.imported
                .lock()
                .map_err(|_| E::Storage("kunci".into()))?
                .push(n);
            Ok(ImportReport {
                imported: n as u32,
                ..Default::default()
            })
        }
        fn wipe(&self) -> R<()> {
            Ok(())
        }
    }

    fn fake(domain: &'static str) -> Arc<FakePorter> {
        Arc::new(FakePorter {
            domain,
            imported: Mutex::new(Vec::new()),
        })
    }

    #[test]
    fn base64_matches_known_vectors() {
        assert_eq!(base64_encode(b"Man"), "TWFu");
        assert_eq!(base64_encode(b"Ma"), "TWE=");
        assert_eq!(base64_encode(b"M"), "TQ==");
        assert_eq!(base64_decode("TWE=").expect("dec"), b"Ma".to_vec());
        assert!(base64_decode("TW=u").is_err());
    }

    #[test]
    fn share_roundtrip_preview_and_import() {
        let src: Vec<Arc<dyn DataPorter>> = vec![fake("platform")];
        let bytes = export_share(&src, 1_700_000_000).expect("export");
        let pv = preview(&bytes).expect("preview");
        assert_eq!(pv.domains, vec![("platform".to_string(), 4)]);

        let dst = fake("platform");
        let dst_dyn: Vec<Arc<dyn DataPorter>> = vec![dst.clone()];
        let report = import_share(&dst_dyn, &bytes, MergeMode::SkipExisting).expect("import");
        assert_eq!(report[0].1.imported, 4);
        assert_eq!(dst.imported.lock().expect("lock").as_slice(), &[4]);
    }

    #[test]
    fn unknown_domain_is_reported_not_fatal() {
        let src: Vec<Arc<dyn DataPorter>> = vec![fake("asing")];
        let bytes = export_share(&src, 0).expect("export");
        let report = import_share(&[], &bytes, MergeMode::Overwrite).expect("import");
        assert_eq!(report[0].1.errors.len(), 1);
    }

    #[test]
    fn rejects_wrong_format_and_garbage() {
        let env = Envelope {
            format: "lain".into(),
            version: SHARE_VERSION,
            created_unix: 0,
            bundles: vec![],
        };
        let json = serde_json::to_vec(&env).expect("json");
        let z = zstd::stream::encode_all(&json[..], 3).expect("zstd");
        assert!(preview(&z).is_err());
        assert!(preview(b"bukan zstd").is_err());
    }

    #[test]
    fn rejects_decompression_bomb() {
        let big = vec![0u8; (MAX_SHARE_BYTES + 1) as usize];
        let z = zstd::stream::encode_all(&big[..], 1).expect("zstd");
        assert!(
            z.len() as u64 <= MAX_SHARE_BYTES,
            "uji harus muat di batas kompresi"
        );
        assert!(preview(&z).is_err());
    }

    #[test]
    fn qr_frames_reassemble_out_of_order_with_duplicates() {
        let payload: Vec<u8> = (0..5000u32).map(|i| (i * 31 % 251) as u8).collect();
        let frames = to_qr_frames(&payload).expect("frames");
        assert!(frames.len() > 1);
        let mut asm = QrAssembler::default();
        let mut order: Vec<usize> = (0..frames.len()).rev().collect();
        order.push(0);
        let mut done = None;
        for i in order {
            match asm.push(&frames[i]).expect("push") {
                QrProgress::Complete(b) => done = Some(b),
                QrProgress::Partial { total, .. } => assert_eq!(total, frames.len()),
            }
        }
        assert_eq!(done.expect("complete"), payload);
    }

    #[test]
    fn qr_single_small_payload_and_corruption() {
        let frames = to_qr_frames(b"ref:abc").expect("frames");
        assert_eq!(frames.len(), 1);
        let mut asm = QrAssembler::default();
        assert_eq!(
            asm.push(&frames[0]).expect("push"),
            QrProgress::Complete(b"ref:abc".to_vec())
        );

        let bad = frames[0].replace("cmVm", "cmVn");
        assert_ne!(bad, frames[0]);
        assert!(
            QrAssembler::default().push(&bad).is_err(),
            "checksum bingkai harus menolak"
        );
        assert!(QrAssembler::default().push("bukan qr").is_err());
    }

    #[test]
    fn qr_rejects_frames_from_another_packet() {
        let a = to_qr_frames(&[1u8; 3000]).expect("a");
        let b = to_qr_frames(&[2u8; 3000]).expect("b");
        let mut asm = QrAssembler::default();
        asm.push(&a[0]).expect("first");
        assert!(asm.push(&b[1]).is_err());
    }
}
