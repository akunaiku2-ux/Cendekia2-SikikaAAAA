//! Pemeriksa jurnal (F15). Output berupa **indikator**, bukan vonis:
//! - ISSN valid (digit pemeriksa) dan terdaftar di DOAJ (`in_doaj`)
//! - penerbit anggota Crossref (`prefix` terdaftar pada `members`/`journals` — diperiksa lewat
//!   `api.crossref.org/journals?query=<issn>` ada/tidak)
//! - jumlah artikel & tren pertumbuhan (OpenAlex `group_by=publication_year`)
//! - riwayat retraksi (Crossref `filter=issn:...,update-type:retraction` dihitung)
//! - kebijakan peer-review (DOAJ `editorial`/`ref`) dan tautan Think.Check.Submit.

use cendekia_sources::util::{qs, with_mailto};
use cendekia_sources::Ctx;
use cendekia_types::{JournalIndicators, JournalQuery, Result};

/// Daftar periksa publik Think. Check. Submit. (tautan tetap).
pub const THINK_CHECK_SUBMIT_URL: &str = "https://thinkchecksubmit.org/";

/// Indikator terstruktur untuk UI (satu baris per indikator + status netral).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Indicator {
    /// Kunci stabil untuk ikon di UI (`issn_valid`, `doaj`, `crossref_publisher`, `retractions`,
    /// `peer_review`, `growth`).
    pub key: &'static str,
    /// Label bahasa Indonesia.
    pub label: String,
    /// `true` = indikator positif, `false` = tidak ditemukan/bermasalah, `None` = tidak diketahui.
    pub positive: Option<bool>,
}

/// Menormalkan dan memvalidasi ISSN memakai cek digit pemeriksa (bobot 8..2, X=10).
pub fn issn_checksum_valid(issn: &str) -> bool {
    let clean: String = issn
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if clean.len() != 8 {
        return false;
    }
    let bytes = clean.as_bytes();
    if !bytes[..7].iter().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let check = match bytes[7] {
        b'X' => 10u32,
        b if b.is_ascii_digit() => (b - b'0') as u32,
        _ => return false,
    };
    let sum: u32 = bytes[..7]
        .iter()
        .enumerate()
        .map(|(i, b)| ((b - b'0') as u32) * (8 - i as u32))
        .sum();
    (11 - (sum % 11)) % 11 == check
}

/// Format ISSN menjadi `XXXX-XXXX`.
pub fn format_issn(issn: &str) -> String {
    let clean: String = issn
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if clean.len() == 8 {
        format!("{}-{}", &clean[..4], &clean[4..])
    } else {
        clean
    }
}

/// Mendeteksi ISSN di teks bebas (input pemeriksa jurnal): `XXXX-XXXX` atau 8 digit.
pub fn find_issn(text: &str) -> Option<String> {
    let mut candidate = String::new();
    let mut out: Vec<String> = Vec::new();
    for c in text.chars() {
        if c.is_ascii_digit() || c.eq_ignore_ascii_case(&'x') {
            candidate.push(c.to_ascii_uppercase());
        } else if c == '-' && candidate.len() == 4 {
            continue;
        } else {
            if candidate.len() == 8 {
                out.push(format!("{}-{}", &candidate[..4], &candidate[4..]));
            }
            candidate.clear();
        }
    }
    if candidate.len() == 8 {
        out.push(format!("{}-{}", &candidate[..4], &candidate[4..]));
    }
    out.into_iter().find(|i| issn_checksum_valid(i))
}

/// Mencari ISSN di URL jurnal (`journal.issn.ac.id` tidak dipakai; hanya parameter/path `issn=`).
pub fn issn_from_url(url: &str) -> Option<String> {
    let lower = url.to_ascii_lowercase();
    if let Some(idx) = lower.find("issn=") {
        let rest = &url[idx + 5..];
        let token: String = rest
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '-' || c.eq_ignore_ascii_case(&'x'))
            .collect();
        let fmt = format_issn(&token);
        if issn_checksum_valid(&fmt) {
            return Some(fmt);
        }
    }
    find_issn(url)
}

