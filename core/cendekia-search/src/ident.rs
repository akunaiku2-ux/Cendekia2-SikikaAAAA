//! Pola identitas (DOI, ISBN-10/13, arXiv, PMID) + validasi ISBN-13 (F07).
//! Fungsi murni tanpa I/O; dipakai `query`, `dedup`, dan `cendekia-sources`.

use cendekia_types::{Ident, IdentKind};

/// Validasi ISBN-13: 13 digit, prefiks 978/979, digit pemeriksa berbobot 1/3 bergantian.
pub fn isbn13_valid(raw: &str) -> bool {
    let digits: Vec<u32> = raw
        .chars()
        .filter(|c| c.is_ascii_digit())
        .filter_map(|c| c.to_digit(10))
        .collect();
    if digits.len() != 13 {
        return false;
    }
    let sum: u32 = digits
        .iter()
        .take(12)
        .enumerate()
        .map(|(i, d)| if i % 2 == 0 { *d } else { d * 3 })
        .sum();
    let check = (10 - (sum % 10)) % 10;
    digits[12] == check
}

/// Validasi ISBN-10 (bobot 10..1, `X`=10 di posisi terakhir).
pub fn isbn10_valid(raw: &str) -> bool {
    let cleaned: Vec<char> = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if cleaned.len() != 10 {
        return false;
    }
    let mut sum = 0u32;
    for (i, c) in cleaned.iter().enumerate() {
        let v = if *c == 'X' {
            if i != 9 {
                return false;
            }
            10
        } else {
            match c.to_digit(10) {
                Some(d) => d,
                None => return false,
            }
        };
        sum += v * (10 - i as u32);
    }
    sum.is_multiple_of(11)
}

/// Validasi ISBN (10 atau 13 digit setelah pembersihan tanda hubung).
pub fn isbn_valid(raw: &str) -> bool {
    let clean: String = raw.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    match clean.len() {
        10 => isbn10_valid(&clean),
        13 => isbn13_valid(&clean),
        _ => false,
    }
}

/// ISBN-13 dari ISBN-10 (prefiks 978 + 9 digit tubuh + digit pemeriksa baru).
pub fn isbn10_to_13(raw: &str) -> Option<String> {
    let cleaned: Vec<char> = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if cleaned.len() != 10 || !isbn10_valid(raw) {
        return None;
    }
    let mut digits: Vec<u32> = vec![9, 7, 8];
    digits.extend(cleaned[..9].iter().filter_map(|c| c.to_digit(10)));
    let sum: u32 = digits
        .iter()
        .enumerate()
        .map(|(i, d)| if i % 2 == 0 { *d } else { d * 3 })
        .sum();
    let check = (10 - (sum % 10)) % 10;
    digits.push(check);
    Some(digits.iter().map(|d| d.to_string()).collect())
}

/// Mengambil hanya digit (dan `X` untuk ISBN-10) lalu pakai 13 digit bila panjang 13.
pub fn norm_isbn(raw: &str) -> Option<String> {
    let cleaned: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    match cleaned.len() {
        13 if cleaned.chars().all(|c| c.is_ascii_digit()) => Some(cleaned),
        10 => isbn10_to_13(&cleaned).or(Some(cleaned)),
        _ => None,
    }
}

/// DOI pola: `10.<4–9 digit>/<suffix non-spasi>`; minimal 1 karakter setelah garis miring.
pub fn find_dois(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i + 3 < bytes.len() {
        // Cari "10." pada batas kata.
        if &bytes[i..i + 3] == b"10." {
            let before_ok = i == 0 || !is_word_byte(bytes[i - 1]);
            if before_ok {
                // Baca angka registran setelah "10.".
                let mut j = i + 3;
                while j < bytes.len() && bytes[j].is_ascii_digit() {
                    j += 1;
                }
                let reg_len = j - (i + 3);
                if (4..=9).contains(&reg_len) && j < bytes.len() && bytes[j] == b'/' {
                    let mut k = j + 1;
                    while k < bytes.len() && is_doi_suffix_byte(bytes[k]) {
                        k += 1;
                    }
                    while k > j + 1
                        && matches!(bytes[k - 1], b'.' | b',' | b';' | b')' | b']' | b'}')
                    {
                        k -= 1;
                    }
                    if k > j + 1 {
                        let doi = text[i..k].to_ascii_lowercase();
                        if !out.contains(&doi) {
                            out.push(doi);
                        }
                        i = k;
                        continue;
                    }
                }
            }
        }
        i += 1;
    }
    out
}

fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn is_doi_suffix_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric()
        || matches!(
            b,
            b'.' | b'-'
                | b'_'
                | b'/'
                | b':'
                | b';'
                | b'('
                | b')'
                | b'['
                | b']'
                | b'<'
                | b'>'
                | b'+'
                | b'#'
                | b'?'
                | b'%'
                | b'='
                | b'&'
                | b'~'
                | b'@'
                | b'*'
        )
}

