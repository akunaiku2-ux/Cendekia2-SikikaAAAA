//! Draf surel ke penulis korespondensi (F10 jalur a) — templat dua bahasa (Indonesia & Inggris),
//! `mailto:` URI builder, ekstraksi alamat dari teks lengkap Europe PMC/JATS, dan validasi alamat
//! yang diisi pengguna. Tidak pernah menelusuri halaman pribadi untuk mengambil email.

use cendekia_sources::jats;
use cendekia_sources::Ctx;
use cendekia_types::Record;

/// Surel siap kirim untuk penulis korespondensi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmailDraft {
    pub to: Option<String>,
    pub subject: String,
    pub body: String,
    /// Sumber alamat email: `jats`, `pengguna`, atau `tidak ditemukan`.
    pub address_source: String,
    /// URI `mailto:` siap dibuka.
    pub mailto: String,
}

/// Membuat isi surel dua bahasa (Indonesia lalu Inggris). Menyebut judul, DOI, dan tujuan akademik
/// secara sopan; tanpa lampiran otomatis.
pub fn email_body(rec: &Record, sender_name: Option<&str>) -> String {
    let title = rec.title.trim();
    let doi = rec.doi.as_deref().unwrap_or("-");
    let year = rec
        .year
        .map(|y| y.to_string())
        .unwrap_or_else(|| "-".into());
    let authors = rec
        .authors
        .iter()
        .take(3)
        .map(|a| a.name.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let authors = if rec.authors.len() > 3 {
        format!("{authors}, dkk.")
    } else {
        authors
    };
    let sender = sender_name.unwrap_or("").trim();
    format!(
        "Kepada Yth.\n\
         Penulis korespondensi\n\
         \n\
         Dengan hormat,\n\
         \n\
         Saya {sender} Saya sedang menelaah literatur untuk keperluan akademik (penelitian/tugas akhir). \
         Apabila memungkinkan, mohon kesediaan Bapak/Ibu untuk berbagi salinan naskah artikel berikut:\n\
         \n\
         Judul   : {title}\n\
         Penulis : {authors}\n\
         Tahun   : {year}\n\
         DOI     : {doi}\n\
         \n\
         Salinan tersebut akan saya gunakan semata-mata untuk keperluan studi dan sitasi akademik, \
         tanpa penyebaran ulang. Mohon maaf bila surel ini mengganggu waktu Bapak/Ibu. Atas perhatian \
         dan bantuannya, saya sampaikan terima kasih.\n\
         \n\
         Hormat saya,\n\
         {sender}\n\
         \n\
         ----------------------------------------\n\
         \n\
         Dear Author,\n\
         \n\
         I am currently reviewing the literature for an academic research/thesis. If possible, \
         could you kindly share a copy of the following article:\n\
         \n\
         Title   : {title}\n\
         Authors : {authors}\n\
         Year    : {year}\n\
         DOI     : {doi}\n\
         \n\
         The copy would be used solely for academic study and citation, without redistribution. \
         I apologise for any inconvenience and would be grateful for your consideration.\n\
         \n\
         Sincerely,\n\
         {sender}\n"
    )
}

/// Subjek surel: `Permintaan salinan artikel — <judul dipotong>`.
pub fn email_subject(rec: &Record) -> String {
    let t: String = rec.title.chars().take(70).collect();
    format!("Permintaan salinan artikel: {t}")
}

/// Membangun `mailto:` URI (percent-encoded) dengan alamat tujuan opsional.
pub fn build_mailto(to: Option<&str>, subject: &str, body: &str) -> String {
    let mut url = String::from("mailto:");
    if let Some(addr) = to.map(str::trim).filter(|a| is_valid_email(a)) {
        url.push_str(&cendekia_sources::util::enc(addr));
    }
    url.push('?');
    url.push_str("subject=");
    url.push_str(&cendekia_sources::util::enc(subject));
    url.push_str("&body=");
    url.push_str(&cendekia_sources::util::enc(body));
    url
}

/// Validasi ringan alamat email.
pub fn is_valid_email(raw: &str) -> bool {
    let t = raw.trim();
    let Some((user, host)) = t.split_once('@') else {
        return false;
    };
    !user.is_empty()
        && !host.is_empty()
        && host.contains('.')
        && !host.starts_with('.')
        && !host.ends_with('.')
        && !t.contains(char::is_whitespace)
        && host.len() >= 3
}

/// Memilih alamat korespondensi dari sejumlah kandidat (email di `corresp` JATS diutamakan).
pub fn pick_corresponding(candidates: &[String]) -> Option<String> {
    candidates
        .iter()
        .map(|c| c.trim().to_string())
        .find(|c| is_valid_email(c))
}

/// Draf surel: alamat dari (1) email yang diisi pengguna, (2) teks lengkap Europe PMC/JATS
/// (`corresp`), (3) `rec.urls` tidak dipakai; bila tidak ada, `to = None` dan UI meminta isian.
pub async fn email_draft(rec: &Record, user_email: Option<&str>, ctx: &Ctx) -> Option<EmailDraft> {
    let mut to: Option<String> = user_email
        .map(str::trim)
        .filter(|e| is_valid_email(e))
        .map(str::to_string);
    let mut source = if to.is_some() {
        "pengguna"
    } else {
        "tidak ditemukan"
    };
    if to.is_none() && crate::resolver::has_europepmc_id(rec) {
        if let Ok(Some(xml)) = cendekia_sources::europepmc::fulltext_xml(ctx, rec).await {
            let extracted = jats::extract(&xml);
            if let Some(addr) = pick_corresponding(&extracted.corresp_emails) {
                to = Some(addr);
                source = "jats";
            }
        }
    }
    let subject = email_subject(rec);
    let body = email_body(rec, None);
    let mailto = build_mailto(to.as_deref(), &subject, &body);
    Some(EmailDraft {
        to,
        subject,
        body,
        address_source: source.to_string(),
        mailto,
    })
}

/// Versi sinkron tanpa jaringan (untuk pratinjau UI sebelum JATS diambil).
pub fn preview_draft(rec: &Record, to: Option<&str>) -> EmailDraft {
    let subject = email_subject(rec);
    let body = email_body(rec, None);
    let mailto = build_mailto(to, &subject, &body);
    let address_source = if to.map(is_valid_email).unwrap_or(false) {
        "pengguna".into()
    } else {
        "tidak ditemukan".into()
    };
    EmailDraft {
        to: to.map(str::to_string),
        subject,
        body,
        address_source,
        mailto,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cendekia_types::{AuthorMeta, Kind, Provenance};

    fn rec() -> Record {
        Record {
            id_internal: "doi:10.1000/abc".into(),
            kind: Kind::Article,
            title: "Analisis Kredit Mikro di Aceh".into(),
            doi: Some("10.1000/abc".into()),
            year: Some(2021),
            authors: vec![AuthorMeta {
                name: "Siti Aminah".into(),
                ..Default::default()
            }],
            fetched_at: 1,
            provenance: vec![Provenance {
                field: "all".into(),
                source: "openalex".into(),
                fetched_at: 1,
            }],
            ..Default::default()
        }
    }

    #[test]
    fn draft_contains_title_doi_and_both_languages() {
        let body = email_body(&rec(), Some("Budi"));
        assert!(body.contains("Analisis Kredit Mikro di Aceh"));
        assert!(body.contains("10.1000/abc"));
        assert!(body.contains("Dengan hormat"));
        assert!(body.contains("Dear Author"));
        assert!(body.contains("Budi"));
        let subject = email_subject(&rec());
        assert!(subject.starts_with("Permintaan salinan artikel"));
        let d = preview_draft(&rec(), Some("a.author@uni.ac.id"));
        assert_eq!(d.address_source, "pengguna");
        assert!(d.mailto.starts_with("mailto:a.author%40uni.ac.id?subject="));
        assert!(d.mailto.contains("body="));
        assert!(!d.mailto.contains('\n'));
        let no_addr = preview_draft(&rec(), None);
        assert!(no_addr.mailto.starts_with("mailto:?subject="));
        assert_eq!(no_addr.address_source, "tidak ditemukan");
    }

    #[test]
    fn email_validation_and_selection() {
        assert!(is_valid_email("a.smith@uni.ac.id"));
        assert!(!is_valid_email("bukan email"));
        assert!(!is_valid_email("a@b"));
        assert!(!is_valid_email("@b.id"));
        assert!(!is_valid_email("a@b."));
        assert_eq!(
            pick_corresponding(&["bukan-email".into(), "a.smith@uni.ac.id".into()]),
            Some("a.smith@uni.ac.id".to_string())
        );
        assert!(pick_corresponding(&[]).is_none());
    }
}
