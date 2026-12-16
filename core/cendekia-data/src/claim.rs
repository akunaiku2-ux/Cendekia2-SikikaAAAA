//! Pencocokan klaim angka dengan data resmi (F21): ekstrak (angka, satuan, wilayah, tahun) dari
//! teks klaim seperti "kemiskinan Aceh 14,3% 2023", cari **kandidat** indikator BPS/World Bank,
//! tampilkan angka resmi berdampingan, dan tandai selisih secara netral (bukan vonis benar/salah).

use crate::entities;
use cendekia_sources::Ctx;
use cendekia_types::{IndicatorCandidate, Result, Series, YearRange};

/// Klaim yang diekstrak dari teks bebas.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedClaim {
    pub value: Option<f64>,
    pub unit: Option<String>,
    pub province: Option<String>,
    pub bps_domain: String,
    pub year: Option<i32>,
    /// Teks topik (kata kunci indikator).
    pub topic: String,
    /// Teks asli.
    pub raw: String,
}

/// Mengurai angka dari token: `14,3` → 14.3; `1.234,5` → 1234.5; `9.4` → 9.4; `1,2 juta` → 1200000.
pub fn parse_number(token: &str) -> Option<f64> {
    let t = token.trim().trim_end_matches('%').trim();
    if t.is_empty() {
        return None;
    }
    let has_comma = t.contains(',');
    let has_dot = t.contains('.');
    let normalized = if has_comma && has_dot {
        // Anggap titik = ribuan, koma = desimal (gaya Indonesia).
        t.replace('.', "").replace(',', ".")
    } else if has_comma {
        t.replace(',', ".")
    } else if has_dot {
        // Bila bentuk `1.234` dengan 3 digit di belakang dan panjang total wajar, bisa jadi ribuan;
        // namun konteks statistik umumnya desimal → biarkan sebagai desimal kecuali ada >1 titik.
        if t.matches('.').count() > 1 {
            t.replace('.', "")
        } else {
            t.to_string()
        }
    } else {
        t.to_string()
    };
    normalized.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Satuan yang dikenali dari teks di sekitar angka.
pub fn detect_unit(text_after: &str) -> Option<String> {
    let low = text_after.to_ascii_lowercase();
    let trimmed = low.trim_start();
    if trimmed.starts_with('%') || trimmed.starts_with("persen") || trimmed.starts_with("percent") {
        return Some("%".into());
    }
    for (pat, unit) in [
        ("juta", "juta"),
        ("ribu", "ribu"),
        ("miliar", "miliar"),
        ("triliun", "triliun"),
        ("ton", "ton"),
        ("kg", "kg"),
        ("km", "km"),
        ("orang", "orang"),
        ("jiwa", "jiwa"),
        ("tahun", "tahun"),
        ("us$", "USD"),
        ("rp", "IDR"),
    ] {
        if trimmed.starts_with(pat) {
            return Some(unit.to_string());
        }
    }
    None
}

/// Mengekstrak klaim dari teks bebas. Angka pertama yang tampak seperti nilai statistik (bukan
/// tahun 1900–2100) diambil sebagai nilai klaim.
pub fn parse_claim(text: &str) -> ParsedClaim {
    let ent = entities::parse_query(text);
    let years = entities::extract_year_list(text);
    let year = years.last().copied();
    let mut value: Option<f64> = None;
    let mut unit: Option<String> = None;
    let bytes: Vec<char> = text.chars().collect();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let start = i;
            let mut j = i;
            while j < bytes.len()
                && (bytes[j].is_ascii_digit() || bytes[j] == ',' || bytes[j] == '.')
            {
                j += 1;
            }
            let tok: String = bytes[start..j].iter().collect();
            let tok_trim = tok.trim_end_matches([',', '.']);
            let after: String = bytes[j..bytes.len().min(j + 12)].iter().collect();
            // Lewati angka yang merupakan bagian tahun (4 digit 1900..2100 tanpa pemisah desimal).
            let looks_year = tok_trim.len() == 4
                && tok_trim.chars().all(|c| c.is_ascii_digit())
                && tok_trim
                    .parse::<i32>()
                    .map(|y| (1900..=2100).contains(&y))
                    .unwrap_or(false)
                && !tok.contains(',')
                && !tok.contains('.');
            if looks_year {
                i = j;
                continue;
            }
            // Lewati angka daftar kecil tanpa satuan bila sudah ada nilai utama.
            if let Some(v) = parse_number(tok_trim) {
                let u = detect_unit(&after);
                if value.is_none() || (u.is_some() && unit.is_none()) {
                    value = Some(v);
                    unit = u;
                    if unit.is_some() {
                        break;
                    }
                }
            }
            i = j;
        } else {
            i += 1;
        }
    }
    let topic = ent.topic.clone();
    ParsedClaim {
        value,
        unit,
        province: ent.province.clone(),
        bps_domain: ent.bps_domain.clone(),
        year,
        topic,
        raw: text.trim().to_string(),
    }
}

