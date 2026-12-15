//! World Bank Indicators API v2 (`api.worldbank.org/v2`): daftar indikator, pencarian indikator,
//! dan deret data `country/{codes}/indicator/{id}?format=json&date=from:to`. Tanpa kunci.

use crate::util::{i64_of, qs, s, TTL_METADATA, TTL_STATS};
use crate::Ctx;
use cendekia_types::{Error, IndicatorCandidate, Region, Result, Series, YearRange};
use serde_json::Value;

/// Satu baris data World Bank.
#[derive(Debug, Clone, PartialEq)]
pub struct WbObservation {
    pub country_iso3: Option<String>,
    pub country_name: String,
    pub year: String,
    pub value: Option<f64>,
    pub unit: Option<String>,
}

/// Respons World Bank adalah array dua elemen: `[meta, rows]`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WbPage {
    pub total: u64,
    pub pages: u64,
    pub page: u64,
    pub indicator_title: Option<String>,
    pub rows: Vec<WbObservation>,
}

/// Mengurai respons data indikator.
pub fn parse_indicator_response(v: &Value) -> Result<WbPage> {
    let arr = v
        .as_array()
        .ok_or_else(|| Error::Invalid("respons World Bank bukan array".into()))?;
    if arr.len() < 2 {
        return Err(Error::Invalid("respons World Bank tidak lengkap".into()));
    }
    let meta = &arr[0];
    let mut page = WbPage {
        total: i64_of(meta, "total").unwrap_or(0).max(0) as u64,
        pages: i64_of(meta, "pages").unwrap_or(0).max(0) as u64,
        page: i64_of(meta, "page").unwrap_or(1).max(1) as u64,
        indicator_title: None,
        rows: Vec::new(),
    };
    if let Some(rows) = arr[1].as_array() {
        for r in rows {
            let ind = r.get("indicator").and_then(|i| s(i, "value"));
            if page.indicator_title.is_none() {
                page.indicator_title = ind;
            }
            let country = r.get("country").cloned().unwrap_or(Value::Null);
            page.rows.push(WbObservation {
                country_iso3: s(r, "countryiso3code").or_else(|| s(&country, "id")),
                country_name: s(&country, "value").unwrap_or_default(),
                year: s(r, "date").unwrap_or_default(),
                value: r.get("value").and_then(Value::as_f64),
                unit: s(r, "unit"),
            });
        }
    }
    Ok(page)
}

/// Mengubah halaman World Bank menjadi `Series` per negara (hanya titik non-null).
pub fn to_series(
    page: &WbPage,
    indicator_id: &str,
    source_url: Option<String>,
    fetched_at: i64,
) -> Vec<Series> {
    use std::collections::BTreeMap;
    let mut by_country: BTreeMap<String, Vec<(String, f64)>> = BTreeMap::new();
    let mut iso: BTreeMap<String, String> = BTreeMap::new();
    for row in &page.rows {
        let Some(val) = row.value else { continue };
        if row.year.is_empty() {
            continue;
        }
        by_country
            .entry(row.country_name.clone())
            .or_default()
            .push((row.year.clone(), val));
        if let Some(code) = &row.country_iso3 {
            iso.insert(row.country_name.clone(), code.clone());
        }
    }
    let title = page
        .indicator_title
        .clone()
        .unwrap_or_else(|| indicator_id.to_string());
    by_country
        .into_iter()
        .map(|(name, mut points)| {
            points.sort_by(|a, b| a.0.cmp(&b.0));
            Series {
                id: format!(
                    "worldbank:{indicator_id}:{}",
                    iso.get(&name).cloned().unwrap_or_default()
                ),
                title: format!("{title} — {name}"),
                unit: page.rows.iter().find_map(|r| r.unit.clone()),
                source: "World Bank".into(),
                source_url: source_url.clone(),
                region: Some(Region {
                    code_bps: None,
                    iso3: iso.get(&name).cloned(),
                    name,
                }),
                points,
                license: Some("CC BY 4.0".into()),
                fetched_at,
            }
        })
        .collect()
}

/// Daftar indikator (`/indicator?format=json&per_page=...`).
pub async fn list_indicators(ctx: &Ctx, page: u32) -> Result<Vec<IndicatorCandidate>> {
    let url = qs(
        &format!("{}/v2/indicator", ctx.endpoints.worldbank),
        &[
            ("format", "json"),
            ("per_page", "100"),
            ("page", &page.max(1).to_string()),
        ],
    );
    let Some(v) = crate::util::get_json(ctx, &url, TTL_METADATA, &[]).await? else {
        return Ok(Vec::new());
    };
    Ok(parse_indicators(&v))
}

