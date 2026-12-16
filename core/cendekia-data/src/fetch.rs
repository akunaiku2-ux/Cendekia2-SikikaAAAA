//! Pengambilan deret data untuk `DataApi::fetch_series` berdasarkan prefix ID kandidat.
//! Menyertakan metadata atribusi (sumber, tautan, lisensi, waktu ambil) di setiap `Series`.

use cendekia_sources::Ctx;
use cendekia_types::{Error, IndicatorCandidate, Result, Series, YearRange};

/// Mengambil deret untuk kandidat terpilih.
pub async fn fetch_for(
    ctx: &Ctx,
    c: &IndicatorCandidate,
    range: YearRange,
    bps_domain: &str,
) -> Result<Vec<Series>> {
    let (prefix, rest) =
        c.id.split_once(':')
            .ok_or_else(|| Error::Invalid(format!("ID kandidat tidak dikenali: {}", c.id)))?;
    match prefix {
        "worldbank" => {
            let countries = "ID;WLD";
            cendekia_sources::worldbank::fetch_series(ctx, rest, countries, range).await
        }
        "bps" => cendekia_sources::bps::series_for(ctx, rest, bps_domain, range).await,
        "ckan" => ckan_series(ctx, rest, range).await,
        "zenodo" => zenodo_series(ctx, rest).await,
        "datacite" | "dataverse" => doi_record_series(ctx, prefix, rest).await,
        "osf" => osf_series(ctx, rest).await,
        other => Err(Error::Invalid(format!(
            "sumber data tidak dikenal: {other}"
        ))),
    }
}

/// CKAN: dataset tidak memiliki deret seragam; tampilkan metadata dataset sebagai keterangan
/// (poin kosong) dengan tautan sumber agar pengguna mengunduh CSV/JSON dari portal.
async fn ckan_series(ctx: &Ctx, id: &str, range: YearRange) -> Result<Vec<Series>> {
    let Some(rec) = cendekia_sources::ckan::package_show(ctx, id).await? else {
        return Err(Error::Unavailable("dataset CKAN tidak ditemukan".into()));
    };
    let _ = range;
    Ok(vec![Series {
        id: format!("ckan:{id}"),
        title: rec.title.clone(),
        unit: None,
        source: "Portal Data (CKAN)".into(),
        source_url: rec.urls.first().cloned(),
        region: None,
        points: Vec::new(),
        license: rec.license.clone(),
        fetched_at: rec.fetched_at,
    }])
}

/// Zenodo: dataset disajikan sebagai satu seri keterangan dengan tautan unduhan.
async fn zenodo_series(ctx: &Ctx, id: &str) -> Result<Vec<Series>> {
    let Some(rec) = cendekia_sources::zenodo::get_record(ctx, id).await? else {
        return Err(Error::Unavailable("record Zenodo tidak ditemukan".into()));
    };
    Ok(vec![Series {
        id: format!("zenodo:{id}"),
        title: rec.title.clone(),
        unit: None,
        source: "Zenodo".into(),
        source_url: rec.urls.first().cloned(),
        region: None,
        points: Vec::new(),
        license: rec.license.clone(),
        fetched_at: rec.fetched_at,
    }])
}

/// DataCite/Dataverse: DOI dataset sebagai seri keterangan dengan tautan sumber.
async fn doi_record_series(ctx: &Ctx, prefix: &str, id: &str) -> Result<Vec<Series>> {
    let rec = if prefix == "datacite" {
        cendekia_sources::datacite::get_doi(ctx, id).await?
    } else {
        cendekia_sources::dataverse::get_dataset(ctx, id).await?
    };
    let Some(rec) = rec else {
        return Err(Error::Unavailable("dataset tidak ditemukan".into()));
    };
    Ok(vec![Series {
        id: format!("{prefix}:{id}"),
        title: rec.title.clone(),
        unit: None,
        source: if prefix == "datacite" {
            "DataCite".into()
        } else {
            "Dataverse".into()
        },
        source_url: rec.urls.first().cloned(),
        region: None,
        points: Vec::new(),
        license: rec.license.clone(),
        fetched_at: rec.fetched_at,
    }])
}

/// OSF: node sebagai seri keterangan.
async fn osf_series(ctx: &Ctx, id: &str) -> Result<Vec<Series>> {
    let (kind, node) = id.split_once('/').unwrap_or(("nodes", id));
    let Some(rec) = cendekia_sources::osf::get_resource(ctx, kind, node).await? else {
        return Err(Error::Unavailable("node OSF tidak ditemukan".into()));
    };
    Ok(vec![Series {
        id: format!("osf:{id}"),
        title: rec.title.clone(),
        unit: None,
        source: "OSF".into(),
        source_url: rec.urls.first().cloned(),
        region: None,
        points: Vec::new(),
        license: rec.license.clone(),
        fetched_at: rec.fetched_at,
    }])
}

