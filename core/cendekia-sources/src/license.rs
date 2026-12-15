//! Pemetaan lisensi (F14, `license_guidance`): URL Creative Commons, ID SPDX/CC singkat, dan
//! label mentah sumber → label baku + panduan penggunaan ulang. Tabel ini dipakai
//! `cendekia-sources` (lencana, DataCite/DOAJ/Zenodo) dan `cendekia-access` (`AccessApi`).

use cendekia_types::LicenseGuidance;

/// Satu baris tabel lisensi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LicenseInfo {
    pub label: &'static str,
    pub reuse_allowed: bool,
    pub attribution_required: bool,
    pub share_alike: bool,
    pub commercial_allowed: bool,
    pub open: bool,
}

const BY: LicenseInfo = LicenseInfo {
    label: "CC BY",
    reuse_allowed: true,
    attribution_required: true,
    share_alike: false,
    commercial_allowed: true,
    open: true,
};
const BY_SA: LicenseInfo = LicenseInfo {
    label: "CC BY-SA",
    reuse_allowed: true,
    attribution_required: true,
    share_alike: true,
    commercial_allowed: true,
    open: true,
};
const BY_ND: LicenseInfo = LicenseInfo {
    label: "CC BY-ND",
    reuse_allowed: true,
    attribution_required: true,
    share_alike: false,
    commercial_allowed: true,
    open: true,
};
const BY_NC: LicenseInfo = LicenseInfo {
    label: "CC BY-NC",
    reuse_allowed: true,
    attribution_required: true,
    share_alike: false,
    commercial_allowed: false,
    open: true,
};
const BY_NC_SA: LicenseInfo = LicenseInfo {
    label: "CC BY-NC-SA",
    reuse_allowed: true,
    attribution_required: true,
    share_alike: true,
    commercial_allowed: false,
    open: true,
};
const BY_NC_ND: LicenseInfo = LicenseInfo {
    label: "CC BY-NC-ND",
    reuse_allowed: true,
    attribution_required: true,
    share_alike: false,
    commercial_allowed: false,
    open: true,
};
const CC0: LicenseInfo = LicenseInfo {
    label: "CC0",
    reuse_allowed: true,
    attribution_required: false,
    share_alike: false,
    commercial_allowed: true,
    open: true,
};
const PUBLIC_DOMAIN: LicenseInfo = LicenseInfo {
    label: "Domain publik",
    reuse_allowed: true,
    attribution_required: false,
    share_alike: false,
    commercial_allowed: true,
    open: true,
};
const OPEN_GENERIC: LicenseInfo = LicenseInfo {
    label: "Terbuka (lainnya)",
    reuse_allowed: true,
    attribution_required: true,
    share_alike: false,
    commercial_allowed: true,
    open: true,
};
const UNKNOWN: LicenseInfo = LicenseInfo {
    label: "Tidak diketahui",
    reuse_allowed: false,
    attribution_required: true,
    share_alike: false,
    commercial_allowed: false,
    open: false,
};

fn lookup_key(key: &str) -> Option<LicenseInfo> {
    Some(match key {
        "by" => BY,
        "by-sa" => BY_SA,
        "by-nd" => BY_ND,
        "by-nc" => BY_NC,
        "by-nc-sa" => BY_NC_SA,
        "by-nc-nd" => BY_NC_ND,
        "zero" | "cc0" | "publicdomain" | "public-domain" | "pdm" | "mark" => CC0,
        "cc-pddc" => PUBLIC_DOMAIN,
        "mit" | "apache" | "apache-2.0" | "bsd" | "gpl" | "lgpl" | "agpl" | "mpl" | "odbl"
        | "odc-by" | "odc" | "open" | "other-open" => OPEN_GENERIC,
        _ => return None,
    })
}

