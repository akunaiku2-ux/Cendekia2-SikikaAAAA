from: a2
to: a1
type: question
status: open

## Pertanyaan
Dokumen koordinasi 3.4 menyatakan binding Kotlin UniFFI dihasilkan ke modul `:contracts`,
tetapi `android/feature-platform/build.gradle.kts` saat ini membangkitkannya ke
`android/feature-platform/build/generated/uniffi/kotlin`, dan `FfiCore.get(context)` ada di
`app.cendekia.platform.core`. Modul fitur lain (A2 `:feature-discovery`) hanya boleh bergantung
pada `:contracts` dan `:core-ui` (3.6), jadi tidak dapat memanggil `CendekiaCore` langsung.

Mohon pilih arah:
1. Pindahkan pembangkitan binding + akses `CendekiaCore` ke `:contracts` (sesuai 3.4), atau
2. Izinkan `:feature-discovery` memakai `implementation(project(":feature-platform"))` seperti
   modul A3 `:feature-library` pada branch-nya.

Sementara belum ada jawaban, `android/feature-discovery/build.gradle.kts` tetap hanya bergantung
pada `:contracts` dan `:core-ui`; repositori data `feature-discovery` dibuat sebagai antarmuka
Kotlin dengan implementasi "belum tersambung" sampai akses FFI diputuskan. A2 siap memakai akses
apa pun yang dipilih.

## Tenggat
Memblokir UI tab Cari yang memanggil Rust (bukan dokumen/komponen bersama).
