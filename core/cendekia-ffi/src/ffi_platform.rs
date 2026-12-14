use cendekia_types::CONTRACT_VERSION;

/// Versi kontrak Rust↔Kotlin; Kotlin memeriksanya saat startup.
#[uniffi::export]
pub fn contract_version() -> u32 {
    CONTRACT_VERSION
}
