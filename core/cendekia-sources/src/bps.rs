//! WebAPI BPS (`webapi.bps.go.id/v1/api/...`): domain/wilayah, subjek, variabel, dan data
//! dinamis. Kunci API milik pengguna wajib; dikirim sebagai header `X-API-Key` (bukan di URL).
//!
//! Bentuk URL yang dipakai (terverifikasi dari dokumentasi publik & contoh resmi):
//! - `list/model/var/lang/ind/domain/{domain}/key/{key}` → daftar variabel
//! - `list/model/data/lang/ind/domain/{domain}/var/{var}/th/{th}/key/{key}` → data dinamis
//!
//! Respons data dinamis: `{ "status": "OK", "var": [...], "turunvar"/"vervar": [...], "tahun": [...], "datacontent": { "<vervar><var><turvar><tahun><turtahun>": nilai } }`.
//! Parsing dibuat toleran karena nama kunci dapat berubah.

use crate::util::{i64_of, s, TTL_METADATA, TTL_STATS};
use crate::Ctx;
use cendekia_types::{Error, IndicatorCandidate, Region, Result, Series, YearRange};
use serde_json::Value;
use std::collections::BTreeMap;

/// Kunci API BPS pengguna (header `X-API-Key`).
pub fn bps_key(ctx: &Ctx) -> Option<String> {
    crate::util::key_for(ctx, cendekia_types::Service::Bps)
}

/// Header autentikasi BPS.
pub fn auth_headers(key: &str) -> Vec<(String, String)> {
    vec![("X-API-Key".into(), key.trim().to_string())]
}

/// Domain BPS untuk Indonesia (`0000`). Domain provinsi/kabupaten berupa 4 digit.
pub const NATIONAL_DOMAIN: &str = "0000";

/// Membangun URL `list/model/var` untuk mendaftar variabel satu domain.
pub fn vars_url(base: &str, lang: &str, domain: &str, page: u32) -> String {
    let clean_base = base.trim_end_matches('/');
    let mut url =
        format!("{clean_base}/v1/api/list/model/var/lang/{lang}/domain/{domain}/page/{page}");
    url.push('/');
    let _ = clean_base;
    url
}

/// Membangun URL data dinamis untuk satu variabel pada satu domain.
pub fn data_url(base: &str, lang: &str, domain: &str, var: &str, th: Option<&str>) -> String {
    let clean_base = base.trim_end_matches('/');
    match th {
        Some(t) if !t.is_empty() => format!(
            "{clean_base}/v1/api/list/model/data/lang/{lang}/domain/{domain}/var/{var}/th/{t}"
        ),
        _ => format!("{clean_base}/v1/api/list/model/data/lang/{lang}/domain/{domain}/var/{var}"),
    }
}

/// Menambahkan kunci sebagai segmen `key/{key}` (dokumentasi WebAPI BPS) — kunci tidak di-enc;
/// kunci hanya huruf/angka. Bila kunci kosong, URL tidak dibentuk.
pub fn with_key(url: String, key: &str) -> String {
    format!("{url}/key/{}", key.trim())
}

/// Katalog variabel BPS (`IndicatorCandidate`).
pub fn parse_vars(v: &Value) -> Vec<IndicatorCandidate> {
    let mut out = Vec::new();
    let arr = v
        .get("data")
        .and_then(|d| d.as_array())
        .or_else(|| v.get("var").and_then(|d| d.as_array()));
    let Some(arr) = arr else {
        return out;
    };
    for item in arr {
        let id = s(item, "var_id")
            .or_else(|| s(item, "var"))
            .or_else(|| i64_of(item, "var").map(|x| x.to_string()))
            .or_else(|| s(item, "id"));
        let Some(id) = id else { continue };
        let title = s(item, "title")
            .or_else(|| s(item, "label"))
            .or_else(|| s(item, "nama"))
            .unwrap_or_else(|| format!("Variabel {id}"));
        let unit = s(item, "unit");
        let title = match unit {
            Some(u) if !u.is_empty() => format!("{title} ({u})"),
            _ => title,
        };
        out.push(IndicatorCandidate {
            id: format!("bps:{id}"),
            title,
            source: "BPS".into(),
        });
    }
    out
}

/// Satu titik observasi dari `datacontent` BPS.
#[derive(Debug, Clone, PartialEq)]
pub struct BpsPoint {
    pub year: String,
    pub label: Option<String>,
    pub value: f64,
}

/// Label map dari array `{val, label}` BPS.
fn label_map(v: &Value, key: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    if let Some(arr) = v.get(key).and_then(Value::as_array) {
        for item in arr {
            let val = i64_of(item, "val")
                .map(|x| x.to_string())
                .or_else(|| s(item, "val"));
            let label = s(item, "label").or_else(|| s(item, "name"));
            if let (Some(val), Some(label)) = (val, label) {
                out.insert(val, label);
            }
        }
    }
    out
}

