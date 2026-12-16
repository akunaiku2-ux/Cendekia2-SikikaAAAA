from: a2
to: a1
type: request
status: open

## Kebutuhan
`SettingsApi::secret(service)` saat ini selalu mengembalikan `None` (`StoreSettings` di
`core/cendekia-platform/src/lib.rs`). Penyedia A2 yang butuh kunci milik pengguna (BPS, CORE,
Semantic Scholar, OpenAlex, Wayback Save Page Now) membaca kunci lewat fungsi ini.

Supaya kunci dari `SecretVault` Android (`plat_secrets`, id `bps`, `core`, `semantic_scholar`,
`wayback`, `openalex`) dapat dipakai Rust, dibutuhkan salah satu:
1. jembatan Kotlin→Rust: FFI menyediakan `set_secret(service, value)` (atau `set_secrets(map)`)
   yang disimpan terenkripsi/terproteksi dan dibaca `SettingsApi::secret`; **atau**
2. `SettingsApi` membaca kunci dari `plat_settings_kv` (hanya bila A1 menilai penyimpanan itu
   memenuhi F57; saat ini A1 memilih Keystore).

## Mengapa
Tanpa kunci, penyedia yang `requires_key` (BPS, CORE) dan kenaikan kuota (OpenAlex, S2, Wayback SPN)
tidak dapat dipakai; UI sudah menampilkan status "butuh kunci". Fitur A2 tetap berjalan dengan
degradasi (sumber berkunci berstatus `Disabled`), tetapi F08 (BPS) dan F21 (angka BPS resmi)
sepenuhnya bergantung pada kunci ini.

## Tenggat
Tidak memblokir PR crate/handoff; dibutuhkan sebelum rilis fitur F08/F21 dengan data BPS.
