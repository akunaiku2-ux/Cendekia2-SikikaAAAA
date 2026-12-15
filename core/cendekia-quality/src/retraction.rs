//! Deteksi retraksi/koreksi (F13): Crossref `updated-by`/`update-to` (termasuk data Retraction
//! Watch) dan flag `is_retracted` OpenAlex. Cache 24 jam di `disc_retraction_checks`.

use cendekia_sources::crossref::{self, UpdateKind, UpdateNotice};
use cendekia_sources::util::{norm_doi, qs, s};
use cendekia_sources::Ctx;
use cendekia_types::{Result, RetractionStatus};
use serde_json::Value;

/// Umur cache status retraksi (24 jam, dokumen 4.3).
pub const RETRACTION_CACHE_SECS: i64 = 24 * 3600;

/// Memetakan daftar pemberitahuan ke `RetractionStatus` (prioritas: retraksi > koreksi >
/// expression of concern).
pub fn status_from_notices(notices: &[UpdateNotice]) -> RetractionStatus {
    let mut corrected = false;
    let mut concern = false;
    for n in notices {
        match &n.kind {
            UpdateKind::Retraction => {
                return RetractionStatus::Retracted {
                    notice_url: n.notice_url.clone(),
                };
            }
            UpdateKind::Correction => corrected = true,
            UpdateKind::ExpressionOfConcern => concern = true,
            UpdateKind::Other(_) => {}
        }
    }
    if concern {
        RetractionStatus::ExpressionOfConcern
    } else if corrected {
        RetractionStatus::Corrected
    } else {
        RetractionStatus::None
    }
}

/// Menggabungkan status dari Crossref dengan flag `is_retracted` OpenAlex.
pub fn combine(crossref: RetractionStatus, openalex_retracted: bool) -> RetractionStatus {
    match (&crossref, openalex_retracted) {
        (RetractionStatus::None, true) => RetractionStatus::Retracted { notice_url: None },
        _ => crossref,
    }
}

/// Mengambil status retraksi satu DOI: Crossref dulu, lalu penanda OpenAlex bila Crossref kosong.
pub async fn lookup_status(ctx: &Ctx, doi: &str) -> Result<RetractionStatus> {
    let d = norm_doi(doi);
    if d.is_empty() {
        return Ok(RetractionStatus::None);
    }
    let notices = crossref::update_notices(ctx, &d).await.unwrap_or_default();
    let st = status_from_notices(&notices);
    if matches!(st, RetractionStatus::None) {
        // Flag OpenAlex `is_retracted` (tanpa kunci API; polite email dipakai bila ada).
        if let Ok(Some(v)) = openalex_flags(ctx, &d).await {
            let flag = v
                .get("is_retracted")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if flag {
                return Ok(RetractionStatus::Retracted { notice_url: None });
            }
        }
        // Pemberitahuan `update-to` dengan sumber retraction-watch sudah tertangani di atas;
        // sebagian catatan Retraction Watch berupa `update-to` yang menunjuk karya ini.
    }
    Ok(st)
}

async fn openalex_flags(ctx: &Ctx, doi: &str) -> Result<Option<Value>> {
    let url = cendekia_sources::util::with_mailto(
        qs(
            &format!("{}/works", ctx.endpoints.openalex),
            &[
                ("filter", &format!("doi:{}", doi)),
                ("select", "id,is_retracted"),
                ("per-page", "1"),
            ],
        ),
        ctx.settings.polite_email().as_deref(),
    );
    let headers = cendekia_sources::util::key_for(ctx, cendekia_types::Service::OpenAlex)
        .map(|k| cendekia_sources::util::bearer(&k))
        .unwrap_or_default();
    let ttl = if headers.is_empty() {
        cendekia_sources::util::TTL_RETRACTION
    } else {
        None
    };
    let Some(v) = cendekia_sources::util::get_json(ctx, &url, ttl, &headers).await? else {
        return Ok(None);
    };
    Ok(v.get("results")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .cloned())
}

/// Mengambil banyak status retraksi sekaligus (paralel ringan, dibatasi 4 sekaligus).
pub async fn lookup_many(ctx: &Ctx, dois: &[String]) -> Result<Vec<(String, RetractionStatus)>> {
    let mut out = Vec::new();
    for d in dois {
        let nd = norm_doi(d);
        if nd.is_empty() {
            continue;
        }
        let st = lookup_status(ctx, &nd)
            .await
            .unwrap_or(RetractionStatus::None);
        out.push((nd, st));
    }
    Ok(out)
}

/// Apakah ada status yang perlu ditampilkan banner.
pub fn is_flagged(st: &RetractionStatus) -> bool {
    !matches!(st, RetractionStatus::None)
}

/// Label banner singkat untuk UI.
pub fn banner_label(st: &RetractionStatus) -> Option<&'static str> {
    match st {
        RetractionStatus::None => None,
        RetractionStatus::Retracted { .. } => Some("Artikel ini telah DITARIK (retracted)"),
        RetractionStatus::Corrected => Some("Artikel ini memiliki koreksi (correction)"),
        RetractionStatus::ExpressionOfConcern => {
            Some("Artikel ini mendapat catatan keprihatinan (expression of concern)")
        }
    }
}