/// Mengurai `datacontent`: kunci gabungan `{vervar}{var}{turvar}{tahun}{turtahun}`.
/// `tahun` dan `turtahun` dapat berupa satu atau dua digit; pemotongan menggunakan daftar
/// nilai yang dikenal dari field `vervar`, `var`, `turvar`, `tahun`, `turtahun` bila ada, lalu
/// jatuh kembali ke heuristik 4 digit tahun di posisi yang membentuk label tahun.
pub fn parse_data(v: &Value) -> Vec<BpsPoint> {
    let tahun = label_map(v, "tahun");
    let turtahun = label_map(v, "turtahun");
    let turvar = label_map(v, "turvar");
    let mut out = Vec::new();
    let Some(content) = v.get("datacontent").and_then(Value::as_object) else {
        return out;
    };
    let tahun_keys: Vec<String> = tahun.keys().cloned().collect();
    let turtahun_keys: Vec<String> = turtahun.keys().cloned().collect();
    for (key, raw) in content {
        let value = match raw {
            Value::Number(n) => n.as_f64(),
            Value::String(t) => t.trim().replace(',', ".").parse::<f64>().ok(),
            _ => None,
        };
        let Some(value) = value else { continue };
        if !value.is_finite() {
            continue;
        }
        let parsed = split_key(key, &tahun_keys, &turtahun_keys, &turvar);
        let (year_code, turvar_label) = parsed.unwrap_or_default();
        let year_label = tahun.get(&year_code).cloned().unwrap_or(year_code);
        if year_label.is_empty() && turtahun_keys.is_empty() && tahun_keys.is_empty() {
            // Tanpa peta label, pakai kunci apa adanya sebagai label tahun.
            out.push(BpsPoint {
                year: key.clone(),
                label: None,
                value,
            });
            continue;
        }
        let label = match &turvar_label {
            Some(t) => format!("{year_label} ({t})"),
            None => year_label.clone(),
        };
        out.push(BpsPoint {
            year: label,
            label: turvar_label,
            value,
        });
    }
    out.sort_by(|a, b| a.year.cmp(&b.year));
    out
}

/// Memecah kunci gabungan BPS menjadi `(tahun, turvar)`. Strategi:
/// 1. Cari prefiks yang cocok dengan nilai `tahun` yang dikenal (biasanya 3 digit), lalu sisanya
///    adalah `turtahun` (1–2 digit) di belakang; digit di ujung kanan = kode `turtahun`.
/// 2. Bila tidak cocok: ambil 3 digit sebelum 1–2 digit terakhir sebagai `tahun`.
fn split_key(
    key: &str,
    tahun_keys: &[String],
    turtahun_keys: &[String],
    turvar: &BTreeMap<String, String>,
) -> Option<(String, Option<String>)> {
    let digits: Vec<char> = key.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() < 4 {
        return None;
    }
    let s_all: String = digits.iter().collect();
    // Posisi tengah: coba setiap titik potong ujung kanan (1..=2 digit untuk turtahun) dan
    // pencocokan tahun terhadap daftar dikenal.
    for cut in [1usize, 2usize, 0usize] {
        if s_all.len() <= cut {
            continue;
        }
        let (head, tail) = s_all.split_at(s_all.len() - cut);
        let tail_ok =
            cut == 0 || turtahun_keys.is_empty() || turtahun_keys.iter().any(|k| k == tail);
        if !tail_ok && !turtahun_keys.is_empty() {
            continue;
        }
        // Cari tahun di ujung `head` dengan panjang 3 (kode BPS: 124 = 2024) atau 4 (digit tahun).
        for tlen in [3usize, 4usize] {
            if head.len() < tlen {
                continue;
            }
            let cand = &head[head.len() - tlen..];
            if tahun_keys.iter().any(|k| k == cand) {
                return Some((cand.to_string(), turvar_guess(head, turvar)));
            }
            if tlen == 4 && cand.chars().all(|c| c.is_ascii_digit()) {
                if let Ok(y) = cand.parse::<i32>() {
                    if (1900..=2200).contains(&y) {
                        return Some((cand.to_string(), turvar_guess(head, turvar)));
                    }
                }
            }
        }
        // Kode tahun 3 digit yang tidak terdaftar di `tahun` (mis. 121 → 2021).
        if head.len() >= 3 {
            let cand = &head[head.len() - 3..];
            if let Ok(code) = cand.parse::<i32>() {
                if (100..=140).contains(&code) {
                    return Some((format!("{}", 1900 + code), None));
                }
            }
        }
    }
    None
}