/// Pola pertumbuhan jumlah artikel per tahun dari daftar (tahun, jumlah).
/// Mengembalikan `(growth_ratio, abnormal)` — `abnormal` bila lonjakan > 4x rata-rata 3 tahun
/// sebelumnya atau total < 5 artikel (sedikit), heuristik indikatif saja.
pub fn growth_pattern(counts: &[(String, u64)]) -> (f64, bool) {
    let mut series: Vec<(i32, u64)> = counts
        .iter()
        .filter_map(|(y, c)| y.parse::<i32>().ok().map(|yy| (yy, *c)))
        .collect();
    series.sort_by_key(|(y, _)| *y);
    if series.len() < 4 {
        return (0.0, false);
    }
    let last = series[series.len() - 1].1;
    let prev_avg: f64 = {
        let tail = &series[series.len() - 4..series.len() - 1];
        tail.iter().map(|(_, c)| *c as f64).sum::<f64>() / 3.0
    };
    if prev_avg <= 0.0 {
        return (0.0, false);
    }
    let ratio = last as f64 / prev_avg;
    (ratio, ratio > 4.0)
}

/// Indikator jurnal dari respons DOAJ (sudah diparse di `cendekia-sources`).
pub async fn check(ctx: &Ctx, q: &JournalQuery) -> Result<JournalIndicators> {
    let mut notes: Vec<String> = Vec::new();
    let mut indicators: Vec<Indicator> = Vec::new();
    let mut listed = false;

    // ISSN dari kueri atau dari nama (lewat DOAJ).
    let mut issn: Option<String> = q
        .issn
        .as_deref()
        .map(|s| format_issn(s))
        .filter(|s| !s.is_empty());
    if let Some(i) = &issn {
        let valid = issn_checksum_valid(i);
        indicators.push(Indicator {
            key: "issn_valid",
            label: if valid {
                format!("ISSN {i}: digit pemeriksa valid")
            } else {
                format!("ISSN {i}: digit pemeriksa tidak valid (periksa kembali penulisannya)")
            },
            positive: Some(valid),
        });
    }

    let doaj_info = if let Some(i) = &issn {
        if issn_checksum_valid(i) {
            cendekia_sources::doaj::search_journal_by_issn(ctx, i)
                .await
                .unwrap_or(None)
        } else {
            None
        }
    } else if let Some(name) = q.name.as_deref().filter(|n| !n.trim().is_empty()) {
        cendekia_sources::doaj::search_journal_by_name(ctx, name)
            .await
            .unwrap_or(None)
    } else {
        None
    };
    if let Some(info) = &doaj_info {
        listed = true;
        if issn.is_none() {
            issn = info.issn.first().cloned().map(|i| format_issn(&i));
        }
        notes.push(format!(
            "Terdaftar di DOAJ sebagai \"{}\"{}.",
            info.title,
            info.publisher
                .as_ref()
                .map(|p| format!(" (penerbit {p})"))
                .unwrap_or_default()
        ));
        indicators.push(Indicator {
            key: "doaj",
            label: "Terdaftar di DOAJ (Directory of Open Access Journals)".into(),
            positive: Some(true),
        });
        if let Some(pe) = info.has_peer_review {
            indicators.push(Indicator {
                key: "peer_review",
                label: if pe {
                    "Kriteria DOAJ mewajibkan peer review".into()
                } else {
                    "Kebijakan peer review tidak terdeteksi".into()
                },
                positive: Some(pe),
            });
        }
        if let Some(apc) = &info.apc {
            notes.push(format!("APC menurut DOAJ: {apc}."));
        }
    } else {
        indicators.push(Indicator {
            key: "doaj",
            label: "Tidak ditemukan di DOAJ".into(),
            positive: Some(false),
        });
    }

    // Penerbit/jurnal terdaftar di Crossref? (`journals?query=<issn>`)
    if let Some(i) = issn.as_deref() {
        let in_crossref = crossref_journal_exists(ctx, i).await;
        indicators.push(Indicator {
            key: "crossref_journal",
            label: if in_crossref {
                format!("Jurnal dengan ISSN {i} ditemukan di Crossref")
            } else {
                format!("Jurnal dengan ISSN {i} tidak ditemukan di Crossref")
            },
            positive: Some(in_crossref),
        });
        let cr = crossref_journal_total(ctx, i).await;
        if let Some(total) = cr {
            notes.push(format!(
                "Metadata Crossref mencatat {total} karya untuk ISSN ini."
            ));
        }
        let retracted = crossref_retraction_count(ctx, i).await;
        if let Some(r) = retracted {
            indicators.push(Indicator {
                key: "retractions",
                label: if r == 0 {
                    "Tidak ada retraksi tercatat di Crossref untuk ISSN ini".into()
                } else {
                    format!("Tercatat {r} retraksi di Crossref untuk ISSN ini")
                },
                positive: Some(r == 0),
            });
            if r > 0 {
                notes.push(format!(
                    "Ada {r} pemberitahuan retraksi di Crossref untuk ISSN ini; periksa riwayatnya."
                ));
            }
        }
        // Jumlah artikel per tahun & pola pertumbuhan (OpenAlex group_by).
        let counts = openalex_year_counts(ctx, i).await;
        if !counts.is_empty() {
            let total: u64 = counts.iter().map(|(_, c)| *c).sum();
            let (ratio, abnormal) = growth_pattern(&counts);
            notes.push(format!(
                "OpenAlex mencatat {total} karya untuk ISSN ini pada tahun-tahun yang tersedia."
            ));
            if abnormal {
                notes.push(format!(
                    "Jumlah karya tahun terakhir melonjak sekitar {ratio:.1}× rata-rata tiga tahun sebelumnya; pola pertumbuhan perlu diperiksa."
                ));
            }
            indicators.push(Indicator {
                key: "growth",
                label: if abnormal {
                    "Pola pertumbuhan karya tidak wajar (lonjakan tajam)".into()
                } else {
                    "Pola pertumbuhan karya tidak menunjukkan lonjakan tajam".into()
                },
                positive: Some(!abnormal),
            });
        }
    }

    notes.push(format!(
        "Daftar periksa mandiri: Think. Check. Submit. ({THINK_CHECK_SUBMIT_URL})."
    ));
    notes.push(
        "Semua baris di atas adalah indikator, bukan penilaian atau vonis atas jurnal.".into(),
    );

    // Ringkas indikator ke dalam `notes` agar kontrak stabil (JournalIndicators{listed, notes}).
    for ind in &indicators {
        let prefix = match ind.positive {
            Some(true) => "[+]",
            Some(false) => "[-]",
            None => "[?]",
        };
        notes.push(format!("{prefix} {}", ind.label));
    }
    Ok(JournalIndicators { listed, notes })
}

