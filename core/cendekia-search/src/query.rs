//! Penguraian kueri (F06/F07): NFKC → deteksi identitas langsung (DOI/ISBN/arXiv/PMID) →
//! pembersihan kata → deteksi bahasa → ekspansi lintas bahasa opsional → `QueryPlan` yang
//! dijalankan [`crate::orchestrator`].

use crate::ident;
use crate::normalize;
use cendekia_types::{Ident, Kind, Lang, Query, Sort};

/// Rencana eksekusi satu pencarian.
#[derive(Debug, Clone, PartialEq)]
pub struct QueryPlan {
    /// Kueri asli yang sudah dibersihkan (untuk ditampilkan & disimpan di riwayat).
    pub text: String,
    /// Identitas langsung yang terdeteksi di teks.
    pub idents: Vec<Ident>,
    /// Kueri teks yang diteruskan ke penyedia (tanpa token identitas mentah).
    pub search_text: String,
    /// Bahasa terdeteksi.
    pub lang: Lang,
    /// Istilah ekspansi tambahan (F06) — kosong bila `expand_cross_lang` false.
    pub expansions: Vec<String>,
    /// Filter jenis.
    pub kinds: Vec<Kind>,
    pub year_from: Option<i32>,
    pub year_to: Option<i32>,
    pub oa_only: bool,
    pub sort: Sort,
    pub page: u32,
    pub page_size: u32,
    /// Apakah kueri berupa identitas murni (langsung `lookup`, tanpa pencarian teks).
    pub ident_only: bool,
}

impl QueryPlan {
    /// `Query` untuk penyedia dengan teks kueri pengganti (dipakai untuk varian ekspansi).
    pub fn provider_query(&self, text: &str, providers: Option<Vec<String>>) -> Query {
        Query {
            text: text.to_string(),
            kinds: self.kinds.clone(),
            year_from: self.year_from,
            year_to: self.year_to,
            lang: Some(lang_code(self.lang).to_string()),
            oa_only: self.oa_only,
            providers,
            expand_cross_lang: false,
            sort: self.sort,
            page: self.page,
            page_size: self.page_size,
        }
    }
}

/// Kode bahasa ISO 639-1 (`id`/`en`) untuk penyedia yang memfilter bahasa.
pub fn lang_code(l: Lang) -> &'static str {
    match l {
        Lang::Id => "id",
        Lang::En => "en",
    }
}

/// Menyusun rencana dari `Query`.
pub fn plan(q: &Query) -> QueryPlan {
    let cleaned = normalize::clean_query_text(&q.text);
    let idents = ident::detect_ident(&cleaned);
    // Buang token identitas dari teks pencarian agar penyedia tidak mencari DOI sebagai kata.
    let mut search_text = cleaned.clone();
    for id in &idents {
        search_text = strip_token(&search_text, &id.value);
    }
    let search_text = search_text.split_whitespace().collect::<Vec<_>>().join(" ");
    let ident_only = !idents.is_empty() && search_text.trim().is_empty();
    let lang = if search_text.trim().is_empty() {
        Lang::Id
    } else {
        normalize::detect_lang(&search_text)
    };
    let page = q.page.max(1);
    let page_size = if q.page_size == 0 {
        20
    } else {
        q.page_size.min(50)
    };
    let expansions = if q.expand_cross_lang && !search_text.trim().is_empty() {
        let ex = normalize::expand_terms(&search_text, lang);
        if ex.is_empty() {
            // Deteksi bahasa bisa meleset untuk teks pendek ("kemiskinan Aceh" dinilai En karena
            // kata "Aceh" bukan penanda); coba arah sebaliknya sebelum menyerah.
            let other = match lang {
                Lang::Id => Lang::En,
                Lang::En => Lang::Id,
            };
            normalize::expand_terms(&search_text, other)
        } else {
            ex
        }
    } else {
        Vec::new()
    };
    QueryPlan {
        text: cleaned,
        idents,
        search_text,
        lang,
        expansions,
        kinds: q.kinds.clone(),
        year_from: q.year_from,
        year_to: q.year_to,
        oa_only: q.oa_only,
        sort: q.sort,
        page,
        page_size,
        ident_only,
    }
}

