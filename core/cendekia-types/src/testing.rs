//! Fake in-memory untuk setiap kontrak; dipakai tes semua agen tanpa layanan nyata.

use crate::contracts::*;
use crate::error::{Error, Result};
use crate::model::*;
use std::collections::HashMap;
use std::sync::Mutex;

#[derive(Default)]
pub struct FakeSettings {
    values: Mutex<HashMap<String, String>>,
    pub saver: Option<DataSaver>,
}

impl FakeSettings {
    pub fn with(key: &str, value: &str) -> Self {
        let fake = Self::default();
        fake.values
            .lock()
            .expect("fake settings lock")
            .insert(key.into(), value.into());
        fake
    }
}

impl SettingsApi for FakeSettings {
    fn get(&self, key: &str) -> Option<String> {
        self.values
            .lock()
            .expect("fake settings lock")
            .get(key)
            .cloned()
    }
    fn secret(&self, _service: Service) -> Option<Secret> {
        None
    }
    fn polite_email(&self) -> Option<String> {
        self.get("polite_email")
    }
    fn campus_proxy(&self) -> Option<String> {
        None
    }
    fn data_saver(&self) -> DataSaver {
        self.saver.unwrap_or_default()
    }
}

#[derive(Default)]
pub struct FakeIndex {
    pub status: IndexStatus,
}

impl IndexApi for FakeIndex {
    fn status(&self) -> IndexStatus {
        self.status.clone()
    }
    fn search_thesis(&self, _q: &str, _f: &ThesisFilter, _limit: u32) -> Result<Vec<ThesisHit>> {
        Err(Error::Unavailable("index not installed".into()))
    }
    fn similar_titles(&self, _text: &str, _limit: u32) -> Result<Vec<ThesisHit>> {
        Err(Error::Unavailable("index not installed".into()))
    }
    fn keyword_stats(&self, _topic: &str) -> Result<Vec<KeywordCount>> {
        Err(Error::Unavailable("index not installed".into()))
    }
}

#[derive(Default)]
pub struct FakeDownloads {
    pub jobs: Mutex<Vec<DownloadRequest>>,
}

impl DownloadApi for FakeDownloads {
    fn enqueue(&self, req: DownloadRequest) -> Result<String> {
        let mut jobs = self.jobs.lock().expect("fake downloads lock");
        jobs.push(req);
        Ok(format!("fake-{}", jobs.len()))
    }
    fn status(&self, id: &str) -> Result<DownloadStatus> {
        if id.starts_with("fake-") {
            Ok(DownloadStatus::Queued)
        } else {
            Err(Error::Invalid(format!("unknown download {id}")))
        }
    }
}

#[derive(Default)]
pub struct FakeGlossary {
    pub entries: Vec<(String, String)>,
}

impl GlossaryApi for FakeGlossary {
    fn expand(&self, term: &str, _from: Lang, _to: Lang) -> Vec<String> {
        self.entries
            .iter()
            .filter(|(a, _)| a.eq_ignore_ascii_case(term))
            .map(|(_, b)| b.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fake_download_reports_queued_for_its_own_ids() {
        let fake = FakeDownloads::default();
        let id = fake
            .enqueue(DownloadRequest {
                url: "https://example.org/a.pdf".into(),
                dest_name: "a.pdf".into(),
                expected_mime: Some("application/pdf".into()),
                max_bytes: None,
                owner: "test".into(),
            })
            .expect("enqueue");
        assert_eq!(fake.status(&id), Ok(DownloadStatus::Queued));
        assert!(fake.status("nope").is_err());
    }

    #[test]
    fn fake_settings_returns_seeded_value() {
        let fake = FakeSettings::with("polite_email", "a@b.id");
        assert_eq!(fake.polite_email().as_deref(), Some("a@b.id"));
        assert_eq!(fake.data_saver(), DataSaver::default());
    }
}