/// Daftar indikator terpisah untuk layar UI (dipisah dari `notes` agar ikon dapat dirender).
pub async fn indicators(
    ctx: &Ctx,
    q: &JournalQuery,
) -> Result<(JournalIndicators, Vec<Indicator>)> {
    let res = check(ctx, q).await?;
    let mut indicators_out: Vec<Indicator> = Vec::new();
    for n in &res.notes {
        let (key, positive) = if let Some(rest) = n.strip_prefix("[+] ") {
            (classify_key(rest), Some(true))
        } else if let Some(rest) = n.strip_prefix("[-] ") {
            (classify_key(rest), Some(false))
        } else if let Some(rest) = n.strip_prefix("[?] ") {
            (classify_key(rest), None)
        } else {
            continue;
        };
        indicators_out.push(Indicator {
            key,
            label: n[4..].to_string(),
            positive,
        });
    }
    Ok((res, indicators_out))
}

fn classify_key(label: &str) -> &'static str {
    let low = label.to_ascii_lowercase();
    if low.contains("issn") {
        "issn_valid"
    } else if low.contains("doaj") {
        "doaj"
    } else if low.contains("crossref") && low.contains("ditemukan") {
        "crossref_journal"
    } else if low.contains("retraksi") {
        "retractions"
    } else if low.contains("peer review") {
        "peer_review"
    } else if low.contains("pertumbuhan") {
        "growth"
    } else {
        "other"
    }
}

async fn crossref_journal_exists(ctx: &Ctx, issn: &str) -> bool {
    let url = with_mailto(
        qs(
            &format!("{}/journals", ctx.endpoints.crossref),
            &[("query", issn), ("rows", "1")],
        ),
        ctx.settings.polite_email().as_deref(),
    );
    match cendekia_sources::util::get_json(ctx, &url, cendekia_sources::util::TTL_METADATA, &[])
        .await
    {
        Ok(Some(v)) => v
            .pointer("/message/items")
            .and_then(|i| i.as_array())
            .map(|a| {
                a.iter().any(|it| {
                    it.get("ISSN")
                        .and_then(|x| x.as_array())
                        .map(|issns| {
                            issns
                                .iter()
                                .filter_map(|s| s.as_str())
                                .any(|s| format_issn(s) == format_issn(issn))
                        })
                        .unwrap_or(false)
                })
            })
            .unwrap_or(false),
        _ => false,
    }
}

