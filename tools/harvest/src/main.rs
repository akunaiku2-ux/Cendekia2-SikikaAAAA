//! `harvest`: memanen OAI-PMH inkremental dan menulis shard FTS5 terkompresi zstd beserta `manifest.json` (F56).
//!
//! Pemakaian:
//!   harvest --repos data/oai_repositories.json --out dist [--prev unduhan/] [--full]
//!           [--delay-ms 3000] [--max-pages 500]
//! `--prev` berisi manifest dan shard panen sebelumnya (dari release `index-latest`). Tanpa `--full`,
//! panen memakai `from=` dari `last_datestamp` dan hanya menulis shard delta baru; shard lama disalin.

mod normalize;
mod oai;

use cendekia_index::manifest::{self, Manifest, RepoState, ShardEntry, MANIFEST_VERSION};
use cendekia_index::shard::{ShardRow, ShardWriter};
use cendekia_net::{now_unix, user_agent, GetOptions, HttpClient, NetConfig};
use cendekia_types::{Error, Result};
use oai::{parse_list_records, robots_allows, OaiRecord};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

const SHARD_MAX_ROWS: usize = 150_000;
const ZSTD_LEVEL: i32 = 9;

#[derive(Debug, Deserialize)]
struct Repo {
    id: String,
    oai_url: String,
    province: String,
}

struct Args {
    repos: PathBuf,
    out: PathBuf,
    prev: Option<PathBuf>,
    full: bool,
    delay: Duration,
    max_pages: usize,
}

fn parse_args() -> std::result::Result<Args, String> {
    let mut a = std::env::args().skip(1);
    let (mut repos, mut out, mut prev) = (None, None, None);
    let (mut full, mut delay_ms, mut max_pages) = (false, 3000u64, 500usize);
    while let Some(flag) = a.next() {
        let mut value = || a.next().ok_or_else(|| format!("{flag} butuh nilai"));
        match flag.as_str() {
            "--repos" => repos = Some(PathBuf::from(value()?)),
            "--out" => out = Some(PathBuf::from(value()?)),
            "--prev" => prev = Some(PathBuf::from(value()?)),
            "--full" => full = true,
            "--delay-ms" => delay_ms = value()?.parse().map_err(|e| format!("--delay-ms: {e}"))?,
            "--max-pages" => {
                max_pages = value()?.parse().map_err(|e| format!("--max-pages: {e}"))?
            }
            other => return Err(format!("argumen tidak dikenal: {other}")),
        }
    }
    Ok(Args {
        repos: repos.ok_or("--repos wajib")?,
        out: out.ok_or("--out wajib")?,
        prev,
        full,
        delay: Duration::from_millis(delay_ms),
        max_pages,
    })
}

