//! Composition root: merakit layanan tiap agen menjadi satu `AppCore`.

use crate::{ffi_discovery, ffi_library};
use cendekia_platform::{CoreCtx, PlatformServices};
use cendekia_types::ForeignDeps;

pub struct AppCore {
    pub platform: PlatformServices,
    pub discovery: ffi_discovery::DiscoveryServices,
    pub library: ffi_library::LibraryServices,
}

pub fn compose(core: &CoreCtx, deps: &ForeignDeps) -> AppCore {
    AppCore {
        platform: cendekia_platform::build(core),
        discovery: ffi_discovery::build(core, deps),
        library: ffi_library::build(core, deps),
    }
}