pub fn parse_indicators(v: &Value) -> Vec<IndicatorCandidate> {
    let mut out = Vec::new();
    let rows = v
        .as_array()
        .and_then(|a| a.get(1))
        .and_then(Value::as_array);
    let Some(rows) = rows else { return out };
    for r in rows {
        let Some(id) = s(r, "id") else { continue };
        let title = s(r, "name").unwrap_or_else(|| id.clone());
        out.push(IndicatorCandidate {
            id: format!("worldbank:{id}"),
            title,
            source: "World Bank".into(),
        });
    }
    out
}

/// Mencari indikator berdasarkan kata kunci lewat `qterm` (pencarian teks API) atau penyaringan lokal
/// daftar indikator per topik. World Bank tidak punya endpoint pencarian teks bebas di `/indicator`,
/// jadi beberapa halaman dipindai dan dicocokkan pada judul.
pub async fn find_indicators(ctx: &Ctx, terms: &[String]) -> Result<Vec<IndicatorCandidate>> {
    let mut hits: Vec<IndicatorCandidate> = Vec::new();
    for page in 1..=3 {
        let url = qs(
            &format!("{}/v2/indicator", ctx.endpoints.worldbank),
            &[
                ("format", "json"),
                ("per_page", "200"),
                ("page", &page.to_string()),
            ],
        );
        let Some(v) = crate::util::get_json(ctx, &url, TTL_METADATA, &[]).await? else {
            break;
        };
        let items = parse_indicators(&v);
        if items.is_empty() {
            break;
        }
        for c in items {
            let low = c.title.to_ascii_lowercase();
            let score = terms.iter().filter(|t| low.contains(t.as_str())).count();
            if score > 0 && !hits.iter().any(|h| h.id == c.id) {
                hits.push(c);
            }
        }
        if page >= 3 {
            break;
        }
    }
    Ok(hits)
}

/// Mengambil deret data satu indikator untuk negara (`ID` = Indonesia, `WLD` = dunia) dan rentang tahun.
pub async fn fetch_series(
    ctx: &Ctx,
    indicator_id: &str,
    countries: &str,
    range: YearRange,
) -> Result<Vec<Series>> {
    let date = format!("{}:{}", range.from, range.to);
    let url = qs(
        &format!(
            "{}/v2/country/{}/indicator/{}",
            ctx.endpoints.worldbank,
            crate::util::enc(countries),
            crate::util::enc(indicator_id)
        ),
        &[("format", "json"), ("date", &date), ("per_page", "1000")],
    );
    let Some(v) = crate::util::get_json(ctx, &url, TTL_STATS, &[]).await? else {
        return Ok(Vec::new());
    };
    let page = parse_indicator_response(&v)?;
    Ok(to_series(
        &page,
        indicator_id,
        Some(url),
        cendekia_net::now_unix(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_indicator_rows_and_builds_series() {
        let v = json!([
            {"page": 1, "pages": 1, "per_page": 50, "total": 2},
            [
                {"indicator": {"id": "SI.POV.DDAY", "value": "Poverty headcount ratio"},
                 "country": {"id": "ID", "value": "Indonesia"}, "countryiso3code": "IDN",
                 "date": "2023", "value": 9.4, "unit": "%"},
                {"indicator": {"id": "SI.POV.DDAY", "value": "Poverty headcount ratio"},
                 "country": {"id": "ID", "value": "Indonesia"}, "countryiso3code": "IDN",
                 "date": "2022", "value": null, "unit": "%"},
                {"indicator": {"id": "SI.POV.DDAY", "value": "Poverty headcount ratio"},
                 "country": {"id": "ID", "value": "Indonesia"}, "countryiso3code": "IDN",
                 "date": "2021", "value": 9.7, "unit": "%"}
            ]
        ]);
        let page = parse_indicator_response(&v).expect("page");
        assert_eq!(page.total, 2);
        assert_eq!(page.rows.len(), 3);
        assert_eq!(
            page.indicator_title.as_deref(),
            Some("Poverty headcount ratio")
        );
        let series = to_series(&page, "SI.POV.DDAY", Some("https://x".into()), 7);
        assert_eq!(series.len(), 1);
        assert_eq!(
            series[0].region.as_ref().unwrap().iso3.as_deref(),
            Some("IDN")
        );
        assert_eq!(
            series[0].points,
            vec![("2021".to_string(), 9.7), ("2023".to_string(), 9.4)]
        );
        assert_eq!(series[0].license.as_deref(), Some("CC BY 4.0"));
    }

    #[test]
    fn parses_indicator_catalog() {
        let v = json!([{"page": 1}, [{"id": "NY.GDP.MKTP.CD", "name": "GDP (current US$)"}]]);
        let items = parse_indicators(&v);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].id, "worldbank:NY.GDP.MKTP.CD");
        assert_eq!(items[0].source, "World Bank");
    }
}
