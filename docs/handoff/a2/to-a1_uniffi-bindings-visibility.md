from: a2
to: a1
type: question
status: open

## Pertanyaan
Dokumen koordinasi 3.4 menyatakan binding Kotlin UniFFI dihasilkan ke modul `:contracts`,
tetapi `android/feature-platform/build.gradle.kts` saat ini membangkitkannya ke
`android/feature-platform/build/generated/uniffi/kotlin` dan `FfiCore.get(context)` ada di
`app.cendekia.platform.core`. Modul fitur lain (A2 `:feature-discovery`) hanya boleh bergantung
pada `:contracts` dan `:core-ui` (3.6).

Sementara ini `android/feature-discovery/build.gradle.kts` (milik A2) memakai
`implementation(project(":feature-platform"))` agar dapat memanggil `FfiCore.get(context)` dan
kelas `uniffi.cendekia_ffi.*`. Bila A1 memindahkan pembangkitan binding + akses `CendekiaCore`
ke `:contracts` (sesuai 3.4), A2 akan menghapus dependensi itu dan memakai akses dari
`:contracts`. Mohon konfirmasi arah yang dipilih.

## Tenggat
Tidak memblokir; dicatat di `docs/decisions/A2.md`.
