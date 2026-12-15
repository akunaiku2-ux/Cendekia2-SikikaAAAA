//! Normalisasi NFKC, tokenisasi, stemming ringan id/en, deteksi bahasa, dan ekspansi istilah
//! lintas bahasa (F06). Pemeriksaan bahasa & padanan istilah memakai daftar stopword + kamus
//! kecil statis, bukan layanan luar (H3: tanpa server pemilik).

use cendekia_types::Lang;
use unicode_normalization::UnicodeNormalization;

/// Normalisasi NFKC lalu lowercase dan rapatkan spasi. Tanda baca dipertahankan untuk pola
/// identitas; pembersihan tanda baca dilakukan saat tokenisasi.
pub fn nfkc(input: &str) -> String {
    let norm: String = input.nfkc().collect();
    norm.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Normalisasi ringan untuk tampilan kunci dedup judul: NFKC, lowercase, hanya huruf/digit/spasi.
pub fn fold_title(title: &str) -> String {
    let n = nfkc(title).to_lowercase();
    let cleaned: String = n
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Tokenisasi (huruf/digit Unicode, NFKC, lowercase), minimal panjang 1.
pub fn tokenize(input: &str) -> Vec<String> {
    let n = nfkc(input).to_lowercase();
    n.split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .collect()
}

/// Daftar stopword id+en (gabungan; untuk kueri cukup dibuang).
const STOPWORDS: &[&str] = &[
    "the",
    "and",
    "for",
    "with",
    "from",
    "that",
    "this",
    "into",
    "about",
    "study",
    "research",
    "analysis",
    "paper",
    "article",
    "journal",
    "yang",
    "dan",
    "untuk",
    "dengan",
    "dari",
    "pada",
    "dalam",
    "terhadap",
    "tentang",
    "sebuah",
    "adalah",
    "akan",
    "atau",
    "oleh",
    "sebagai",
    "serta",
    "penelitian",
    "analisis",
    "studi",
    "jurnal",
    "artikel",
    "mengenai",
    "di",
    "ke",
    "of",
    "in",
    "on",
    "a",
    "an",
    "to",
    "is",
    "are",
    "by",
    "as",
    "at",
];

pub fn is_stopword(t: &str) -> bool {
    STOPWORDS.contains(&t)
}

/// Token bermakna untuk pencarian/indeks (tanpa stopword, panjang ≥ 3) — dipakai FTS5 dan kueri.
pub fn content_tokens(input: &str) -> Vec<String> {
    tokenize(input)
        .into_iter()
        .filter(|t| t.len() >= 3 && !is_stopword(t))
        .map(|t| stem_id(&t))
        .collect()
}

/// Stemming ringan bahasa Indonesia: buang satu akhiran umum (nya/kan/an/lah/kah/pun/i) bila
/// sisa ≥ 4 karakter. Tidak membuang awalan agar token tetap cocok dengan judul dan FTS5.
pub fn stem_id(token: &str) -> String {
    let mut t = token.to_string();
    for suf in ["nya", "kan", "an", "lah", "kah", "pun", "i"] {
        if t.len() > suf.len() + 3 && t.ends_with(suf) {
            t.truncate(t.len() - suf.len());
            break;
        }
    }
    t
}

/// Deteksi bahasa sederhana: hitung stopword id vs en; default `Id` bila seri (pasar utama Indonesia)
/// kecuali teks memakai karakter Latin non-Indonesia mencolok.
pub fn detect_lang(text: &str) -> Lang {
    let tokens = tokenize(text);
    if tokens.is_empty() {
        return Lang::Id;
    }
    let id_markers = [
        "yang",
        "dan",
        "untuk",
        "dengan",
        "dari",
        "pada",
        "dalam",
        "terhadap",
        "adalah",
        "akan",
        "atau",
        "oleh",
        "sebagai",
        "serta",
        "tidak",
        "dapat",
        "ini",
        "itu",
        "karena",
        "penelitian",
        "analisis",
        "tentang",
        "mengenai",
        "kepada",
        "bagi",
        "secara",
        "harus",
        "bisa",
        "juga",
    ];
    let en_markers = [
        "the", "and", "for", "with", "from", "that", "this", "into", "about", "are", "is", "was",
        "were", "study", "research", "analysis", "paper", "article", "which", "using", "based",
        "results", "method", "we", "our", "their", "have", "has", "not", "can", "will", "between",
    ];
    let mut id_score = 0i32;
    let mut en_score = 0i32;
    for t in &tokens {
        if id_markers.contains(&t.as_str()) {
            id_score += 1;
        }
        if en_markers.contains(&t.as_str()) {
            en_score += 1;
        }
    }
    if en_score > id_score + 1 {
        Lang::En
    } else if id_score > en_score {
        Lang::Id
    } else if en_score > id_score {
        Lang::En
    } else {
        // Seri: pakai ciri ortografis Indonesia umum (ng, ny, kh, c tanpa h).
        let low = nfkc(text).to_lowercase();
        if low.contains("ng") || low.contains("ny") || low.contains("kh") || low.contains(" sy ") {
            Lang::Id
        } else {
            Lang::En
        }
    }
}

/// Kamus istilah lintas bahasa id↔en untuk F06 (statis, kecil, dapat diperluas di
/// `data/glossary_id_en.csv` oleh Agen 1 lewat `GlossaryApi::expand`).
pub const CROSS_LANG_TERMS: &[(&str, &str)] = &[
    ("kemiskinan", "poverty"),
    ("pengangguran", "unemployment"),
    ("pendidikan", "education"),
    ("kesehatan", "health"),
    ("pertanian", "agriculture"),
    ("ekonomi", "economy"),
    ("keuangan", "finance"),
    ("kredit", "credit"),
    ("mikro", "micro"),
    ("usaha", "business"),
    ("umkm", "small business"),
    ("pariwisata", "tourism"),
    ("lingkungan", "environment"),
    ("iklim", "climate"),
    ("energi", "energy"),
    ("teknologi", "technology"),
    ("informasi", "information"),
    ("masyarakat", "society"),
    ("desa", "village"),
    ("pemerintah", "government"),
    ("kebijakan", "policy"),
    ("hukum", "law"),
    ("kesehatan mental", "mental health"),
    ("gizi", "nutrition"),
    ("perikanan", "fisheries"),
    ("kelautan", "marine"),
    ("kehutanan", "forestry"),
    ("tanah", "land"),
    ("air", "water"),
    ("pangan", "food"),
    ("pertumbuhan", "growth"),
    ("pembangunan", "development"),
    ("pengembangan", "development"),
    ("pengaruh", "effect"),
    ("dampak", "impact"),
    ("evaluasi", "evaluation"),
    ("implementasi", "implementation"),
    ("strategi", "strategy"),
    ("manajemen", "management"),
    ("pemasaran", "marketing"),
    ("kepuasan", "satisfaction"),
    ("konsumen", "consumer"),
    ("kualitas", "quality"),
    ("pelayanan", "service"),
    ("publik", "public"),
    ("kepemimpinan", "leadership"),
    ("motivasi", "motivation"),
    ("kinerja", "performance"),
    ("karyawan", "employee"),
    ("siswa", "student"),
    ("guru", "teacher"),
    ("sekolah", "school"),
    ("mahasiswa", "student"),
    ("pembelajaran", "learning"),
    ("prestasi", "achievement"),
    ("bahasa", "language"),
    ("sastra", "literature"),
    ("sejarah", "history"),
    ("budaya", "culture"),
    ("agama", "religion"),
    ("pesantren", "islamic boarding school"),
    ("syariah", "sharia"),
    ("zakat", "zakat"),
    ("korupsi", "corruption"),
    ("demokrasi", "democracy"),
    ("pemilu", "election"),
    ("konflik", "conflict"),
    ("benih", "seed"),
    ("padi", "rice"),
    ("sawah", "rice field"),
    ("nelayan", "fisherman"),
    ("petani", "farmer"),
    ("bencana", "disaster"),
    ("gempa", "earthquake"),
    ("tsunami", "tsunami"),
    ("banjir", "flood"),
];

/// Ekspansi istilah lintas bahasa (F06): untuk setiap token bermakna, tambahkan padanan
/// id→en atau en→id. Mengembalikan daftar istilah tambahan (tanpa duplikat, tanpa stopword).
pub fn expand_terms(text: &str, from: Lang) -> Vec<String> {
    let tokens = content_tokens(text);
    let mut out: Vec<String> = Vec::new();
    let joined = nfkc(text).to_lowercase();
    for (id_term, en_term) in CROSS_LANG_TERMS {
        let present = match from {
            Lang::Id => joined.contains(id_term),
            Lang::En => joined.contains(en_term),
        };
        if present {
            let target = match from {
                Lang::Id => *en_term,
                Lang::En => *id_term,
            };
            for w in target.split_whitespace() {
                if w.len() >= 3 && !out.iter().any(|x| x == w) {
                    out.push(w.to_string());
                }
            }
        }
    }
    // Abaikan token yang sudah ada di kueri.
    out.retain(|t| !tokens.iter().any(|x| x == t));
    out
}

/// Kueri yang sudah dinormalisasi NFKC dan dipangkas spasinya.
pub fn clean_query_text(input: &str) -> String {
    let n = nfkc(input);
    n.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nfkc_and_tokenize_handle_unicode_forms() {
        // "ﬁ" (ligatur) → "fi"; full-width digits → ASCII.
        assert_eq!(nfkc("ﬁnansial"), "finansial");
        assert_eq!(nfkc("２０２４  Ｋｒｅｄｉｔ"), "2024 Kredit");
        assert_eq!(
            tokenize("Kredit-Mikro, Aceh!"),
            vec!["kredit", "mikro", "aceh"]
        );
        assert_eq!(
            fold_title("Analisis: Kredit Mikro!"),
            "analisis kredit mikro"
        );
    }

    #[test]
    fn detects_indonesian_and_english() {
        assert_eq!(
            detect_lang("Analisis pengaruh kredit mikro terhadap kemiskinan di Aceh"),
            Lang::Id
        );
        assert_eq!(
            detect_lang("The effect of microcredit on poverty in rural Indonesia: a study based on survey data"),
            Lang::En
        );
    }

    #[test]
    fn expands_terms_across_languages() {
        let ex = expand_terms("kemiskinan di Aceh", Lang::Id);
        assert!(ex.contains(&"poverty".to_string()));
        assert!(!ex.contains(&"kemiskinan".to_string()));
        let back = expand_terms("poverty and unemployment", Lang::En);
        assert!(back.contains(&"kemiskinan".to_string()));
        assert!(back.contains(&"pengangguran".to_string()));
    }

    #[test]
    fn content_tokens_drop_stopwords_and_short_tokens() {
        let ts = content_tokens("Analisis kredit mikro di Aceh");
        assert!(ts.contains(&"kredit".to_string()));
        assert!(!ts.contains(&"di".to_string()));
        assert!(!ts.contains(&"yang".to_string()));
    }
}
