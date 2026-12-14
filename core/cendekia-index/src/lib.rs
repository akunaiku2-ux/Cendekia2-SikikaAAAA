//! Indeks statis (F56). Sampai shard pertama dipasang, indeks melaporkan dirinya belum terpasang
//! dan setiap pencarian mengembalikan `Unavailable`, sehingga fitur pemakai dapat menjelaskannya.

use cendekia_types::{Error, IndexApi, IndexStatus, KeywordCount, Result, ThesisFilter, ThesisHit};

#[derive(Debug, Default)]
pub struct NotInstalledIndex;

impl IndexApi for NotInstalledIndex {
    fn status(&self) -> IndexStatus {
        IndexStatus::default()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_not_installed_and_refuses_queries() {
        let idx = NotInstalledIndex;
        assert!(!idx.status().installed);
        assert!(idx.similar_titles("judul", 5).is_err());
    }
}
