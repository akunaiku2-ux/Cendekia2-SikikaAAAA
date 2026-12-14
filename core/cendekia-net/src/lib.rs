//! Klien HTTP tunggal proyek. Gelombang 0 hanya menetapkan identitas `User-Agent` yang jujur (H7);
//! pengiriman permintaan, retry, circuit breaker, dan cache menyusul di Gelombang 1.

/// Klien HTTP proyek. Gelombang 1 menambahkan `reqwest` (rustls), timeout, retry, breaker, dan cache.
#[derive(Debug, Clone)]
pub struct HttpClient {
    user_agent: String,
}

impl HttpClient {
    pub fn new(user_agent: String) -> Self {
        Self { user_agent }
    }

    pub fn user_agent(&self) -> &str {
        &self.user_agent
    }
}

/// Membentuk `Cendekia/<versi> (+<url repo>; mailto:<email>)`. Email hanya dicantumkan bila pengguna mengisinya.
pub fn user_agent(app_version: &str, repo_url: &str, polite_email: Option<&str>) -> String {
    match polite_email.filter(|e| !e.trim().is_empty()) {
        Some(email) => format!(
            "Cendekia/{app_version} (+{repo_url}; mailto:{})",
            email.trim()
        ),
        None => format!("Cendekia/{app_version} (+{repo_url})"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_agent_includes_email_only_when_given() {
        let repo = "https://github.com/akunaiku2-ux/Cendekia2-SikikaAAAA";
        assert_eq!(
            user_agent("0.1.0", repo, None),
            format!("Cendekia/0.1.0 (+{repo})")
        );
        assert!(user_agent("0.1.0", repo, Some(" a@b.id ")).ends_with("; mailto:a@b.id)"));
        assert!(!user_agent("0.1.0", repo, Some("   ")).contains("mailto"));
    }
}
