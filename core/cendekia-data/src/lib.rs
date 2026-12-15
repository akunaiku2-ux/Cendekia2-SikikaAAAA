//! Data dan statistik (Agen 2): `DataApi` (F08), pemetaan entitas wilayah/topik, pencocokan
//! klaim (F21), dan `DataPorter` untuk ekspor/impor/hapus domain data (F48/F49).

pub mod catalog;
pub mod claim;
pub mod entities;
pub mod fetch;
pub mod porter;

use cendekia_sources::Ctx;
use cendekia_types::{DataApi, IndicatorCandidate, Result, Series, YearRange};
use std::sync::Arc;

/// Mesin data: menyatukan katalog indikator (World Bank, BPS, CKAN, Zenodo, DataCite, Dataverse,
/// OSF) dengan pengambilan deret.
pub struct DataEngine {
    pub ctx: Arc<Ctx>,
    /// Domain BPS default (`0000` = nasional; kode provinsi 4 digit dari `Region.code_bps`).
    pub default_bps_domain: String,
}

impl DataEngine {
    pub fn new(ctx: Arc<Ctx>) -> Self {
        Self {
            ctx,
            default_bps_domain: "0000".into(),
        }
    }

    pub fn with_bps_domain(mut self, domain: &str) -> Self {
        self.default_bps_domain = domain.to_string();
        self
    }
}

#[async_trait::async_trait]
impl DataApi for DataEngine {
    async fn find_indicators(&self, text: &str) -> Result<Vec<IndicatorCandidate>> {
        catalog::find_all(&self.ctx, text).await
    }

    async fn fetch_series(&self, c: &IndicatorCandidate, range: YearRange) -> Result<Vec<Series>> {
        fetch::fetch_for(&self.ctx, c, range, &self.default_bps_domain).await
    }
}

/// Ringkasan kandidat per sumber untuk ditampilkan di UI.
pub fn group_candidates(cands: &[IndicatorCandidate]) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = Vec::new();
    for c in cands {
        if let Some(e) = out.iter_mut().find(|(s, _)| *s == c.source) {
            e.1 += 1;
        } else {
            out.push((c.source.clone(), 1));
        }
    }
    out
}

/// Memilih kandidat berdasarkan ID (`worldbank:`, `bps:`, `ckan:`, `zenodo:`, `datacite:`,
/// `dataverse:`, `osf:`).
pub fn source_of_candidate(id: &str) -> Option<&'static str> {
    let prefix = id.split(':').next()?;
    match prefix {
        "worldbank" => Some("worldbank"),
        "bps" => Some("bps"),
        "ckan" => Some("ckan"),
        "zenodo" => Some("zenodo"),
        "datacite" => Some("datacite"),
        "dataverse" => Some("dataverse"),
        "osf" => Some("osf"),
        _ => None,
    }
}

/// Kuartal tahun untuk pencarian CKAN/OSF dsb. (tidak dipakai; dipertahankan kosong).
#[cfg(test)]
mod tests {
    use super::*;
    use cendekia_types::IndicatorCandidate;

    #[test]
    fn groups_candidates_by_source() {
        let c = vec![
            IndicatorCandidate {
                id: "worldbank:SI.POV.DDAY".into(),
                title: "Poverty".into(),
                source: "World Bank".into(),
            },
            IndicatorCandidate {
                id: "worldbank:NY.GDP.MKTP.CD".into(),
                title: "GDP".into(),
                source: "World Bank".into(),
            },
            IndicatorCandidate {
                id: "bps:31".into(),
                title: "Penduduk".into(),
                source: "BPS".into(),
            },
        ];
        let g = group_candidates(&c);
        assert_eq!(
            g,
            vec![("World Bank".to_string(), 2), ("BPS".to_string(), 1)]
        );
        assert_eq!(source_of_candidate("worldbank:X"), Some("worldbank"));
        assert_eq!(source_of_candidate("bps:1"), Some("bps"));
        assert_eq!(source_of_candidate("nope:1"), None);
    }
}
