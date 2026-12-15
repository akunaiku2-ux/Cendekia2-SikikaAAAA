---
type: contract-change
from: a3
to: a1
status: open
---

Agen 3 telah mengisi sebagian layanan Rust, tetapi kontrak Kotlin saat ini hanya memungkinkan `LibraryActions.save/openItem/openPdf` dan `CitationActions.quickCite`. Agar UI dapat memanggil fitur milik A3 tanpa membuat database kedua atau menduplikasi logika Rust, mohon perluasan aditif pada `:contracts` dan `ServiceBundle` untuk:

- `LibraryActions`: daftar/pencarian rekaman lokal, koleksi/tag, status baca, catatan/sorotan, dan operasi matriks/checklist/proyek/kartu yang dibutuhkan layar.
- `TextCheckActions`: statcheck/GRIM dan pemeriksa kemiripan lokal.
- `StatisticsActions`: estimator ukuran sampel, rekomendasi uji, impor/analisis CSV dan ekspor hasil.
- Adapter `ReadingActions`/`TranslationService` yang mengembalikan hasil lokal dengan label provenance; BYOK tetap consent-gated dan opsional.

Antarmuka wajib berupa kontrak Kotlin biasa, penambahan versi tetap aditif, dan tidak boleh menambah persistence/jaringan Kotlin yang menduplikasi Rust. Saat ini `AppGraph` membuat `LibraryModule()` tanpa service bundle sehingga form simpan dinonaktifkan pada build default.
