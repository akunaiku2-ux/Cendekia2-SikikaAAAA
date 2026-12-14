//! Tipe bersama dan kontrak antar-agen. Bentuk mengikuti Lampiran A dokumen koordinasi.

mod contracts;
mod error;
mod model;
#[cfg(feature = "testing")]
pub mod testing;

pub use contracts::*;
pub use error::{Error, Result};
pub use model::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_roundtrips_through_json() {
        let rec = Record {
            id_internal: "rec-1".into(),
            kind: Kind::Thesis,
            title: "Judul uji".into(),
            authors: vec![AuthorMeta {
                name: "Nama Penulis".into(),
                ..Default::default()
            }],
            year: Some(2024),
            ..Default::default()
        };
        let json = serde_json::to_string(&rec).expect("serialize");
        let back: Record = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back.title, rec.title);
        assert_eq!(back.kind, Kind::Thesis);
        assert_eq!(back.authors[0].name, "Nama Penulis");
    }

    #[test]
    fn unknown_fields_are_tolerated() {
        let rec: Record = serde_json::from_str(
            r#"{"id_internal":"x","kind":"article","title":"t","field_baru":42}"#,
        )
        .expect("parse");
        assert_eq!(rec.kind, Kind::Article);
    }
}