/// Pola arXiv: baru `YYMM.NNNNN(vN)?` atau lama `archive/YYMMNNN(vN)?` (cs/0101001).
pub fn find_arxiv(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let lower = text.to_ascii_lowercase();
    for token in lower.split(|c: char| {
        c.is_whitespace() || matches!(c, ',' | ';' | '(' | ')' | '[' | ']' | '<' | '>' | '"')
    }) {
        let t = token
            .trim_start_matches("arxiv:")
            .trim_start_matches("https://arxiv.org/abs/")
            .trim_start_matches("http://arxiv.org/abs/")
            .trim()
            .trim_end_matches('.');
        if t.is_empty() {
            continue;
        }
        let base = strip_version(t);
        if new_style_arxiv(t) {
            if !out.contains(&base.to_string()) {
                out.push(base.to_string());
            }
            continue;
        }
        // Gaya lama: <archive[/subj]>/<7 digit>v?
        if let Some((left, right)) = t.split_once('/') {
            let base = strip_version(right);
            let ok_left = !left.is_empty()
                && left
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c == '-' || c == '.')
                && left
                    .chars()
                    .next()
                    .map(|c| c.is_ascii_alphabetic())
                    .unwrap_or(false);
            if ok_left && base.len() == 7 && base.chars().all(|c| c.is_ascii_digit()) {
                let full = format!("{left}/{base}");
                if !out.contains(&full) {
                    out.push(full);
                }
            }
        }
    }
    out
}

fn new_style_arxiv(t: &str) -> bool {
    let base = strip_version(t);
    let Some((a, b)) = base.split_once('.') else {
        return false;
    };
    a.len() == 4
        && b.len() == 5
        && a.chars().all(|c| c.is_ascii_digit())
        && b.chars().all(|c| c.is_ascii_digit())
        && matches!(a[2..].parse::<u32>().ok(), Some(m) if (1..=12).contains(&m))
}

/// Buang akhiran versi `v1`, `v2` dari ID arXiv.
pub fn strip_version(id: &str) -> &str {
    if let Some((base, ver)) = id.rsplit_once('v') {
        if !ver.is_empty() && ver.chars().all(|c| c.is_ascii_digit()) {
            return base;
        }
    }
    id
}

/// Pola PMID: `pmid:12345678` atau `PMID 12345678` (7–9 digit).
pub fn find_pmid(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let lower = text.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut i = 0usize;
    while i + 4 < bytes.len() {
        if &bytes[i..i + 4] == b"pmid" {
            let mut j = i + 4;
            while j < bytes.len() && (bytes[j] == b':' || bytes[j] == b' ' || bytes[j] == b'=') {
                j += 1;
            }
            let start = j;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            let len = j - start;
            if (7..=9).contains(&len) {
                let id = lower[start..j].to_string();
                if !out.contains(&id) {
                    out.push(id);
                }
            }
            i = j;
            continue;
        }
        i += 1;
    }
    out
}

/// Pola ISBN di teks: urutan digit/tanda hubung/`X` sepanjang 10 atau 13 digit yang valid.
pub fn find_isbns(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    let flush = |cur: &mut String, out: &mut Vec<String>| {
        if !cur.is_empty() {
            let digits_count = cur.chars().filter(|c| c.is_ascii_digit()).count();
            let x_count = cur.chars().filter(|c| c.eq_ignore_ascii_case(&'x')).count();
            let total = digits_count + x_count;
            if ((total == 13 && x_count == 0) || total == 10) && isbn_valid(cur) {
                if let Some(n) = norm_isbn(cur) {
                    if !out.contains(&n) {
                        out.push(n);
                    }
                }
            }
            cur.clear();
        }
    };
    for c in text.chars() {
        if c.is_ascii_digit() || c.eq_ignore_ascii_case(&'x') {
            cur.push(c);
        } else if c == '-' || c == ' ' {
            // pertahankan pemisah bila masih ada digit setelahnya; sederhanakan: abaikan tanda hubung
            continue;
        } else {
            flush(&mut cur, &mut out);
        }
    }
    flush(&mut cur, &mut out);
    out
}

/// Pola identitas langsung dalam teks (mis. tempel DOI di kotak pencarian).
pub fn detect_ident(text: &str) -> Vec<Ident> {
    let mut out = Vec::new();
    for doi in find_dois(text) {
        out.push(Ident {
            kind: IdentKind::Doi,
            value: doi,
        });
    }
    for a in find_arxiv(text) {
        out.push(Ident {
            kind: IdentKind::Arxiv,
            value: a,
        });
    }
    for p in find_pmid(text) {
        out.push(Ident {
            kind: IdentKind::Pmid,
            value: p,
        });
    }
    for i in find_isbns(text) {
        out.push(Ident {
            kind: IdentKind::Isbn,
            value: i,
        });
    }
    out
}

/// Jaro-Winkler (dipakai kunci lemah dedup). Rentang 0..=1; `prefix_scale` lazim 0,1.
pub fn jaro_winkler(a: &str, b: &str) -> f64 {
    let j = jaro(a, b);
    if j == 0.0 {
        return 0.0;
    }
    let prefix = a
        .chars()
        .zip(b.chars())
        .take(4)
        .take_while(|(x, y)| x == y)
        .count();
    j + (prefix as f64) * 0.1 * (1.0 - j)
}

