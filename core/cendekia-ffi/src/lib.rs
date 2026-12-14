//! Titik masuk UniFFI (mode proc-macro). Setiap agen hanya mengedit berkas FFI miliknya.

uniffi::setup_scaffolding!();

mod app;
mod ffi_discovery;
mod ffi_library;
mod ffi_platform;

pub use app::{compose, AppCore};