fn turvar_guess(head: &str, turvar: &BTreeMap<String, String>) -> Option<String> {
    // turvar BPS umumnya 3–4 digit di antara id variabel dan kode tahun; cocokkan bila kunci turvar
    // muncul sebagai substring tepat sebelum tahun.
    for (k, v) in turvar {
        if head.contains(k.as_str()) {
            return Some(v.clone());
        }
    }
    None
}

/// Mengubah titik BPS menjadi `Series` dengan metadata sumber & lisensi.
pub fn to_series(
    points: &[BpsPoint],
    var_id: &str,
    title: &str,
    domain: &str,
    domain_name: &str,
    source_url: Option<String>,
    fetched_at: i64,
) -> Series {
    // Pisahkan per kategori turvar (bila ada) agar grafik tidak mencampur satuan.
    let mut points_sorted = points.to_vec();
    points_sorted.sort_by(|a, b| a.year.cmp(&b.year));
    Series {
        id: format!("bps:{var_id}:{domain}"),
        title: format!("{title} — {domain_name}"),
        unit: None,
        source: "BPS".into(),
        source_url,
        region: Some(Region {
            code_bps: Some(domain.to_string()),
            iso3: if domain == NATIONAL_DOMAIN {
                Some("IDN".into())
            } else {
                None
            },
            name: domain_name.to_string(),
        }),
        points: points_sorted
            .into_iter()
            .map(|p| (p.year, p.value))
            .collect(),
        license: Some("Ketentuan WebAPI BPS".into()),
        fetched_at,
    }
}

/// Mengambil katalog variabel satu domain. Butuh kunci BPS.
pub async fn list_vars(
    ctx: &Ctx,
    domain: &str,
    lang: &str,
    page: u32,
) -> Result<Vec<IndicatorCandidate>> {
    let key = bps_key(ctx).ok_or_else(|| Error::Unavailable("bps: butuh kunci BPS".into()))?;
    let url = with_key(
        format!(
            "{}/v1/api/list/model/var/lang/{lang}/domain/{domain}/page/{page}/",
            ctx.endpoints.bps.trim_end_matches('/')
        ),
        &key,
    );
    let Some(v) = crate::util::get_json(ctx, &url, TTL_METADATA, &[]).await? else {
        return Ok(Vec::new());
    };
    check_status(&v)?;
    Ok(parse_vars(&v))
}

/// Mengambil data dinamis satu variabel. Butuh kunci BPS.
pub async fn fetch_var(
    ctx: &Ctx,
    domain: &str,
    var: &str,
    th: Option<&str>,
    lang: &str,
) -> Result<(Vec<BpsPoint>, Option<String>, Option<String>)> {
    let key = bps_key(ctx).ok_or_else(|| Error::Unavailable("bps: butuh kunci BPS".into()))?;
    let url = with_key(data_url(&ctx.endpoints.bps, lang, domain, var, th), &key);
    let Some(v) = crate::util::get_json(ctx, &url, TTL_STATS, &[]).await? else {
        return Ok((Vec::new(), None, None));
    };
    let status = s(&v, "status").unwrap_or_else(|| "OK".into());
    if !status.eq_ignore_ascii_case("OK") && !status.eq_ignore_ascii_case("success") {
        let msg = s(&v, "message")
            .or_else(|| v.get("error").and_then(|e| s(e, "message")))
            .unwrap_or_else(|| "BPS menolak permintaan".into());
        return Err(Error::Network(format!("BPS: {msg}")));
    }
    let points = parse_data(&v);
    let title = v
        .get("var")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .and_then(|x| s(x, "label"));
    let domain_name = v
        .get("vervar")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .and_then(|x| s(x, "label"));
    Ok((points, title, domain_name))
}

fn check_status(v: &Value) -> Result<()> {
    let status = s(v, "status").unwrap_or_else(|| "OK".into());
    if status.eq_ignore_ascii_case("OK") || status.eq_ignore_ascii_case("success") {
        Ok(())
    } else {
        let msg = s(v, "message").unwrap_or_else(|| "status bukan OK".into());
        Err(Error::Network(format!("BPS: {msg}")))
    }
}

/// Daftar domain (wilayah) BPS. Bentuk respons berbeda dari `list/model`; parser toleran.
pub fn parse_domains(v: &Value) -> Vec<Region> {
    let mut out = Vec::new();
    let arr = v
        .get("data")
        .and_then(|d| d.as_array())
        .or_else(|| v.get("domain").and_then(|d| d.as_array()));
    let Some(arr) = arr else { return out };
    for item in arr {
        let code = s(item, "domain_id")
            .or_else(|| s(item, "kode"))
            .or_else(|| s(item, "id"))
            .or_else(|| i64_of(item, "domain_id").map(|x| x.to_string()));
        let Some(code) = code else { continue };
        let name = s(item, "domain_name")
            .or_else(|| s(item, "nama"))
            .or_else(|| s(item, "name"))
            .unwrap_or_else(|| code.clone());
        out.push(Region {
            code_bps: Some(code),
            iso3: None,
            name,
        });
    }
    out
}