/// Tanggal UTC `YYYY-MM-DD` dari detik Unix (algoritma kalender proleptik Gregorian).
fn today_utc() -> String {
    let z = now_unix().div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

fn slug(s: &str) -> String {
    let out: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    out.trim_matches('-').to_string()
}

fn percent_encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn url_path(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    rest.find('/').map_or("/", |i| &rest[i..])
}

fn origin(url: &str) -> String {
    let scheme_end = url.find("://").map_or(0, |i| i + 3);
    let host_end = url[scheme_end..]
        .find('/')
        .map_or(url.len(), |i| scheme_end + i);
    url[..host_end].to_string()
}

struct Harvested {
    records: Vec<OaiRecord>,
    last_datestamp: Option<String>,
}

/// Memanen satu repositori. Mengikuti `robots.txt`, memberi jeda antar-permintaan, dan membatasi jumlah halaman.
async fn harvest_repo(
    http: &HttpClient,
    repo: &Repo,
    from: Option<&str>,
    args: &Args,
) -> Result<Harvested> {
    let robots_url = format!("{}/robots.txt", origin(&repo.oai_url));
    if let Ok(resp) = http.get(&robots_url, GetOptions::default()).await {
        if resp.status == 200 {
            let text = String::from_utf8_lossy(&resp.body);
            if !robots_allows(&text, url_path(&repo.oai_url)) {
                return Err(Error::Unavailable("dilarang robots.txt".into()));
            }
        }
    }
    let base = repo.oai_url.trim_end_matches('?');
    let mut records = Vec::new();
    let mut last: Option<String> = None;
    let mut token: Option<String> = None;
    for page_no in 0..args.max_pages {
        if page_no > 0 {
            tokio::time::sleep(args.delay).await;
        }
        let url = match &token {
            Some(t) => format!(
                "{base}?verb=ListRecords&resumptionToken={}",
                percent_encode(t)
            ),
            None => {
                let from_part = from.map(|f| format!("&from={f}")).unwrap_or_default();
                format!("{base}?verb=ListRecords&metadataPrefix=oai_dc{from_part}")
            }
        };
        let resp = http.get(&url, GetOptions::default()).await?;
        if resp.status != 200 {
            return Err(Error::Network(format!("HTTP {}", resp.status)));
        }
        let page = parse_list_records(&resp.body)?;
        for r in page.records {
            if !r.datestamp.is_empty() && last.as_ref().is_none_or(|l| r.datestamp > *l) {
                last = Some(r.datestamp.clone());
            }
            records.push(r);
        }
        match page.resumption_token {
            Some(t) => token = Some(t),
            None => break,
        }
    }
    Ok(Harvested {
        records,
        last_datestamp: last,
    })
}

/// Menulis satu shard (sqlite → zstd) dan mengembalikan entrinya untuk manifest.
fn write_shard(out: &Path, name: &str, group: &str, rows: &[ShardRow]) -> Result<ShardEntry> {
    let raw = out.join(format!("{name}.sqlite"));
    let writer = ShardWriter::create(&raw)?;
    for r in rows {
        writer.insert(r)?;
    }
    let records = writer.finish()?;
    let bytes = std::fs::read(&raw).map_err(|e| Error::Storage(e.to_string()))?;
    std::fs::remove_file(&raw).map_err(|e| Error::Storage(e.to_string()))?;
    let compressed = zstd::stream::encode_all(&bytes[..], ZSTD_LEVEL)
        .map_err(|e| Error::Storage(e.to_string()))?;
    let file = format!("{name}.sqlite.zst");
    std::fs::write(out.join(&file), &compressed).map_err(|e| Error::Storage(e.to_string()))?;
    Ok(ShardEntry {
        name: file,
        group: group.to_string(),
        records,
        bytes: compressed.len() as u64,
        sha256: manifest::sha256_hex(&compressed),
    })
}

fn copy_previous(prev: &Path, out: &Path, shards: &[ShardEntry]) -> Result<()> {
    for s in shards {
        let src = prev.join(&s.name);
        manifest::verify_file(&src, &s.sha256)?;
        std::fs::copy(&src, out.join(&s.name)).map_err(|e| Error::Storage(e.to_string()))?;
    }
    Ok(())
}

fn load_previous(args: &Args) -> Result<Option<(PathBuf, Manifest)>> {
    let Some(prev) = args.prev.clone() else {
        return Ok(None);
    };
    let path = prev.join("manifest.json");
    if args.full || !path.exists() {
        return Ok(None);
    }
    let json = std::fs::read_to_string(&path).map_err(|e| Error::Storage(e.to_string()))?;
    Ok(Some((prev, Manifest::parse(&json)?)))
}

async fn run(args: Args) -> Result<Manifest> {
    let repos_json =
        std::fs::read_to_string(&args.repos).map_err(|e| Error::Storage(e.to_string()))?;
    let repos: Vec<Repo> =
        serde_json::from_str(&repos_json).map_err(|e| Error::Invalid(format!("repos: {e}")))?;
    std::fs::create_dir_all(&args.out).map_err(|e| Error::Storage(e.to_string()))?;
    let generated_at = today_utc();
    let previous = load_previous(&args)?;
    let prev_states: BTreeMap<String, RepoState> = previous
        .as_ref()
        .map(|(_, m)| m.repos.iter().map(|r| (r.id.clone(), r.clone())).collect())
        .unwrap_or_default();

    let mut shards: Vec<ShardEntry> = Vec::new();
    if let Some((prev_dir, m)) = &previous {
        copy_previous(prev_dir, &args.out, &m.shards)?;
        shards.extend(m.shards.iter().cloned());
    }

    let contact = std::env::var("CENDEKIA_CONTACT_EMAIL")
        .ok()
        .filter(|e| !e.trim().is_empty());
    let mut cfg = NetConfig::new(user_agent(
        env!("CARGO_PKG_VERSION"),
        "https://github.com/akunaiku2-ux/Cendekia2-SikikaAAAA",
        contact.as_deref(),
    ));
    cfg.total_timeout = Duration::from_secs(60);
    let http = HttpClient::new(cfg, None)?;

    let mut states = Vec::new();
    let mut buckets: BTreeMap<(String, String), Vec<ShardRow>> = BTreeMap::new();
    for repo in &repos {
        let prev = prev_states.get(&repo.id);
        let from = prev.and_then(|p| p.last_datestamp.clone());
        let from_ref = if args.full { None } else { from.as_deref() };
        match harvest_repo(&http, repo, from_ref, &args).await {
            Ok(h) => {
                let group = if args.full || previous.is_none() {
                    slug(&repo.province)
                } else {
                    format!("{}-delta-{}", slug(&repo.province), generated_at)
                };
                let rows = buckets.entry((group.clone(), repo.id.clone())).or_default();
                rows.extend(
                    h.records
                        .iter()
                        .filter_map(|r| normalize::to_row(r, &repo.id)),
                );
                states.push(RepoState {
                    id: repo.id.clone(),
                    last_datestamp: h.last_datestamp.or(from),
                    status: "ok".into(),
                });
            }
            Err(e) => states.push(RepoState {
                id: repo.id.clone(),
                last_datestamp: prev.and_then(|p| p.last_datestamp.clone()),
                status: format!("dilewati: {e}"),
            }),
        }
    }

    // Gabungkan per kelompok (provinsi/delta), lalu pecah per SHARD_MAX_ROWS.
    let mut by_group: BTreeMap<String, Vec<ShardRow>> = BTreeMap::new();
    for ((group, _repo), rows) in buckets {
        by_group.entry(group).or_default().extend(rows);
    }
    for (group, rows) in by_group {
        if rows.is_empty() {
            continue;
        }
        for (n, chunk) in rows.chunks(SHARD_MAX_ROWS).enumerate() {
            let name = format!("{group}-{:03}", n + 1);
            shards.push(write_shard(&args.out, &name, &group, chunk)?);
        }
    }

    // Repositori yang tidak ada di daftar sekarang tidak lagi dipanen; statusnya dihapus dari manifest.
    let total_records = shards.iter().map(|s| s.records).sum();
    let manifest = Manifest {
        version: MANIFEST_VERSION,
        generated_at,
        total_records,
        shards,
        repos: states,
    };
    let json =
        serde_json::to_string_pretty(&manifest).map_err(|e| Error::Invalid(e.to_string()))?;
    std::fs::write(args.out.join("manifest.json"), json)
        .map_err(|e| Error::Storage(e.to_string()))?;
    Ok(manifest)
}

#[tokio::main]
async fn main() {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("harvest: {e}");
            std::process::exit(2);
        }
    };
    match run(args).await {
        Ok(m) => println!(
            "harvest: {} shard, {} rekaman, {} repositori",
            m.shards.len(),
            m.total_records,
            m.repos.len()
        ),
        Err(e) => {
            eprintln!("harvest gagal: {e}");
            std::process::exit(1);
        }
    }
}
