---
type: integration-request
from: a3
to: a1
status: open
---

Mohon langkah integrasi W0 menambahkan dependency path pada `core/cendekia-ffi/Cargo.toml` untuk `cendekia-lib` dan `cendekia-cite`, lalu membuat composition root menginisialisasi `LibraryService` dari `CoreCtx.store` dan mendaftarkan `LibraryApi`, `CitationApi`, serta `DataPorter` ke platform registry. Agen 3 tidak mengubah manifest/root (`core/cendekia-ffi/Cargo.toml`, `lib.rs`, `app.rs`, `cendekia-platform`) karena kepemilikan A1.

Komponen Rust A3 yang sudah tersedia pada branch ini: `core/cendekia-lib` (SQLite service/API/porting) dan `core/cendekia-cite` (identifier, citation API, dan ekspor dasar). FFI UniFFI belum dapat diekspor sampai bentuk adapter/objek diterima oleh composition root. Jangan menganggap fitur mobile siap dipakai sebelum registrasi dan pengujian integrasi.
