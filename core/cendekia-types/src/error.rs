/// Galat lintas-agen. Pesan bersifat teknis; UI menerjemahkannya ke string resource.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("unavailable: {0}")]
    Unavailable(String),
    #[error("invalid input: {0}")]
    Invalid(String),
    #[error("storage: {0}")]
    Storage(String),
    #[error("network: {0}")]
    Network(String),
}

pub type Result<T> = std::result::Result<T, Error>;