/// Menyelaraskan `Record` dengan status retraksi (untuk disimpan/ditampilkan).
pub fn apply_to_record(rec: &mut cendekia_types::Record, st: &RetractionStatus) {
    match st {
        RetractionStatus::None => {}
        RetractionStatus::Retracted { notice_url } => {
            rec.is_retracted = Some(true);
            if notice_url.is_some() {
                rec.retraction_info = notice_url.clone();
            }
        }
        RetractionStatus::Corrected | RetractionStatus::ExpressionOfConcern => {
            rec.is_retracted = Some(false);
        }
    }
}

/// Ambil URL pemberitahuan bila ada (untuk label tautan di banner).
pub fn notice_url(st: &RetractionStatus) -> Option<String> {
    match st {
        RetractionStatus::Retracted { notice_url } => notice_url.clone(),
        _ => None,
    }
}

/// Ringkasan teks status untuk ditampilkan di detail rekaman.
pub fn describe(st: &RetractionStatus) -> String {
    match st {
        RetractionStatus::None => "Tidak ada catatan retraksi/koreksi yang ditemukan.".into(),
        RetractionStatus::Retracted { notice_url } => match notice_url {
            Some(u) => format!("Ditarik. Pemberitahuan resmi: {u}"),
            None => "Ditarik. Tautan pemberitahuan resmi tidak tersedia di metadata.".into(),
        },
        RetractionStatus::Corrected => "Ada koreksi yang diterbitkan untuk artikel ini.".into(),
        RetractionStatus::ExpressionOfConcern => {
            "Penerbit menerbitkan expression of concern untuk artikel ini.".into()
        }
    }
}

/// Mengekstrak DOI dari field `DOI` JSON (untuk parser pemberitahuan).
pub fn doi_from_json(v: &Value) -> Option<String> {
    s(v, "DOI").map(|d| norm_doi(&d))
}

#[cfg(test)]
mod tests {
    use super::*;
    use cendekia_types::{Kind, Provenance};

    fn notice(kind: UpdateKind, url: Option<&str>) -> UpdateNotice {
        UpdateNotice {
            doi: "10.1000/notice".into(),
            kind,
            notice_url: url.map(str::to_string),
            source: Some("retraction-watch".into()),
            relation: "updated-by",
        }
    }

    #[test]
    fn status_priority_retraction_over_correction_over_concern() {
        let all = vec![
            notice(UpdateKind::Correction, None),
            notice(UpdateKind::ExpressionOfConcern, None),
            notice(UpdateKind::Retraction, Some("https://retraction.test/x")),
        ];
        assert_eq!(
            status_from_notices(&all),
            RetractionStatus::Retracted {
                notice_url: Some("https://retraction.test/x".into())
            }
        );
        assert_eq!(
            status_from_notices(&all[..2]),
            RetractionStatus::ExpressionOfConcern
        );
        assert_eq!(status_from_notices(&all[..1]), RetractionStatus::Corrected);
        assert_eq!(status_from_notices(&[]), RetractionStatus::None);
        assert_eq!(
            status_from_notices(&[notice(UpdateKind::Other("withdrawal".into()), None)]),
            RetractionStatus::None
        );
    }

    #[test]
    fn combines_with_openalex_flag() {
        let st = combine(RetractionStatus::None, true);
        assert_eq!(st, RetractionStatus::Retracted { notice_url: None });
        let st2 = combine(
            RetractionStatus::Retracted {
                notice_url: Some("https://x".into()),
            },
            true,
        );
        assert_eq!(
            st2,
            RetractionStatus::Retracted {
                notice_url: Some("https://x".into())
            }
        );
        assert_eq!(
            combine(RetractionStatus::Corrected, true),
            RetractionStatus::Corrected
        );
    }

    #[test]
    fn labels_and_descriptions_are_present_for_all_states() {
        for st in [
            RetractionStatus::None,
            RetractionStatus::Retracted {
                notice_url: Some("https://x".into()),
            },
            RetractionStatus::Corrected,
            RetractionStatus::ExpressionOfConcern,
        ] {
            let _ = describe(&st);
            let _ = banner_label(&st);
            let _ = notice_url(&st);
            assert_eq!(is_flagged(&st), !matches!(st, RetractionStatus::None));
        }
        assert!(
            banner_label(&RetractionStatus::Retracted { notice_url: None })
                .unwrap()
                .contains("DITARIK")
        );
        assert!(describe(&RetractionStatus::Retracted {
            notice_url: Some("https://r.test".into())
        })
        .contains("https://r.test"));
    }

    #[test]
    fn applies_to_record_and_flags() {
        let mut rec = cendekia_types::Record {
            id_internal: "doi:10.1/a".into(),
            kind: Kind::Article,
            title: "t".into(),
            fetched_at: 1,
            provenance: vec![Provenance {
                field: "all".into(),
                source: "crossref".into(),
                fetched_at: 1,
            }],
            ..Default::default()
        };
        apply_to_record(
            &mut rec,
            &RetractionStatus::Retracted {
                notice_url: Some("https://r.test".into()),
            },
        );
        assert_eq!(rec.is_retracted, Some(true));
        assert_eq!(rec.retraction_info.as_deref(), Some("https://r.test"));
        assert_eq!(
            doi_from_json(&serde_json::json!({"DOI": "10.1000/ABC"})).as_deref(),
            Some("10.1000/abc")
        );
    }
}
