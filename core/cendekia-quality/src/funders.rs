//! Pendana dan potensi konflik kepentingan (F17): daftar pendana dari OpenAlex/Crossref,
//! ekstraksi bagian Funding & Conflict of Interest dari JATS Europe PMC, dan laporan gabungan
//! dengan kutipan asli + sumber. Tidak pernah menyimpulkan adanya konflik.

use cendekia_sources::jats::{self, JatsExtract};
use cendekia_sources::Ctx;
use cendekia_types::{Record, Result};

/// Satu pendana yang ditampilkan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunderLine {
    pub name: String,
    /// Sumber nama pendana: `openalex`, `crossref`, `europepmc`, `rekaman`.
    pub source: String,
}

/// Laporan pendana/COI untuk satu rekaman.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FundingReport {
    pub funders: Vec<FunderLine>,
    /// Kutipan bagian Funding dari JATS (asli, tanpa parafrase).
    pub funding_quote: Option<String>,
    /// Kutipan bagian Conflict of Interest dari JATS.
    pub conflict_quote: Option<String>,
    /// URL teks lengkap Europe PMC bila kutipan berasal dari sana.
    pub source_url: Option<String>,
    /// Catatan batas cakupan untuk UI.
    pub note: String,
}

impl FundingReport {
    pub fn is_empty(&self) -> bool {
        self.funders.is_empty() && self.funding_quote.is_none() && self.conflict_quote.is_none()
    }
}

/// Mengubah daftar nama menjadi `FunderLine` unik.
pub fn lines_from(names: &[String], source: &str) -> Vec<FunderLine> {
    let mut out: Vec<FunderLine> = Vec::new();
    for n in names {
        let n = n.trim();
        if n.is_empty() {
            continue;
        }
        if !out.iter().any(|l| l.name.eq_ignore_ascii_case(n)) {
            out.push(FunderLine {
                name: n.to_string(),
                source: source.to_string(),
            });
        }
    }
    out
}

/// Menggabungkan daftar pendana dari beberapa sumber (menjaga sumber pertama yang menemukan).
pub fn merge_funders(lists: Vec<Vec<FunderLine>>) -> Vec<FunderLine> {
    let mut out: Vec<FunderLine> = Vec::new();
    for list in lists {
        for l in list {
            if !out.iter().any(|x| x.name.eq_ignore_ascii_case(&l.name)) {
                out.push(l);
            }
        }
    }
    out
}

/// Menggabungkan ekstraksi JATS ke laporan.
pub fn apply_jats(report: &mut FundingReport, x: &JatsExtract) {
    if report.funding_quote.is_none() {
        report.funding_quote = x.funding.clone();
    }
    if report.conflict_quote.is_none() {
        report.conflict_quote = x.conflict.clone();
    }
}

/// Laporan lengkap untuk satu rekaman: pendana dari rekaman + OpenAlex/Crossref, lalu JATS
/// Europe PMC untuk OA.
pub async fn report(ctx: &Ctx, rec: &Record) -> Result<FundingReport> {
    let mut r = FundingReport {
        funders: lines_from(&rec.funders, "rekaman"),
        ..Default::default()
    };
    if let Some(doi) = &rec.doi {
        // Crossref `funder` (metadata resmi).
        if let Ok(Some(cr)) = cendekia_sources::crossref::get_work(ctx, doi).await {
            r.funders = merge_funders(vec![r.funders.clone(), lines_from(&cr.funders, "crossref")]);
        }
        // OpenAlex `grants`.
        if let Ok(Some(ol)) = cendekia_sources::openalex::get_work(ctx, doi).await {
            r.funders = merge_funders(vec![r.funders.clone(), lines_from(&ol.funders, "openalex")]);
        }
    }
    // JATS Europe PMC (kutipan asli bagian Funding/COI).
    let has_pmc = rec.source_ids.contains_key("pmcid")
        || rec.source_ids.keys().any(|k| k.starts_with("europepmc:"))
        || rec.urls.iter().any(|u| u.contains("europepmc.org"));
    if has_pmc {
        if let Ok(Some(xml)) = cendekia_sources::europepmc::fulltext_xml(ctx, rec).await {
            let x = jats::extract(&xml);
            apply_jats(&mut r, &x);
            if let Some(pmcid) = rec.source_ids.get("pmcid") {
                r.source_url = Some(format!("https://europepmc.org/articles/{pmcid}"));
            }
        }
    }
    r.note = if r.is_empty() {
        "Data pendana/kepentingan tidak tersedia untuk rekaman ini. Tidak berarti tidak ada konflik kepentingan; periksa artikel aslinya.".into()
    } else {
        "Fakta pendana dan pernyataan penulis ditampilkan apa adanya dari sumber; aplikasi tidak menyimpulkan ada/tidaknya konflik kepentingan.".into()
    };
    Ok(r)
}

/// Mendeteksi frasa kepentingan yang lazim (hanya untuk ikon informatif, bukan penilaian).
pub fn mentions_conflict(text: &str) -> bool {
    let low = text.to_ascii_lowercase();
    low.contains("conflict") || low.contains("competing interest") || low.contains("kepentingan")
}

/// Pendana teratas untuk ringkasan kartu.
pub fn top_funders(report: &FundingReport, limit: usize) -> Vec<String> {
    report
        .funders
        .iter()
        .take(limit)
        .map(|f| f.name.clone())
        .collect()
}

/// Pendana dari `WorkMeta` (dipakai F31/F17 saat hanya metadata OpenAlex ada).
pub fn lines_from_work_meta(meta: &cendekia_types::WorkMeta) -> Vec<FunderLine> {
    lines_from(&meta.funders, "openalex")
}

#[cfg(test)]
mod tests {
    use super::*;
    use cendekia_sources::jats::JatsExtract;

    #[test]
    fn merges_funders_deduplicated_case_insensitive() {
        let a = lines_from(&["Kemendikbud".into(), "".into()], "crossref");
        let b = lines_from(&["kemendikbud".into(), "BRIN".into()], "openalex");
        let m = merge_funders(vec![a, b]);
        assert_eq!(m.len(), 2);
        assert_eq!(m[0].name, "Kemendikbud");
        assert_eq!(m[0].source, "crossref");
        assert_eq!(m[1].name, "BRIN");
        assert_eq!(m[1].source, "openalex");
    }

    #[test]
    fn applies_jats_quotes_only_when_absent() {
        let mut r = FundingReport::default();
        apply_jats(
            &mut r,
            &JatsExtract {
                funding: Some("Grant 1".into()),
                conflict: Some("No conflict".into()),
                ..Default::default()
            },
        );
        assert_eq!(r.funding_quote.as_deref(), Some("Grant 1"));
        assert_eq!(r.conflict_quote.as_deref(), Some("No conflict"));
        apply_jats(
            &mut r,
            &JatsExtract {
                funding: Some("Lain".into()),
                ..Default::default()
            },
        );
        assert_eq!(r.funding_quote.as_deref(), Some("Grant 1"));
        assert!(!r.is_empty());
        assert!(FundingReport::default().is_empty());
    }

    #[test]
    fn conflict_mentions_and_top_funders() {
        assert!(mentions_conflict(
            "The authors declare no conflict of interest."
        ));
        assert!(mentions_conflict("COMPETING INTERESTS: none"));
        assert!(!mentions_conflict("Terima kasih kepada rekan kerja."));
        let r = FundingReport {
            funders: lines_from(&["A".into(), "B".into(), "C".into()], "openalex"),
            ..Default::default()
        };
        assert_eq!(top_funders(&r, 2), vec!["A".to_string(), "B".to_string()]);
    }
}
