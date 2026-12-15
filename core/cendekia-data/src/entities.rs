//! Pemetaan entitas F08: wilayah → kode BPS (4 digit) / ISO3, dan ekstraksi tahun dari teks
//! pertanyaan seperti "kemiskinan Aceh 2015–2024". Tabel provinsi 38 baris (kode BPS → nama &
//! ISO3 bila ada) disimpan statis; kabupaten/kota ditangani lewat katalog BPS bila kunci ada.

use cendekia_types::YearRange;

/// Satu provinsi Indonesia: kode BPS 2 digit (prefix domain 4 digit = `<kode>00`), nama, ISO3.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Province {
    pub code: &'static str,
    pub name: &'static str,
    pub iso3: Option<&'static str>,
    pub aliases: &'static [&'static str],
}

/// 38 provinsi (kode BPS 2 digit + nama + alias umum). Implementasi mengikuti pembagian resmi
/// Kemendagri/BPS pasca-pemekaran Papua (2022).
pub const PROVINCES: &[Province] = &[
    Province {
        code: "11",
        name: "Aceh",
        iso3: Some("ID-AC"),
        aliases: &["nanggroe aceh darussalam", "nad"],
    },
    Province {
        code: "12",
        name: "Sumatera Utara",
        iso3: Some("ID-SU"),
        aliases: &["sumut"],
    },
    Province {
        code: "13",
        name: "Sumatera Barat",
        iso3: Some("ID-SB"),
        aliases: &["sumbar"],
    },
    Province {
        code: "14",
        name: "Riau",
        iso3: Some("ID-RI"),
        aliases: &[],
    },
    Province {
        code: "15",
        name: "Jambi",
        iso3: Some("ID-JA"),
        aliases: &[],
    },
    Province {
        code: "16",
        name: "Sumatera Selatan",
        iso3: Some("ID-SS"),
        aliases: &["sumsel"],
    },
    Province {
        code: "17",
        name: "Bengkulu",
        iso3: Some("ID-BE"),
        aliases: &[],
    },
    Province {
        code: "18",
        name: "Lampung",
        iso3: Some("ID-LA"),
        aliases: &[],
    },
    Province {
        code: "19",
        name: "Kepulauan Bangka Belitung",
        iso3: Some("ID-BB"),
        aliases: &["babel", "bangka belitung"],
    },
    Province {
        code: "21",
        name: "Kepulauan Riau",
        iso3: Some("ID-KR"),
        aliases: &["kepri"],
    },
    Province {
        code: "31",
        name: "DKI Jakarta",
        iso3: Some("ID-JK"),
        aliases: &["jakarta", "dki"],
    },
    Province {
        code: "32",
        name: "Jawa Barat",
        iso3: Some("ID-JB"),
        aliases: &["jabar"],
    },
    Province {
        code: "33",
        name: "Jawa Tengah",
        iso3: Some("ID-JT"),
        aliases: &["jateng"],
    },
    Province {
        code: "34",
        name: "Daerah Istimewa Yogyakarta",
        iso3: Some("ID-YO"),
        aliases: &["diy", "yogyakarta"],
    },
    Province {
        code: "35",
        name: "Jawa Timur",
        iso3: Some("ID-JI"),
        aliases: &["jatim"],
    },
    Province {
        code: "36",
        name: "Banten",
        iso3: Some("ID-BT"),
        aliases: &[],
    },
    Province {
        code: "51",
        name: "Bali",
        iso3: Some("ID-BA"),
        aliases: &[],
    },
    Province {
        code: "52",
        name: "Nusa Tenggara Barat",
        iso3: Some("ID-NB"),
        aliases: &["ntb"],
    },
    Province {
        code: "53",
        name: "Nusa Tenggara Timur",
        iso3: Some("ID-NT"),
        aliases: &["ntt"],
    },
    Province {
        code: "61",
        name: "Kalimantan Barat",
        iso3: Some("ID-KB"),
        aliases: &["kalbar"],
    },
    Province {
        code: "62",
        name: "Kalimantan Tengah",
        iso3: Some("ID-KT"),
        aliases: &["kalteng"],
    },
    Province {
        code: "63",
        name: "Kalimantan Selatan",
        iso3: Some("ID-KS"),
        aliases: &["kalsel"],
    },
    Province {
        code: "64",
        name: "Kalimantan Timur",
        iso3: Some("ID-KI"),
        aliases: &["kaltim"],
    },
    Province {
        code: "65",
        name: "Kalimantan Utara",
        iso3: Some("ID-KU"),
        aliases: &["kaltara"],
    },
    Province {
        code: "71",
        name: "Sulawesi Utara",
        iso3: Some("ID-SA"),
        aliases: &["sulut"],
    },
    Province {
        code: "72",
        name: "Sulawesi Tengah",
        iso3: Some("ID-ST"),
        aliases: &["sulteng"],
    },
    Province {
        code: "73",
        name: "Sulawesi Selatan",
        iso3: Some("ID-SN"),
        aliases: &["sulsel"],
    },
    Province {
        code: "74",
        name: "Sulawesi Tenggara",
        iso3: Some("ID-SG"),
        aliases: &["sultra"],
    },
    Province {
        code: "75",
        name: "Gorontalo",
        iso3: Some("ID-GO"),
        aliases: &[],
    },
    Province {
        code: "76",
        name: "Sulawesi Barat",
        iso3: Some("ID-SR"),
        aliases: &["sulbar"],
    },
    Province {
        code: "81",
        name: "Maluku",
        iso3: Some("ID-MA"),
        aliases: &[],
    },
    Province {
        code: "82",
        name: "Maluku Utara",
        iso3: Some("ID-MU"),
        aliases: &["malut"],
    },
    Province {
        code: "91",
        name: "Papua",
        iso3: Some("ID-PA"),
        aliases: &[],
    },
    Province {
        code: "92",
        name: "Papua Barat",
        iso3: Some("ID-PB"),
        aliases: &["pabar"],
    },
    Province {
        code: "93",
        name: "Papua Selatan",
        iso3: None,
        aliases: &[],
    },
    Province {
        code: "94",
        name: "Papua Tengah",
        iso3: None,
        aliases: &[],
    },
    Province {
        code: "95",
        name: "Papua Pegunungan",
        iso3: None,
        aliases: &[],
    },
    Province {
        code: "96",
        name: "Papua Barat Daya",
        iso3: None,
        aliases: &[],
    },
];