fn jaro(a: &str, b: &str) -> f64 {
    let ac: Vec<char> = a.chars().collect();
    let bc: Vec<char> = b.chars().collect();
    if ac.is_empty() && bc.is_empty() {
        return 1.0;
    }
    if ac.is_empty() || bc.is_empty() {
        return 0.0;
    }
    let max_len = ac.len().max(bc.len());
    let window = (max_len / 2).saturating_sub(1);
    let mut a_match = vec![false; ac.len()];
    let mut b_match = vec![false; bc.len()];
    let mut matches = 0usize;
    for i in 0..ac.len() {
        let lo = i.saturating_sub(window);
        let hi = (i + window + 1).min(bc.len());
        for k in lo..hi {
            if !b_match[k] && ac[i] == bc[k] {
                a_match[i] = true;
                b_match[k] = true;
                matches += 1;
                break;
            }
        }
    }
    if matches == 0 {
        return 0.0;
    }
    let mut transpositions = 0usize;
    let mut k = 0usize;
    for i in 0..ac.len() {
        if a_match[i] {
            while !b_match[k] {
                k += 1;
            }
            if ac[i] != bc[k] {
                transpositions += 1;
            }
            k += 1;
        }
    }
    let m = matches as f64;
    (m / ac.len() as f64 + m / bc.len() as f64 + (m - transpositions as f64 / 2.0) / m) / 3.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isbn13_and_isbn10_validation() {
        assert!(isbn13_valid("9783161484100"));
        assert!(isbn13_valid("978-3-16-148410-0"));
        assert!(!isbn13_valid("9783161484101"));
        assert!(isbn10_valid("0306406152"));
        assert!(isbn10_valid("080442957X"));
        assert!(!isbn10_valid("0804429571"));
        assert!(isbn_valid("0-8044-2957-X"));
        assert_eq!(isbn10_to_13("080442957X").as_deref(), Some("9780804429573"));
        assert_eq!(norm_isbn("0-8044-2957-X").as_deref(), Some("9780804429573"));
        assert_eq!(
            norm_isbn("978-3-16-148410-0").as_deref(),
            Some("9783161484100")
        );
        assert!(norm_isbn("12345").is_none());
    }

    #[test]
    fn finds_dois_in_text_and_urls() {
        assert_eq!(
            find_dois("Lihat https://doi.org/10.1000/ABC.123 dan 10.1234/xyz."),
            vec!["10.1000/abc.123".to_string(), "10.1234/xyz".to_string()]
        );
        assert!(find_dois("tahun 10.123 tanpa slash").is_empty());
        assert_eq!(find_dois("(10.1000/abc)"), vec!["10.1000/abc".to_string()]);
    }

    #[test]
    fn finds_arxiv_and_pmid_patterns() {
        assert_eq!(
            find_arxiv("lihat arXiv:2001.00001v2"),
            vec!["2001.00001".to_string()]
        );
        assert_eq!(
            find_arxiv("https://arxiv.org/abs/2101.12345"),
            vec!["2101.12345".to_string()]
        );
        assert_eq!(find_arxiv("cs/0101001"), vec!["cs/0101001".to_string()]);
        assert_eq!(find_pmid("PMID: 12345678"), vec!["12345678".to_string()]);
        assert!(find_pmid("pmid:123").is_empty());
    }

    #[test]
    fn finds_isbns_in_text() {
        assert_eq!(
            find_isbns("buku ISBN 978-3-16-148410-0 tersedia"),
            vec!["9783161484100".to_string()]
        );
        assert_eq!(
            find_isbns("ISBN 0-8044-2957-X"),
            vec!["9780804429573".to_string()]
        );
        assert!(find_isbns("angka 1234567890123 bukan isbn").is_empty());
    }

    #[test]
    fn jaro_winkler_behaves_like_reference() {
        let sim = jaro_winkler("kredit mikro aceh", "kredit mikro aceh");
        assert!((sim - 1.0).abs() < 1e-9);
        let close = jaro_winkler("analisis kredit mikro aceh", "analisis kredit mikro ace");
        assert!(close >= 0.94, "close={close}");
        let far = jaro_winkler("analisis kredit mikro", "budidaya padi sawah");
        assert!(far < 0.8, "far={far}");
        // Nilai referensi klasik: MARTHA vs MARHTA = 0.9611...
        let classic = jaro_winkler("martha", "marhta");
        assert!((classic - 0.9611).abs() < 0.001, "classic={classic}");
        assert_eq!(jaro_winkler("", "x"), 0.0);
    }

    #[test]
    fn detects_mixed_identities() {
        let ids = detect_ident("doi 10.1000/abc dan ISBN 978-3-16-148410-0");
        assert!(ids
            .iter()
            .any(|i| i.kind == IdentKind::Doi && i.value == "10.1000/abc"));
        assert!(ids
            .iter()
            .any(|i| i.kind == IdentKind::Isbn && i.value == "9783161484100"));
    }
}