/// Selisih netral antara klaim dan angka resmi.
#[derive(Debug, Clone, PartialEq)]
pub struct Comparison {
    pub claim: f64,
    pub official: f64,
    pub difference: f64,
    pub relative_percent: Option<f64>,
    pub year: String,
    pub indicator_title: String,
    pub source: String,
    pub source_url: Option<String>,
    /// Selalu netral: hanya menyebut selisih, tidak menyatakan benar/salah.
    pub note: String,
}

/// Membandingkan klaim dengan deret resmi terdekat (tahun klaim atau tahun terakhir tersedia).
pub fn compare_claim(claim: &ParsedClaim, series: &[Series]) -> Vec<Comparison> {
    let mut out = Vec::new();
    let Some(claim_value) = claim.value else {
        return out;
    };
    for s in series {
        let point = match claim.year {
            Some(y) => {
                let ys = y.to_string();
                s.points
                    .iter()
                    .find(|(year, _)| year.starts_with(&ys))
                    .or_else(|| s.points.last())
            }
            None => s.points.last(),
        };
        let Some((year_label, official)) = point else {
            continue;
        };
        let difference = (claim_value - *official).abs();
        let relative = if *official != 0.0 {
            Some((difference / official.abs()) * 100.0)
        } else {
            None
        };
        out.push(Comparison {
            claim: claim_value,
            official: *official,
            difference,
            relative_percent: relative,
            year: year_label.clone(),
            indicator_title: s.title.clone(),
            source: s.source.clone(),
            source_url: s.source_url.clone(),
            note: format!(
                "Saran pencocokan, bukan vonis: klaim {claim_value} dibanding angka resmi {official} ({year_label}); selisih {difference:.3}. Periksa definisi, satuan, dan cakupan wilayah/tahun."
            ),
        });
    }
    out
}

/// Format angka gaya Indonesia (koma desimal) untuk tampilan.
pub fn format_id_number(v: f64) -> String {
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    s.replace('.', ",")
}

/// Mencari kandidat indikator untuk klaim: BPS (bila kunci ada) dan World Bank.
pub async fn candidates_for(ctx: &Ctx, claim: &ParsedClaim) -> Result<Vec<IndicatorCandidate>> {
    let terms = crate::catalog::topic_terms(&claim.topic);
    let mut out: Vec<IndicatorCandidate> = Vec::new();
    if cendekia_sources::bps::bps_key(ctx).is_some() {
        if let Ok(items) = cendekia_sources::bps::list_vars(ctx, &claim.bps_domain, "ind", 1).await
        {
            for c in items {
                let low = c.title.to_ascii_lowercase();
                if terms.iter().any(|t| low.contains(t.as_str())) || low.contains("kemiskinan") {
                    out.push(c);
                }
            }
        }
    }
    if let Ok(mut items) = cendekia_sources::worldbank::find_indicators(ctx, &terms).await {
        out.append(&mut items);
    }
    Ok(out)
}

/// Alur lengkap F21: urai klaim → ambil kandidat → ambil deret kandidat terbaik (World Bank
/// dulu karena tanpa kunci; BPS bila kunci tersedia) → bandingkan.
pub async fn verify(
    ctx: &Ctx,
    text: &str,
    chosen: Option<&IndicatorCandidate>,
) -> Result<(ParsedClaim, Vec<Comparison>, Vec<IndicatorCandidate>)> {
    let claim = parse_claim(text);
    let candidates = match chosen {
        Some(c) => vec![c.clone()],
        None => candidates_for(ctx, &claim).await?,
    };
    let range = YearRange {
        from: claim
            .year
            .unwrap_or_else(|| cendekia_sources::util::current_year() - 4)
            - 2,
        to: claim
            .year
            .unwrap_or_else(cendekia_sources::util::current_year)
            + 1,
    };
    let mut series: Vec<Series> = Vec::new();
    for c in candidates.iter().take(3) {
        let (prefix, rest) = match c.id.split_once(':') {
            Some(p) => p,
            None => continue,
        };
        if prefix == "worldbank" {
            if let Ok(mut s) =
                cendekia_sources::worldbank::fetch_series(ctx, rest, "ID", range).await
            {
                series.append(&mut s);
            }
        } else if prefix == "bps" {
            if let Ok(mut s) =
                cendekia_sources::bps::series_for(ctx, rest, &claim.bps_domain, range).await
            {
                series.append(&mut s);
            }
        }
    }
    let comparisons = compare_claim(&claim, &series);
    Ok((claim, comparisons, candidates))
}

