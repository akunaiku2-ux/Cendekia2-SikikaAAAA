//! Logika peta koroplet (F49) tanpa data: pencocokan kode wilayah BPS ↔ batas geoBoundaries,
//! klasifikasi nilai (kuantil / interval sama), dan legenda. Data poligon dibangun `tools/geo`.

use std::collections::{BTreeMap, HashMap};

/// Palet sekuensial 5 kelas (ColorBrewer Blues). Atribusi wajib ditampilkan di layar peta.
pub const PALETTE: [&str; 5] = ["#eff3ff", "#bdd7e7", "#6baed6", "#3182bd", "#08519c"];
pub const MAX_CLASSES: usize = PALETTE.len();

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scheme {
    Quantile,
    EqualInterval,
}

/// Nama wilayah ternormalisasi: huruf kecil, tanpa awalan administratif, tanpa tanda baca.
pub fn normalize_name(name: &str) -> String {
    let lower = name.to_lowercase();
    let mut s: String = lower
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    for prefix in ["kabupaten ", "kota administrasi ", "kota ", "kab "] {
        if let Some(rest) = s.trim_start().strip_prefix(prefix) {
            s = rest.to_string();
            break;
        }
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct MatchReport {
    /// Kode BPS → id poligon.
    pub matched: BTreeMap<String, String>,
    /// Kode BPS yang tidak punya padanan.
    pub unmatched: Vec<String>,
    /// Nama ternormalisasi yang cocok lebih dari satu poligon dan tidak diatasi override.
    pub ambiguous: Vec<String>,
}

/// Mencocokkan `(kode, nama)` BPS dengan `(id poligon, nama)` geoBoundaries.
/// `overrides` (dari `data/kode_wilayah_override.csv`) didahulukan dan tidak pernah ambigu.
pub fn match_regions(
    bps: &[(String, String)],
    polygons: &[(String, String)],
    overrides: &HashMap<String, String>,
) -> MatchReport {
    let mut by_name: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for (id, name) in polygons {
        by_name.entry(normalize_name(name)).or_default().push(id);
    }
    let mut report = MatchReport::default();
    for (code, name) in bps {
        if let Some(id) = overrides.get(code) {
            report.matched.insert(code.clone(), id.clone());
            continue;
        }
        match by_name.get(&normalize_name(name)).map(Vec::as_slice) {
            Some([only]) => {
                report.matched.insert(code.clone(), (*only).to_string());
            }
            Some(many) if many.len() > 1 => report.ambiguous.push(normalize_name(name)),
            _ => report.unmatched.push(code.clone()),
        }
    }
    report.ambiguous.sort();
    report.ambiguous.dedup();
    report
}

/// Batas atas setiap kelas (panjang = `classes`, nilai terakhir = maksimum).
pub fn breaks(values: &[f64], classes: usize, scheme: Scheme) -> Vec<f64> {
    let classes = classes.clamp(1, MAX_CLASSES);
    let mut v: Vec<f64> = values.iter().copied().filter(|x| x.is_finite()).collect();
    if v.is_empty() {
        return Vec::new();
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = v.len();
    match scheme {
        Scheme::Quantile => (0..classes)
            .map(|k| v[((k + 1) * n).div_ceil(classes).max(1) - 1])
            .collect(),
        Scheme::EqualInterval => {
            let (lo, hi) = (v[0], v[n - 1]);
            (0..classes)
                .map(|k| lo + (hi - lo) * (k + 1) as f64 / classes as f64)
                .collect()
        }
    }
}

/// Indeks kelas (0-based) untuk `value`. Nilai di atas batas terakhir masuk kelas terakhir.
pub fn class_of(value: f64, breaks: &[f64]) -> Option<usize> {
    if breaks.is_empty() || !value.is_finite() {
        return None;
    }
    Some(
        breaks
            .iter()
            .position(|&b| value <= b)
            .unwrap_or(breaks.len() - 1),
    )
}

/// Legenda: rentang `(bawah, atas)` per kelas beserta warnanya. `min` adalah nilai data terkecil.
pub fn legend(min: f64, breaks: &[f64]) -> Vec<(f64, f64, &'static str)> {
    let mut out = Vec::new();
    let mut lo = min;
    for (i, &hi) in breaks.iter().enumerate() {
        let color = PALETTE[(i * MAX_CLASSES / breaks.len().max(1)).min(MAX_CLASSES - 1)];
        out.push((lo, hi, color));
        lo = hi;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_administrative_prefixes() {
        assert_eq!(normalize_name("Kabupaten Aceh Utara"), "aceh utara");
        assert_eq!(normalize_name("KOTA Lhokseumawe"), "lhokseumawe");
        assert_eq!(normalize_name("Kab. Aceh-Besar"), "aceh besar");
    }

    #[test]
    fn matches_by_name_override_and_reports_gaps() {
        let bps = vec![
            ("1101".into(), "Kabupaten Simeulue".into()),
            ("1102".into(), "Kota Banda Aceh".into()),
            ("9999".into(), "Tidak Ada".into()),
            ("1103".into(), "Kab. Dobel".into()),
        ];
        let poly = vec![
            ("ID-AC-01".into(), "Simeulue".into()),
            ("ID-AC-02".into(), "Banda Aceh".into()),
            ("ID-X-1".into(), "Dobel".into()),
            ("ID-X-2".into(), "Dobel".into()),
        ];
        let mut ov = HashMap::new();
        ov.insert("1103".to_string(), "ID-X-2".to_string());
        let r = match_regions(&bps, &poly, &ov);
        assert_eq!(r.matched.get("1101").map(String::as_str), Some("ID-AC-01"));
        assert_eq!(r.matched.get("1103").map(String::as_str), Some("ID-X-2"));
        assert_eq!(r.unmatched, vec!["9999".to_string()]);
        assert!(r.ambiguous.is_empty());
    }

    #[test]
    fn duplicate_names_without_override_are_ambiguous() {
        let bps = vec![("1".into(), "Dobel".into())];
        let poly = vec![("a".into(), "Dobel".into()), ("b".into(), "Dobel".into())];
        let r = match_regions(&bps, &poly, &HashMap::new());
        assert_eq!(r.ambiguous, vec!["dobel".to_string()]);
        assert!(r.matched.is_empty());
    }

    #[test]
    fn quantile_and_equal_interval_breaks() {
        let vals = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0];
        assert_eq!(breaks(&vals, 2, Scheme::Quantile), vec![5.0, 10.0]);
        assert_eq!(breaks(&vals, 2, Scheme::EqualInterval), vec![5.5, 10.0]);
        assert!(breaks(&[], 3, Scheme::Quantile).is_empty());
    }

    #[test]
    fn class_lookup_and_legend() {
        let b = breaks(&[0.0, 10.0], 2, Scheme::EqualInterval);
        assert_eq!(class_of(0.0, &b), Some(0));
        assert_eq!(class_of(7.0, &b), Some(1));
        assert_eq!(class_of(99.0, &b), Some(1));
        assert_eq!(class_of(f64::NAN, &b), None);
        let lg = legend(0.0, &b);
        assert_eq!(lg.len(), 2);
        assert_eq!(lg[1].0, 5.0);
    }
}