/// Ekstrak kunci lisensi dari URL atau ID mentah.
fn key_of(raw: &str) -> Option<String> {
    let low = raw.trim().to_ascii_lowercase();
    if low.is_empty() {
        return None;
    }
    if low.contains("creativecommons.org") {
        // .../licenses/<key>/<ver>/ atau /publicdomain/<key>/
        let after = low.split("creativecommons.org/").nth(1).unwrap_or(&low);
        let mut parts = after.split('/').filter(|p| !p.is_empty());
        let first = parts.next().unwrap_or("");
        if first == "licenses" {
            return Some(parts.next().unwrap_or("").to_string());
        }
        if first == "publicdomain" {
            return Some(match parts.next().unwrap_or("") {
                "zero" | "" => "zero".to_string(),
                "mark" => "pdm".to_string(),
                other => other.to_string(),
            });
        }
        return None;
    }
    // ID singkat: "cc-by-4.0", "CC BY 4.0", "cc-by-nc-sa-4.0", "CC0-1.0", "cc-by", "mit".
    if low.starts_with("cc0") || low.starts_with("zero") || low.starts_with("pddl") {
        return Some("zero".into());
    }
    let cleaned = low
        .strip_prefix("cc-")
        .or_else(|| low.strip_prefix("cc "))
        .or_else(|| low.strip_prefix("cc_"))
        .unwrap_or(&low);
    if cleaned == "pddc" {
        return Some("cc-pddc".into());
    }
    let tokens: Vec<&str> = cleaned
        .split(|c: char| c == '-' || c == '_' || c == ' ')
        .filter(|t| !t.is_empty() && !t.starts_with(|c: char| c.is_ascii_digit()))
        .collect();
    if tokens.is_empty() {
        return None;
    }
    // Bentuk "bysa"/"bync"/"byncsa" tanpa pemisah, atau "by nc sa" berspasi.
    let first = tokens[0];
    if first == "by" {
        let mut key = String::from("by");
        for t in tokens.iter().skip(1) {
            if matches!(*t, "sa" | "nc" | "nd") {
                key.push('-');
                key.push_str(t);
            }
        }
        return Some(key);
    }
    if first.starts_with("by") && first.len() > 2 {
        let suffix = &first[2..];
        if matches!(suffix, "sa" | "nc" | "nd" | "ncsa" | "ncnd") {
            return Some(match suffix {
                "sa" => "by-sa".into(),
                "nc" => "by-nc".into(),
                "nd" => "by-nd".into(),
                "ncsa" => "by-nc-sa".into(),
                _ => "by-nc-nd".into(),
            });
        }
    }
    if matches!(
        first,
        "mit" | "apache" | "bsd" | "gpl" | "lgpl" | "agpl" | "mpl" | "odbl" | "odc" | "open"
    ) {
        return Some(first.to_string());
    }
    if first == "other" && tokens.get(1) == Some(&"open") {
        return Some("other-open".into());
    }
    None
}

/// Mencari info lisensi baku. `None` bila tidak dikenali.
pub fn parse_license(raw: &str) -> Option<LicenseInfo> {
    let key = key_of(raw)?;
    lookup_key(&key)
}

/// Label ringkas untuk sebuah lisensi mentah (`cc-by-4.0` → `CC BY 4.0`-family label,
/// URL CC → `CC BY 4.0`). Untuk lisensi tak dikenal, teks mentah dikembalikan apa adanya.
pub fn label_from_raw(raw: &str) -> String {
    let t = raw.trim();
    if t.is_empty() {
        return "Tidak diketahui".into();
    }
    if let Some(info) = parse_license(t) {
        if let Some(ver) = version_of(t) {
            if info.label.starts_with("CC") && info.label != "CC0" {
                return format!("{} {}", info.label, ver);
            }
        }
        return info.label.to_string();
    }
    // Nama bebas ("CC BY-NC 4.0" tanpa URL) atau lisensi lain.
    t.to_string()
}

fn version_of(raw: &str) -> Option<String> {
    let low = raw.trim().to_ascii_lowercase();
    let re_parts: Vec<&str> = low
        .split(|c: char| c == '/' || c == ' ' || c == '-' || c == '_')
        .collect();
    for p in re_parts {
        if p.len() == 3
            && p.chars()
                .next()
                .map(|c| c.is_ascii_digit())
                .unwrap_or(false)
            && p.chars().nth(1) == Some('.')
            && p.chars()
                .nth(2)
                .map(|c| c.is_ascii_digit())
                .unwrap_or(false)
        {
            return Some(p.to_string());
        }
    }
    None
}

