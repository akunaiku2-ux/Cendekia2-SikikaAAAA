//! Pembantu JATS ringan (F17, F10): ekstrak `corresp` (email penulis korespondensi), bagian
//! Funding dan Conflict of Interest dari teks lengkap Europe PMC.

use quick_xml::events::Event;
use quick_xml::Reader;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct JatsExtract {
    /// Email penulis korespondensi dari `<corresp>` atau `<email>` di dalamnya.
    pub corresp_emails: Vec<String>,
    /// Paragraf bagian Funding / pendanaan.
    pub funding: Option<String>,
    /// Paragraf bagian Conflict of Interest / Competing interests.
    pub conflict: Option<String>,
    /// Lisensi dari `<license>` (href CC atau `license-p`).
    pub license: Option<String>,
}

fn local(name: &[u8]) -> String {
    let s = String::from_utf8_lossy(name);
    s.rsplit(':').next().unwrap_or("").to_ascii_lowercase()
}

fn is_funding_title(t: &str) -> bool {
    let t = t.to_ascii_lowercase();
    t.contains("funding") || t.contains("financial support") || t.contains("pendanaan")
}

fn is_conflict_title(t: &str) -> bool {
    let t = t.to_ascii_lowercase();
    t.contains("conflict")
        || t.contains("competing interest")
        || t.contains("declaration of interest")
}

fn email_like(s: &str) -> Option<String> {
    for token in
        s.split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '<' | '>' | '(' | ')' | '"'))
    {
        let token = token.trim().trim_matches('.');
        if let Some(at) = token.find('@') {
            let (user, host) = token.split_at(at);
            let host = &host[1..];
            if !user.is_empty() && host.contains('.') && host.len() >= 3 && token.len() > 5 {
                return Some(token.to_string());
            }
        }
    }
    None
}

#[derive(Default)]
struct Sec {
    depth: usize,
    title: String,
    body: String,
}