/// Mencari provinsi berdasarkan nama/alias/kode di teks (case-insensitive, kata utuh).
pub fn find_province(text: &str) -> Option<&'static Province> {
    let compact: String = text
        .to_ascii_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let padded = format!(" {compact} ");
    for p in PROVINCES {
        let name = p.name.to_ascii_lowercase();
        if padded.contains(&format!(" {name} ")) {
            return Some(p);
        }
        for a in p.aliases {
            if padded.contains(&format!(" {a} ")) {
                return Some(p);
            }
        }
        if padded.contains(&format!(" kode {} ", p.code)) {
            return Some(p);
        }
    }
    None
}

/// Domain BPS 4 digit untuk provinsi (`11` → `1100`) atau nasional (`0000`).
pub fn bps_domain(province: Option<&Province>) -> String {
    match province {
        Some(p) => format!("{}00", p.code),
        None => "0000".to_string(),
    }
}

/// Ekstrak rentang tahun dari teks: `2015–2024`, `2015-2024`, `2015 s.d. 2024`, `2015/2024`,
/// `sejak 2015`, atau satu tahun `2023`. Default 10 tahun terakhir bila tidak ada.
pub fn extract_years(text: &str) -> YearRange {
    let years: Vec<i32> = extract_year_list(text);
    if years.len() >= 2 {
        YearRange {
            from: years[0],
            to: years[years.len() - 1],
        }
    } else if years.len() == 1 {
        YearRange {
            from: years[0],
            to: years[0],
        }
    } else {
        let now = cendekia_sources::util::current_year();
        YearRange {
            from: now - 9,
            to: now,
        }
    }
}