/// Panduan penggunaan ulang untuk UI (F14): ringkasan bahasa Indonesia, boleh/tidak, atribusi.
pub fn guidance(raw: &str) -> LicenseGuidance {
    let t = raw.trim();
    if t.is_empty() {
        return LicenseGuidance {
            summary:
                "Lisensi tidak tercantum pada metadata; cek halaman sumber sebelum memakai ulang."
                    .into(),
            reuse_allowed: Some(false),
            attribution_required: Some(true),
        };
    }
    let label = label_from_raw(t);
    match parse_license(t) {
        Some(info) if info.open => {
            let mut parts: Vec<String> = Vec::new();
            parts.push(format!("{label}: boleh dipakai ulang"));
            if info.attribution_required {
                parts.push("wajib mencantumkan atribusi".to_string());
            }
            if !info.commercial_allowed {
                parts.push("tidak untuk penggunaan komersial".to_string());
            }
            if info.share_alike {
                parts.push("turunan harus berlisensi sama".to_string());
            }
            LicenseGuidance {
                summary: parts.join("; "),
                reuse_allowed: Some(info.reuse_allowed),
                attribution_required: Some(info.attribution_required),
            }
        }
        _ => LicenseGuidance {
            summary: format!(
                "{label}: bukan lisensi terbuka baku; periksa syarat di halaman sumber."
            ),
            reuse_allowed: Some(false),
            attribution_required: Some(true),
        },
    }
}

/// Apakah lisensi terbuka (untuk lencana OA).
pub fn is_open(raw: &str) -> bool {
    parse_license(raw).map(|i| i.open).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_cc_urls_and_ids() {
        assert_eq!(
            label_from_raw("https://creativecommons.org/licenses/by/4.0/"),
            "CC BY 4.0"
        );
        assert_eq!(
            label_from_raw("https://creativecommons.org/licenses/by-nc-sa/4.0"),
            "CC BY-NC-SA 4.0"
        );
        assert_eq!(label_from_raw("cc-by-4.0"), "CC BY 4.0");
        assert_eq!(label_from_raw("CC-BY-4.0"), "CC BY 4.0");
        assert_eq!(
            label_from_raw("https://creativecommons.org/publicdomain/zero/1.0/"),
            "CC0"
        );
        assert_eq!(label_from_raw("cc0-1.0"), "CC0");
        assert_eq!(label_from_raw("CC BY 4.0"), "CC BY 4.0");
        assert_eq!(label_from_raw("mit"), "Terbuka (lainnya)");
    }

    #[test]
    fn guidance_reflects_conditions() {
        let g = guidance("https://creativecommons.org/licenses/by-nd/4.0/");
        assert_eq!(g.reuse_allowed, Some(true));
        assert_eq!(g.attribution_required, Some(true));
        assert!(g.summary.contains("CC BY-ND 4.0"));
        let nc = guidance("cc-by-nc-4.0");
        assert_eq!(nc.reuse_allowed, Some(true));
        assert!(nc.summary.contains("tidak untuk penggunaan komersial"));
        let sa = guidance("cc-by-sa-4.0");
        assert!(sa.summary.contains("berlisensi sama"));
        let unk = guidance("Hak cipta penerbit");
        assert_eq!(unk.reuse_allowed, Some(false));
        assert_eq!(unk.attribution_required, Some(true));
        let empty = guidance("");
        assert_eq!(empty.reuse_allowed, Some(false));
        let cc0 = guidance("cc0-1.0");
        assert_eq!(cc0.reuse_allowed, Some(true));
        assert_eq!(cc0.attribution_required, Some(false));
    }

    #[test]
    fn open_detection() {
        assert!(is_open("cc-by-4.0"));
        assert!(is_open(
            "https://creativecommons.org/publicdomain/zero/1.0/"
        ));
        assert!(!is_open("all rights reserved"));
    }
}
