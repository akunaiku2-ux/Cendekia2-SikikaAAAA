//! Katalog indikator F08: fan-out ke World Bank, BPS (butuh kunci), data.go.id CKAN, Zenodo,
//! DataCite, Dataverse, OSF. Mengembalikan kandidat dengan sumber yang jelas untuk dipilih
//! pengguna (tidak menebak diam-diam).

use crate::entities;
use cendekia_sources::Ctx;
use cendekia_types::{IndicatorCandidate, Result};

/// Bobot istilah topik bahasa Indonesia → kata kunci katalog (World Bank/dll. berbahasa Inggris).
pub fn topic_terms(text: &str) -> Vec<String> {
    let mut terms: Vec<String> = text
        .to_ascii_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 3)
        .map(str::to_string)
        .collect();
    let expanded = cendekia_search_free::expand(text, cendekia_types::Lang::Id);
    for t in expanded {
        if !terms.contains(&t) {
            terms.push(t);
        }
    }
    terms.truncate(6);
    terms
}

/// Ekspansi istilah tanpa bergantung crate `cendekia-search` (kamus kecil yang sama disalin di
/// `entities`? tidak — modul ini memuat kamus ringkas sendiri agar crate data mandiri).
mod cendekia_search_free {
    use cendekia_types::Lang;

    /// Kamus id→en ringkas untuk topik statistik yang lazim.
    const TERMS: &[(&str, &str)] = &[
        ("kemiskinan", "poverty"),
        ("miskin", "poverty"),
        ("pengangguran", "unemployment"),
        ("penduduk", "population"),
        ("populasi", "population"),
        ("inflasi", "inflation"),
        ("pertumbuhan", "growth"),
        ("ekonomi", "gdp economy"),
        ("pdb", "gdp"),
        ("pdrb", "gdp"),
        ("pendidikan", "education"),
        ("sekolah", "school"),
        ("kesehatan", "health"),
        ("gizi", "nutrition"),
        ("stunting", "stunting"),
        ("harapan hidup", "life expectancy"),
        ("tenaga kerja", "labor force"),
        ("petani", "agriculture"),
        ("pertanian", "agriculture"),
        ("pangan", "food"),
        ("energi", "energy"),
        ("listrik", "electricity"),
        ("air", "water"),
        ("sanitasi", "sanitation"),
        ("gender", "gender"),
        ("kelahiran", "birth"),
        ("kematian", "death mortality"),
        ("kemiskinan ekstrem", "extreme poverty"),
        ("ketimpangan", "inequality gini"),
        ("gini", "gini inequality"),
    ];

    /// Mengembalikan istilah Inggris padanan untuk teks Indonesia.
    pub fn expand(text: &str, _from: Lang) -> Vec<String> {
        let low = text.to_ascii_lowercase();
        let mut out = Vec::new();
        for (id, en) in TERMS {
            if low.contains(id) {
                for w in en.split_whitespace() {
                    if !out.iter().any(|x: &String| x == w) {
                        out.push(w.to_string());
                    }
                }
            }
        }
        out
    }
}

/// Mencari kandidat indikator di semua sumber data. Sumber yang gagal/tanpa kunci dilewati.
pub async fn find_all(ctx: &Ctx, text: &str) -> Result<Vec<IndicatorCandidate>> {
    let ent = entities::parse_query(text);
    let topic = if ent.topic.trim().is_empty() {
        text.trim().to_string()
    } else {
        ent.topic.clone()
    };
    let terms = topic_terms(&topic);
    let mut out: Vec<IndicatorCandidate> = Vec::new();

    // World Bank: pindai katalog indikator dan cocokkan judul.
    if let Ok(mut items) = cendekia_sources::worldbank::find_indicators(ctx, &terms).await {
        out.append(&mut items);
    }
    // BPS: daftar variabel domain (butuh kunci); saring secara lokal.
    if cendekia_sources::bps::bps_key(ctx).is_some() {
        if let Ok(items) = cendekia_sources::bps::list_vars(ctx, &ent.bps_domain, "ind", 1).await {
            for c in items {
                let low = c.title.to_ascii_lowercase();
                if terms.iter().any(|t| low.contains(t.as_str())) {
                    out.push(c);
                }
            }
        }
    }
    // CKAN data.go.id
    if let Ok(mut items) = cendekia_sources::ckan::find_indicators(ctx, &terms).await {
        out.append(&mut items);
    }
    // Zenodo / DataCite / Dataverse / OSF (dataset statistik).
    if let Ok(mut items) = cendekia_sources::zenodo::find_indicators(ctx, &terms).await {
        out.append(&mut items);
    }
    if let Ok(mut items) = cendekia_sources::datacite::find_indicators(ctx, &terms).await {
        out.append(&mut items);
    }
    if let Ok(mut items) = cendekia_sources::dataverse::find_indicators(ctx, &terms).await {
        out.append(&mut items);
    }
    if let Ok(mut items) = cendekia_sources::osf::find_indicators(ctx, &terms).await {
        out.append(&mut items);
    }
    // Dedup berdasarkan ID.
    let mut seen: Vec<String> = Vec::new();
    out.retain(|c| {
        if seen.contains(&c.id) {
            false
        } else {
            seen.push(c.id.clone());
            true
        }
    });
    Ok(out)
}

/// Judul kueri yang disarankan untuk layar F08 dari teks pengguna.
pub fn suggested_title(text: &str) -> String {
    let ent = entities::parse_query(text);
    match (&ent.province, ent.topic.trim().is_empty()) {
        (Some(p), false) => format!("{} — {}", ent.topic, p),
        (Some(p), true) => p.clone(),
        (None, false) => ent.topic.clone(),
        (None, true) => "Data statistik".into(),
    }
}

/// Apakah kandidat membutuhkan kunci API milik pengguna (BPS).
pub fn needs_user_key(c: &IndicatorCandidate) -> bool {
    c.id.starts_with("bps:")
}

/// Teks bantuan untuk kandidat BPS saat kunci belum diisi.
pub const BPS_KEY_HINT: &str =
    "Kandidat BPS membutuhkan kunci API WebAPI BPS milik Anda (gratis; isi di Pengaturan → Kunci & akun layanan).";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_indonesian_statistics_terms() {
        let terms = topic_terms("kemiskinan Aceh");
        assert!(terms.contains(&"poverty".to_string()));
        assert!(terms.contains(&"kemiskinan".to_string()));
        let terms2 = topic_terms("tingkat pengangguran");
        assert!(terms2.contains(&"unemployment".to_string()));
        let terms3 = topic_terms("jumlah penduduk");
        assert!(terms3.contains(&"population".to_string()));
    }

    #[test]
    fn suggests_titles_and_detects_bps_key_need() {
        assert_eq!(
            suggested_title("kemiskinan Aceh 2015-2024"),
            "kemiskinan — Aceh"
        );
        assert_eq!(suggested_title("inflasi"), "inflasi");
        let c = IndicatorCandidate {
            id: "bps:31".into(),
            title: "Penduduk".into(),
            source: "BPS".into(),
        };
        assert!(needs_user_key(&c));
        let wb = IndicatorCandidate {
            id: "worldbank:SP.POP.TOTL".into(),
            title: "Population".into(),
            source: "World Bank".into(),
        };
        assert!(!needs_user_key(&wb));
    }
}