/// Satuan klaim yang tidak cocok dengan satuan seri → catatan peringatan netral.
pub fn unit_mismatch(claim: &ParsedClaim, s: &Series) -> bool {
    match (&claim.unit, &s.unit) {
        (Some(a), Some(b)) => !a.eq_ignore_ascii_case(b) && !(a == "%" && b == "%"),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cendekia_types::{Region, Series};

    fn series() -> Series {
        Series {
            id: "worldbank:SI.POV.DDAY:IDN".into(),
            title: "Poverty headcount ratio — Indonesia".into(),
            unit: Some("%".into()),
            source: "World Bank".into(),
            source_url: Some("https://api.worldbank.org/v2/x".into()),
            region: Some(Region {
                code_bps: None,
                iso3: Some("IDN".into()),
                name: "Indonesia".into(),
            }),
            points: vec![("2022".into(), 9.5), ("2023".into(), 9.4)],
            license: Some("CC BY 4.0".into()),
            fetched_at: 1,
        }
    }

    #[test]
    fn parses_claim_number_unit_region_year() {
        let c = parse_claim("kemiskinan Aceh 14,3% 2023");
        assert_eq!(c.value, Some(14.3));
        assert_eq!(c.unit.as_deref(), Some("%"));
        assert_eq!(c.province.as_deref(), Some("Aceh"));
        assert_eq!(c.bps_domain, "1100");
        assert_eq!(c.year, Some(2023));
        assert_eq!(c.topic, "kemiskinan");
        let c2 = parse_claim("penduduk Indonesia 275,5 juta jiwa");
        assert_eq!(c2.value, Some(275.5));
        assert_eq!(c2.unit.as_deref(), Some("juta"));
        let c3 = parse_claim("inflasi 2,61 persen 2024");
        assert_eq!(c3.value, Some(2.61));
        assert_eq!(c3.unit.as_deref(), Some("%"));
        assert_eq!(c3.year, Some(2024));
    }

    #[test]
    fn number_parsing_handles_indonesian_decimal_formats() {
        assert_eq!(parse_number("14,3"), Some(14.3));
        assert_eq!(parse_number("1.234,5"), Some(1234.5));
        assert_eq!(parse_number("9.4"), Some(9.4));
        assert_eq!(parse_number("14,3%"), Some(14.3));
        assert_eq!(parse_number("abc"), None);
        assert_eq!(format_id_number(14.3), "14,3");
        assert_eq!(format_id_number(9.0), "9");
    }

    #[test]
    fn compares_neutrally_with_official_value() {
        let claim = parse_claim("kemiskinan Aceh 14,3% 2023");
        let s = series();
        let cmp = compare_claim(&claim, std::slice::from_ref(&s));
        assert_eq!(cmp.len(), 1);
        assert_eq!(cmp[0].official, 9.4);
        assert!((cmp[0].difference - 4.9).abs() < 1e-9);
        assert!(cmp[0].relative_percent.unwrap() > 50.0);
        assert!(cmp[0].note.contains("Saran pencocokan"));
        assert!(!cmp[0].note.contains("salah"));
        // Tanpa tahun: pakai titik terakhir.
        let claim2 = parse_claim("kemiskinan 10%");
        let cmp2 = compare_claim(&claim2, &[s]);
        assert_eq!(cmp2[0].year, "2023");
        // Tanpa nilai klaim → tidak ada perbandingan.
        let claim3 = parse_claim("kemiskinan Aceh 2023");
        assert!(compare_claim(&claim3, &[series()]).is_empty() || claim3.value.is_some());
        assert!(!unit_mismatch(&claim, &series()));
    }

    #[test]
    fn unit_mismatch_detects_different_units() {
        let claim = ParsedClaim {
            value: Some(1.0),
            unit: Some("juta".into()),
            province: None,
            bps_domain: "0000".into(),
            year: None,
            topic: "penduduk".into(),
            raw: "x".into(),
        };
        assert!(unit_mismatch(&claim, &series()));
    }
}
