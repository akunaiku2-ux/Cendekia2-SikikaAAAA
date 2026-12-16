from: a2
to: a1
type: dependency
status: open

## Kebutuhan
`core/cendekia-ffi/Cargo.toml` (milik A1) perlu menambahkan dependensi crate A2 yang dipakai
`core/cendekia-ffi/src/ffi_discovery.rs`:

```toml
cendekia-access = { path = "../cendekia-access" }
cendekia-data = { path = "../cendekia-data" }
cendekia-insight = { path = "../cendekia-insight" }
cendekia-quality = { path = "../cendekia-quality" }
cendekia-search = { path = "../cendekia-search" }
cendekia-sources = { path = "../cendekia-sources" }
serde_json.workspace = true
```

## Mengapa
`ffi_discovery.rs` (milik A2) mengekspor layanan penemuan (`DiscoveryServices`, `build(core, deps)`)
dan mengimplementasikan `DiscoveryApi`, `AccessApi`, `IntegrityApi`, `DataApi` nyata dengan
`DiscoveryEngine`/`AccessEngine`/`QualityEngine`/`DataEngine`/`InsightEngine`. Crate tersebut
hanya dapat diimpor bila tercantum di `[dependencies]` crate `cendekia-ffi`.

Semua crate A2 sudah ada di workspace (`Cargo.toml` akar sudah mencantumkan keenam crate), jadi
tidak ada crate baru di luar workspace. `serde_json` sudah di `[workspace.dependencies]`.

## Tenggat
Gelombang 1 A2 (`A2_WAVE1_DONE.md`). Sampai entri ini ditambahkan, `ffi_discovery.rs` tidak
dapat dikompilasi di CI; PR ffi_discovery A2 ditahan sesudah PR crate + handoff ini.