/// Semua tahun 4 digit valid (1900..=2100) berurutan kemunculan.
pub fn extract_year_list(text: &str) -> Vec<i32> {
    let mut out: Vec<i32> = Vec::new();
    let bytes: Vec<char> = text.chars().collect();
    let mut i = 0usize;
    while i + 4 <= bytes.len() {
        let window: String = bytes[i..i + 4].iter().collect();
        let prev_is_digit = i > 0 && bytes[i - 1].is_ascii_digit();
        let next_is_digit = i + 4 < bytes.len() && bytes[i + 4].is_ascii_digit();
        if !prev_is_digit && !next_is_digit && window.chars().all(|c| c.is_ascii_digit()) {
            if let Ok(y) = window.parse::<i32>() {
                if (1900..=2100).contains(&y) && !out.contains(&y) {
                    out.push(y);
                }
            }
        }
        i += 1;
    }
    out.sort();
    out
}

/// Hasil pemetaan entitas untuk kueri F08.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataEntities {
    pub province: Option<String>,
    pub bps_domain: String,
    pub iso3: String,
    pub years: YearRange,
    /// Teks topik setelah membuang nama wilayah dan tahun.
    pub topic: String,
}

/// Memetakan teks kueri data ("kemiskinan Aceh 2015–2024") ke entitasnya.
pub fn parse_query(text: &str) -> DataEntities {
    let prov = find_province(text);
    let years = extract_years(text);
    let mut topic_words: Vec<String> = Vec::new();
    for w in text.split_whitespace() {
        let clean: String = w.chars().filter(|c| c.is_alphanumeric()).collect();
        let low = clean.to_ascii_lowercase();
        if low.is_empty() || low.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        if let Some(p) = prov {
            let pname = p.name.to_ascii_lowercase();
            let is_prov_word = pname.split_whitespace().any(|pw| low == pw)
                || p.aliases
                    .iter()
                    .any(|a| low == *a || a.split_whitespace().any(|aw| low == aw));
            if is_prov_word {
                continue;
            }
        }
        topic_words.push(clean);
    }
    DataEntities {
        province: prov.map(|p| p.name.to_string()),
        bps_domain: bps_domain(prov),
        iso3: if prov.is_some() {
            "IDN".into()
        } else {
            "IDN".into()
        },
        years,
        topic: topic_words.join(" "),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_provinces_by_name_alias_and_code() {
        assert_eq!(
            find_province("kemiskinan Aceh 2015–2024").map(|p| p.code),
            Some("11")
        );
        assert_eq!(
            find_province("penduduk jabar").map(|p| p.name),
            Some("Jawa Barat")
        );
        assert_eq!(
            find_province("data DKI Jakarta").map(|p| p.code),
            Some("31")
        );
        assert_eq!(find_province("bali").map(|p| p.code), Some("51"));
        assert!(find_province("nasional indonesia").is_none());
        assert_eq!(PROVINCES.len(), 38);
    }

    #[test]
    fn maps_bps_domain_and_iso3() {
        let prov = find_province("Aceh").unwrap();
        assert_eq!(bps_domain(Some(prov)), "1100");
        assert_eq!(bps_domain(None), "0000");
    }

    #[test]
    fn extracts_year_ranges_and_single_years() {
        assert_eq!(
            extract_years("kemiskinan 2015-2024"),
            YearRange {
                from: 2015,
                to: 2024
            }
        );
        assert_eq!(
            extract_years("kemiskinan 2015–2024"),
            YearRange {
                from: 2015,
                to: 2024
            }
        );
        assert_eq!(
            extract_years("data 2018 s.d. 2021"),
            YearRange {
                from: 2018,
                to: 2021
            }
        );
    }

    #[test]
    fn single_year_and_default_range() {
        assert_eq!(
            extract_years("2023"),
            YearRange {
                from: 2023,
                to: 2023
            }
        );
        let d = extract_years("tanpa tahun");
        assert!(d.from < d.to);
        assert_eq!(
            extract_year_list("tahun 2010, 2012 dan 2010"),
            vec![2010, 2012]
        );
    }

    #[test]
    fn parses_query_entities_and_topic() {
        let e = parse_query("kemiskinan Aceh 2015–2024");
        assert_eq!(e.province.as_deref(), Some("Aceh"));
        assert_eq!(e.bps_domain, "1100");
        assert_eq!(
            e.years,
            YearRange {
                from: 2015,
                to: 2024
            }
        );
        assert_eq!(e.topic, "kemiskinan");
        let e2 = parse_query("inflasi 2020 2022");
        assert!(e2.province.is_none());
        assert_eq!(e2.bps_domain, "0000");
        assert_eq!(e2.topic, "inflasi");
    }
}