/// Mengekstrak email korespondensi, bagian Funding/COI, dan lisensi dari XML JATS.
pub fn extract(xml: &str) -> JatsExtract {
    let mut reader = Reader::from_reader(xml.as_bytes());
    reader.config_mut().trim_text(true);
    let mut out = JatsExtract::default();
    let mut buf: Vec<u8> = Vec::new();
    let mut depth = 0usize;
    let mut corresp_depth: Option<usize> = None;
    let mut email_depth: Option<usize> = None;
    let mut corresp_text = String::new();
    let mut secs: Vec<Sec> = Vec::new();
    let mut title_depth: Option<usize> = None;
    let mut title_text = String::new();
    let mut license_depth: Option<usize> = None;
    let mut license_text = String::new();
    let mut take_email = |text: &str, out: &mut JatsExtract| {
        if let Some(email) = email_like(text) {
            if !out.corresp_emails.contains(&email) {
                out.corresp_emails.push(email);
            }
        }
    };
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Eof) | Err(_) => break,
            Ok(Event::Start(e)) => {
                depth += 1;
                let name = local(e.name().as_ref());
                match name.as_str() {
                    "corresp" if corresp_depth.is_none() => {
                        corresp_depth = Some(depth);
                        corresp_text.clear();
                    }
                    "email" => {
                        email_depth = Some(depth);
                        corresp_text.clear();
                    }
                    "sec" => secs.push(Sec {
                        depth,
                        ..Default::default()
                    }),
                    "title" => {
                        if let Some(sec) = secs.last() {
                            if sec.depth + 1 == depth {
                                title_depth = Some(depth);
                                title_text.clear();
                            }
                        }
                    }
                    "license" => {
                        license_depth = Some(depth);
                        license_text.clear();
                        for a in e.attributes().flatten() {
                            let key = String::from_utf8_lossy(a.key.as_ref()).to_ascii_lowercase();
                            if key.ends_with("href") {
                                if let Ok(v) = a.unescape_value() {
                                    let v = v.trim();
                                    if v.contains("creativecommons.org") {
                                        out.license.get_or_insert(v.to_string());
                                    }
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                let name = local(e.name().as_ref());
                if name == "license" && out.license.is_none() {
                    for a in e.attributes().flatten() {
                        let key = String::from_utf8_lossy(a.key.as_ref()).to_ascii_lowercase();
                        if key.ends_with("href") {
                            if let Ok(v) = a.unescape_value() {
                                let v = v.trim();
                                if v.contains("creativecommons.org") {
                                    out.license = Some(v.to_string());
                                }
                            }
                        }
                    }
                }
            }
            Ok(Event::End(e)) => {
                let name = local(e.name().as_ref());
                if email_depth == Some(depth) {
                    email_depth = None;
                    take_email(&corresp_text, &mut out);
                    if corresp_depth.is_none() {
                        corresp_text.clear();
                    }
                }
                if corresp_depth == Some(depth) {
                    corresp_depth = None;
                    take_email(&corresp_text, &mut out);
                    corresp_text.clear();
                }
                if title_depth == Some(depth) {
                    title_depth = None;
                    if let Some(sec) = secs.last_mut() {
                        sec.title = title_text.split_whitespace().collect::<Vec<_>>().join(" ");
                    }
                    title_text.clear();
                }
                if license_depth == Some(depth) {
                    license_depth = None;
                    if out.license.is_none() {
                        let t = license_text
                            .split_whitespace()
                            .collect::<Vec<_>>()
                            .join(" ");
                        if !t.is_empty() {
                            out.license = Some(t);
                        }
                    }
                    license_text.clear();
                }
                if name == "sec" {
                    if let Some(sec) = secs.pop() {
                        if sec.depth == depth {
                            let body = sec.body.split_whitespace().collect::<Vec<_>>().join(" ");
                            if !body.is_empty() {
                                if is_funding_title(&sec.title) && out.funding.is_none() {
                                    out.funding = Some(body);
                                } else if is_conflict_title(&sec.title) && out.conflict.is_none() {
                                    out.conflict = Some(body);
                                }
                            }
                        }
                    }
                }
                depth = depth.saturating_sub(1);
            }
            Ok(Event::Text(t)) => {
                let text = t.unescape().map(|c| c.into_owned()).unwrap_or_default();
                if corresp_depth.is_some() || email_depth.is_some() {
                    corresp_text.push_str(&text);
                    corresp_text.push(' ');
                }
                if title_depth.is_some() {
                    title_text.push_str(&text);
                    title_text.push(' ');
                }
                if license_depth.is_some() {
                    license_text.push_str(&text);
                    license_text.push(' ');
                }
                if let Some(sec) = secs.last_mut() {
                    sec.body.push_str(&text);
                    sec.body.push(' ');
                }
            }
            Ok(Event::CData(c)) => {
                let text = String::from_utf8_lossy(&c.into_inner()).into_owned();
                if let Some(sec) = secs.last_mut() {
                    sec.body.push_str(&text);
                    sec.body.push(' ');
                }
            }
            _ => {}
        }
        buf.clear();
    }
    out
}

/// `xlink:href` dari `<ext-link>` pada JATS (tautan data/regulasi).
pub fn ext_links(xml: &str) -> Vec<String> {
    let mut reader = Reader::from_reader(xml.as_bytes());
    reader.config_mut().trim_text(true);
    let mut out = Vec::new();
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) => {
                if local(e.name().as_ref()) == "ext-link" {
                    for a in e.attributes().flatten() {
                        let key = String::from_utf8_lossy(a.key.as_ref()).to_ascii_lowercase();
                        if key.ends_with("href") {
                            if let Ok(v) = a.unescape_value() {
                                let v = v.trim().to_string();
                                if v.starts_with("http") && !out.contains(&v) {
                                    out.push(v);
                                }
                            }
                        }
                    }
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"<article xmlns:xlink="http://www.w3.org/1999/xlink">
      <front><article-meta>
        <author-notes>
          <corresp id="cor1">* Corresponding author. E-mail: <email xlink:href="mailto:a.smith@uni.ac.id">a.smith@uni.ac.id</email></corresp>
        </author-notes>
        <permissions><license license-type="open-access" xlink:href="https://creativecommons.org/licenses/by/4.0/"><license-p>This is an open access article under CC BY 4.0</license-p></license></permissions>
      </article-meta></front>
      <body>
        <sec><title>Introduction</title><p>Text.</p></sec>
        <sec><title>Funding</title><p>This work was supported by Grant 12345 from the Ministry.</p></sec>
        <sec><title>Conflict of interest</title><p>The authors declare no competing interests.</p></sec>
      </body>
    </article>"#;

    #[test]
    fn extracts_corresp_funding_conflict_and_license() {
        let x = extract(SAMPLE);
        assert_eq!(x.corresp_emails, vec!["a.smith@uni.ac.id".to_string()]);
        assert!(x
            .funding
            .as_deref()
            .unwrap_or_default()
            .contains("Grant 12345"));
        assert!(x
            .conflict
            .as_deref()
            .unwrap_or_default()
            .contains("no competing interests"));
        assert_eq!(
            x.license.as_deref(),
            Some("https://creativecommons.org/licenses/by/4.0/")
        );
    }

    #[test]
    fn missing_sections_are_none() {
        let x = extract("<article><body><p>Nothing</p></body></article>");
        assert!(x.corresp_emails.is_empty());
        assert!(x.funding.is_none());
        assert!(x.conflict.is_none());
    }

    #[test]
    fn ext_links_are_collected() {
        let links = ext_links(
            r#"<p><ext-link xlink:href="https://data.go.id/x">data</ext-link><uri>https://x.test/y</uri></p>"#,
        );
        assert_eq!(links, vec!["https://data.go.id/x".to_string()]);
    }
}