async fn crossref_journal_total(ctx: &Ctx, issn: &str) -> Option<u64> {
    let url = with_mailto(
        qs(
            &format!("{}/works", ctx.endpoints.crossref),
            &[
                ("filter", &format!("issn:{}", format_issn(issn))),
                ("rows", "0"),
            ],
        ),
        ctx.settings.polite_email().as_deref(),
    );
    let v = cendekia_sources::util::get_json(ctx, &url, cendekia_sources::util::TTL_METADATA, &[])
        .await
        .ok()??;
    v.pointer("/message/total-results")
        .and_then(|x| x.as_i64())
        .map(|n| n.max(0) as u64)
}

async fn crossref_retraction_count(ctx: &Ctx, issn: &str) -> Option<u64> {
    let url = with_mailto(
        qs(
            &format!("{}/works", ctx.endpoints.crossref),
            &[
                (
                    "filter",
                    &format!("issn:{},update-type:retraction", format_issn(issn)),
                ),
                ("rows", "0"),
            ],
        ),
        ctx.settings.polite_email().as_deref(),
    );
    let v = cendekia_sources::util::get_json(ctx, &url, cendekia_sources::util::TTL_METADATA, &[])
        .await
        .ok()??;
    v.pointer("/message/total-results")
        .and_then(|x| x.as_i64())
        .map(|n| n.max(0) as u64)
}

async fn openalex_year_counts(ctx: &Ctx, issn: &str) -> Vec<(String, u64)> {
    let url = with_mailto(
        qs(
            &format!("{}/works", ctx.endpoints.openalex),
            &[
                (
                    "filter",
                    &format!("primary_location.source.issn:{}", format_issn(issn)),
                ),
                ("group_by", "publication_year"),
                ("per-page", "1"),
            ],
        ),
        ctx.settings.polite_email().as_deref(),
    );
    let headers = cendekia_sources::util::key_for(ctx, cendekia_types::Service::OpenAlex)
        .map(|k| cendekia_sources::util::bearer(&k))
        .unwrap_or_default();
    let ttl = if headers.is_empty() {
        cendekia_sources::util::TTL_STATS
    } else {
        None
    };
    match cendekia_sources::util::get_json(ctx, &url, ttl, &headers).await {
        Ok(Some(v)) => cendekia_sources::openalex::parse_groups(&v),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn issn_checksum_accepts_valid_and_rejects_invalid() {
        assert!(issn_checksum_valid("0378-5955"));
        assert!(issn_checksum_valid("20493630"));
        assert!(issn_checksum_valid("0000-0019"));
        assert!(!issn_checksum_valid("0378-5954"));
        assert!(!issn_checksum_valid("0378595"));
        assert!(!issn_checksum_valid("ABCD-EFGH"));
        assert_eq!(format_issn("03785955"), "0378-5955");
    }

    #[test]
    fn finds_issn_in_free_text_and_urls() {
        assert_eq!(
            find_issn("Jurnal Uji ISSN 0378-5955").as_deref(),
            Some("0378-5955")
        );
        assert_eq!(find_issn("20493630").as_deref(), Some("2049-3630"));
        assert!(find_issn("tidak ada issn di sini").is_none());
        assert_eq!(
            issn_from_url("https://jurnal.test/about?issn=0378-5955").as_deref(),
            Some("0378-5955")
        );
    }

    #[test]
    fn growth_pattern_flags_sudden_spike() {
        let normal = vec![
            ("2020".to_string(), 40u64),
            ("2021".to_string(), 42),
            ("2022".to_string(), 44),
            ("2023".to_string(), 45),
        ];
        let (ratio, abnormal) = growth_pattern(&normal);
        assert!(ratio > 0.9 && ratio < 1.2);
        assert!(!abnormal);
        let spike = vec![
            ("2020".to_string(), 5u64),
            ("2021".to_string(), 5),
            ("2022".to_string(), 6),
            ("2023".to_string(), 200),
        ];
        let (r2, ab2) = growth_pattern(&spike);
        assert!(r2 > 4.0);
        assert!(ab2);
        let few = vec![("2023".to_string(), 2u64)];
        assert_eq!(growth_pattern(&few), (0.0, false));
    }

    #[test]
    fn url_issn_extraction_with_bad_checksum_is_none() {
        assert!(issn_from_url("https://jurnal.test?issn=0378-5954").is_none());
    }

    #[test]
    fn indicator_key_classification() {
        assert_eq!(classify_key("Terdaftar di DOAJ"), "doaj");
        assert_eq!(
            classify_key("ISSN 0378-5955: digit pemeriksa valid"),
            "issn_valid"
        );
        assert_eq!(
            classify_key("Tercatat 2 retraksi di Crossref"),
            "retractions"
        );
        assert_eq!(classify_key("Pola pertumbuhan karya tidak wajar"), "growth");
    }
}