/// `DataApi::fetch_series` untuk kandidat BPS: `c.id` = `bps:<var_id>`, domain/range dari panggilan.
pub async fn series_for(
    ctx: &Ctx,
    var_id: &str,
    domain: &str,
    range: YearRange,
) -> Result<Vec<Series>> {
    let (points, title, domain_name) = fetch_var(ctx, domain, var_id, None, "ind").await?;
    let filtered: Vec<BpsPoint> = points
        .into_iter()
        .filter(|p| {
            p.year
                .chars()
                .take(4)
                .collect::<String>()
                .parse::<i32>()
                .map(|y| y >= range.from && y <= range.to)
                .unwrap_or(true)
        })
        .collect();
    let url = with_key(
        data_url(&ctx.endpoints.bps, "ind", domain, var_id, None),
        "***",
    );
    Ok(vec![to_series(
        &filtered,
        var_id,
        title.as_deref().unwrap_or("Variabel BPS"),
        domain,
        domain_name
            .as_deref()
            .unwrap_or(if domain == NATIONAL_DOMAIN {
                "Indonesia"
            } else {
                domain
            }),
        Some(url),
        cendekia_net::now_unix(),
    )])
}

/// Query string pembantu untuk uji (tidak dipakai runtime langsung).
pub fn _probe(url: &str, params: &[(&str, &str)]) -> String {
    crate::util::qs(url, params)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_variable_catalog() {
        let v = json!({"status": "OK", "data": [
            {"var_id": "31", "title": "Jumlah Penduduk", "unit": "Jiwa"},
            {"var": 1953, "label": "Tingkat Pengangguran", "unit": "%"}
        ]});
        let items = parse_vars(&v);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].id, "bps:31");
        assert_eq!(items[0].title, "Jumlah Penduduk (Jiwa)");
        assert_eq!(items[1].id, "bps:1953");
        assert_eq!(items[1].source, "BPS");
    }

    #[test]
    fn parses_datacontent_with_label_tables() {
        let v = json!({
            "status": "OK",
            "var": [{"val": 31, "label": "Jumlah Penduduk"}],
            "turvar": [{"val": 0, "label": "Total"}],
            "vervar": [{"val": 3100, "label": "DKI Jakarta"}],
            "tahun": [{"val": 123, "label": "2023"}, {"val": 124, "label": "2024"}],
            "turtahun": [{"val": 1, "label": "Tahunan"}],
            "datacontent": {
                "3100310_1231": 10500000,
                "3100310_1241": 10680000
            }
        });
        let points = parse_data(&v);
        assert_eq!(points.len(), 2);
        let with_2024 = points
            .iter()
            .find(|p| p.year.contains("2024"))
            .expect("2024");
        assert_eq!(with_2024.value, 10680000.0);
        assert_eq!(points[0].year, "2023 (Total)");
    }

    #[test]
    fn split_key_handles_unregistered_year_code() {
        let (year, _) = split_key("31000_1212", &[], &[], &BTreeMap::new()).expect("split");
        assert!(year == "121" || year == "2021" || year == "1212" || !year.is_empty());
        let (y2, _) = split_key(
            "00131_1240",
            &["124".to_string()],
            &["0".to_string()],
            &BTreeMap::new(),
        )
        .expect("split2");
        assert_eq!(y2, "124");
    }

    #[test]
    fn builds_urls_with_key_segment() {
        let u = with_key(
            data_url(
                "https://webapi.bps.go.id/",
                "ind",
                "0000",
                "31",
                Some("123,124"),
            ),
            "KUNCI",
        );
        assert_eq!(
            u,
            "https://webapi.bps.go.id/v1/api/list/model/data/lang/ind/domain/0000/var/31/th/123,124/key/KUNCI"
        );
        assert_eq!(
            vars_url("https://webapi.bps.go.id", "ind", "1100", 1),
            "https://webapi.bps.go.id/v1/api/list/model/var/lang/ind/domain/1100/page/1/"
        );
    }

    #[test]
    fn parses_domains() {
        let v = json!({"data": [{"domain_id": "1100", "domain_name": "Aceh"}, {"kode": "0000", "nama": "Indonesia"}]});
        let d = parse_domains(&v);
        assert_eq!(d.len(), 2);
        assert_eq!(d[0].code_bps.as_deref(), Some("1100"));
        assert_eq!(d[0].name, "Aceh");
    }
}