fn strip_token(hay: &str, needle: &str) -> String {
    if needle.is_empty() {
        return hay.to_string();
    }
    let lower_hay = hay.to_ascii_lowercase();
    let lower_needle = needle.to_ascii_lowercase();
    let mut out = String::new();
    let mut rest = lower_hay.as_str();
    let mut orig_rest = hay;
    while let Some(pos) = rest.find(&lower_needle) {
        let end = pos + lower_needle.len();
        out.push_str(&orig_rest[..pos]);
        out.push(' ');
        rest = &rest[end..];
        orig_rest = &orig_rest[end..];
    }
    out.push_str(orig_rest);
    out
}

/// Teks kueri untuk penyedia: gabungan teks asli + istilah ekspansi (OR implisit sebagian besar
/// penyedia). Ekspansi hanya ditambahkan ke satu varian kueri agar hasil asli tetap dominan
/// di RRF.
pub fn expanded_query_text(plan: &QueryPlan) -> Option<String> {
    if plan.expansions.is_empty() {
        return None;
    }
    let extra = plan.expansions.join(" ");
    Some(format!("{} {}", plan.search_text, extra).trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use cendekia_types::Query;

    fn base_query(text: &str) -> Query {
        Query {
            text: text.to_string(),
            kinds: vec![],
            year_from: None,
            year_to: None,
            lang: None,
            oa_only: false,
            providers: None,
            expand_cross_lang: false,
            sort: Sort::Relevance,
            page: 0,
            page_size: 0,
        }
    }

    #[test]
    fn plans_plain_indonesian_query() {
        let p = plan(&base_query("  Analisis  kredit mikro di Aceh "));
        assert_eq!(p.text, "Analisis kredit mikro di Aceh");
        assert_eq!(p.search_text, "Analisis kredit mikro di Aceh");
        assert_eq!(p.lang, Lang::Id);
        assert!(p.idents.is_empty());
        assert!(!p.ident_only);
        assert_eq!(p.page, 1);
        assert_eq!(p.page_size, 20);
        assert!(p.expansions.is_empty());
    }

    #[test]
    fn detects_doi_only_query() {
        let p = plan(&base_query("10.1000/ABC.123"));
        assert!(p.ident_only);
        assert_eq!(p.idents.len(), 1);
        assert_eq!(p.idents[0].value, "10.1000/abc.123");
        assert_eq!(p.search_text, "");
    }

    #[test]
    fn removes_identity_tokens_from_search_text() {
        let p = plan(&base_query("doi 10.1000/abc kredit mikro"));
        assert!(!p.ident_only);
        assert_eq!(p.search_text, "doi kredit mikro");
        assert_eq!(p.idents.len(), 1);
    }

    #[test]
    fn expansion_is_opt_in() {
        let mut q = base_query("kemiskinan Aceh");
        q.expand_cross_lang = true;
        let p = plan(&q);
        assert!(p.expansions.contains(&"poverty".to_string()));
        let exp = expanded_query_text(&p).expect("expanded");
        assert!(exp.starts_with("kemiskinan Aceh"));
        assert!(exp.contains("poverty"));
        let mut off = base_query("kemiskinan Aceh");
        off.expand_cross_lang = false;
        assert!(plan(&off).expansions.is_empty());
        assert!(expanded_query_text(&plan(&off)).is_none());
    }

    #[test]
    fn page_size_is_clamped_and_lang_code_maps() {
        let mut q = base_query("x");
        q.page_size = 500;
        assert_eq!(plan(&q).page_size, 50);
        assert_eq!(lang_code(Lang::Id), "id");
        assert_eq!(lang_code(Lang::En), "en");
    }
}