/// Format CSV dari deret (kolom: seri, wilayah, tahun, nilai, satuan, sumber, lisensi, diambil).
pub fn series_csv(series: &[Series]) -> String {
    let mut out = String::from("seri,wilayah,tahun,nilai,satuan,sumber,lisensi,diambil\n");
    for s in series {
        let region = s
            .region
            .as_ref()
            .map(|r| r.name.replace(',', " "))
            .unwrap_or_default();
        for (year, value) in &s.points {
            out.push_str(&format!(
                "{},{},{},{},{},{},{},{}\n",
                csv_field(&s.title),
                csv_field(&region),
                csv_field(year),
                value,
                csv_field(s.unit.as_deref().unwrap_or("")),
                csv_field(&s.source),
                csv_field(s.license.as_deref().unwrap_or("")),
                cendekia_sources::util::iso_date(s.fetched_at),
            ));
        }
    }
    out
}

fn csv_field(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// JSON ekspor metadata + titik untuk F08.
pub fn series_json(series: &[Series]) -> Result<String> {
    serde_json::to_string_pretty(series).map_err(|e| Error::Invalid(e.to_string()))
}

/// Apakah seri memiliki titik yang bisa digrafikkan.
pub fn is_chartable(s: &Series) -> bool {
    s.points.len() >= 2
}

/// Catatan atribusi gabungan untuk ekspor.
pub fn attribution_note(series: &[Series]) -> String {
    let mut sources: Vec<String> = Vec::new();
    for s in series {
        let line = format!(
            "{} ({}; lisensi: {})",
            s.source,
            s.source_url.as_deref().unwrap_or("tanpa tautan"),
            s.license.as_deref().unwrap_or("tidak diketahui")
        );
        if !sources.contains(&line) {
            sources.push(line);
        }
    }
    format!(
        "Sumber data: {}. Diambil oleh Cendekia pada {}.",
        sources.join("; "),
        cendekia_sources::util::iso_date(cendekia_net::now_unix())
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use cendekia_types::{Region, Series};

    fn series() -> Series {
        Series {
            id: "worldbank:SI.POV.DDAY:IDN".into(),
            title: "Poverty, Indonesia".into(),
            unit: Some("%".into()),
            source: "World Bank".into(),
            source_url: Some("https://api.worldbank.org/v2/...".into()),
            region: Some(Region {
                code_bps: None,
                iso3: Some("IDN".into()),
                name: "Indonesia".into(),
            }),
            points: vec![("2021".into(), 9.7), ("2023".into(), 9.4)],
            license: Some("CC BY 4.0".into()),
            fetched_at: 1_700_000_000,
        }
    }

    #[test]
    fn csv_export_has_header_and_rows() {
        let csv = series_csv(&[series()]);
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines.len(), 3);
        assert_eq!(
            lines[0],
            "seri,wilayah,tahun,nilai,satuan,sumber,lisensi,diambil"
        );
        assert!(
            lines[1].contains("Poverty, Indonesia".trim())
                || lines[1].starts_with("\"Poverty, Indonesia\"")
        );
        assert!(lines[1].contains("2021,9.7,%"));
        assert!(lines[2].contains("2023-11-14"));
    }

    #[test]
    fn json_export_and_attribution() {
        let json = series_json(&[series()]).unwrap();
        assert!(json.contains("Poverty"));
        assert!(is_chartable(&series()));
        let mut empty = series();
        empty.points.clear();
        assert!(!is_chartable(&empty));
        let note = attribution_note(&[series()]);
        assert!(note.contains("World Bank"));
        assert!(note.contains("CC BY 4.0"));
        assert!(note.contains("Diambil oleh Cendekia"));
    }

    #[test]
    fn unknown_prefix_is_invalid() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let http = std::sync::Arc::new(
                cendekia_net::HttpClient::new(
                    cendekia_net::NetConfig::new("Cendekia/test".into()),
                    None,
                )
                .unwrap(),
            );
            let ctx = cendekia_sources::Ctx::new(
                http,
                None,
                std::sync::Arc::new(cendekia_sources::MemorySettings::default()),
            );
            let c = IndicatorCandidate {
                id: "nope:1".into(),
                title: "x".into(),
                source: "x".into(),
            };
            let r = fetch_for(
                &ctx,
                &c,
                YearRange {
                    from: 2020,
                    to: 2024,
                },
                "0000",
            )
            .await;
            assert!(r.is_err());
        });
    }

    #[test]
    fn csv_quoting_handles_commas_and_quotes() {
        assert_eq!(csv_field("a,b"), "\"a,b\"");
        assert_eq!(csv_field("a\"b"), "\"a\"\"b\"");
        assert_eq!(csv_field("plain"), "plain");
    }
}
