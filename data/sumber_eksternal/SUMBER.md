# Sumber data eksternal: kode BPS dan penduduk kabupaten/kota

Diunduh 2026-12-14 (UTC+7).

## 1. Penduduk per kabupaten/kota: SP2020 (BPS)

- Sumber: Badan Pusat Statistik, tabel "Jumlah Penduduk menurut Kabupaten/Kota", hasil Sensus Penduduk 2020 (September 2020).
- Akses: `https://sensus.bps.go.id/topik/tabular/sp2020/1/<id provinsi>/4`. ID `1` untuk tabel nasional per provinsi, dan ID `2`–`35` untuk tabel kabupaten/kota per provinsi. Dibaca satu per satu, 34 provinsi.
- Verifikasi:
  - 514 baris, semua kode unik.
  - Jumlah per provinsi cocok dengan baris TOTAL di sumber, untuk 34 dari 34 provinsi.
  - Total nasional 270.203.917 jiwa, sama dengan TOTAL nasional di tabel BPS.
- File: `penduduk_kabkota_sp2020_bps.csv` (kode menurut SP2020) dan `penduduk_kabkota_sp2020_kode2025.csv` (kode sudah disesuaikan dengan kode 2025).

Catatan:
- SP2020 memakai kode Papua lama (`91`, `94`). Sejak pemekaran 2022, kode Papua berubah menjadi `92`, `95`, `96`, `97`. 26 kabupaten/kota Papua dipetakan ke kode 2025 berdasarkan nama. Kab. Sorong, Kota Sorong, Kab. Raja Ampat, dan seterusnya dipetakan satu lawan satu. Hasilnya 514 dari 514 cocok dengan daftar kode 2025.
- Angka SP2020 adalah jumlah penduduk pada sensus 2020, bukan proyeksi 2025. Proyeksi BPS 2025 per kabupaten/kota belum ditemukan dalam bentuk lengkap.
- Ketentuan penggunaan: data BPS. Cantumkan BPS sebagai sumber.

## 2. Kode BPS dan kode Kemendagri per kabupaten/kota (2025)

- Sumber: repo GitHub `DzakaAl/data-wilayah-indonesia`, berkas `data/kabupaten.csv`. Repo ini tidak resmi. Datanya bersumber dari "Kode Relasi" BPS SIG, periode BPS Semester I 2025 dan Kemendagri 2025 (`https://sig.bps.go.id/kode-relasi`).
- Berkas: `kode_bps_kabkota_dzaka_2025s1.csv`, `kode_bps_README_dzaka.md`.
- Verifikasi: 514 kode Kemendagri di `data/wilayah_geo_kemendagri.csv` (status `ok`) cocok persis dengan kolom `kode_kemendagri` pada sumber ini. Tidak ada selisih.
- Repo ini adalah salinan Kepmendagri 2025 dan periode BPS 2025 Semester I. Cocok dengan kode di repo.

## 3. Sumber pendukung yang diperiksa

- `cahyadsn/wilayah` (MIT): penduduk Dukcapil Kemendagri semester I/2024, total 284.973.643 jiwa. File: `penduduk_kabkota_cahyadsn.sql`. Ini data administrasi kependudukan, bukan sensus.
- `SalzBytes/wilayah_indonesia`: relasi BPS–Kemendagri 2025, 514 kabupaten/kota. Dipakai sebagai pembanding, belum diunduh.

## Belum tersedia

- Proyeksi penduduk BPS 2024 atau 2025 per kabupaten/kota yang lengkap 514 wilayah. Yang ditemukan hanya per provinsi: Jabar, DIY, DKI, Banten, Gorontalo, Jambi.
- Repositori OAI: UPY `repository.upy.ac.id` punya kebijakan metadata yang membolehkan pemakaian ulang untuk tujuan nirlaba. Belum ditambahkan, menunggu keputusan.

## Pencocokan kode (2026-12-15)

- `penduduk_kabkota_sp2020_kode2025.csv`: 514 kab/kota dengan kode BPS 2025 (Dzaka, SIG Kode Relasi 2025 S1) dan jumlah SP2020 BPS. Semua 514 kode Kemendagri `ok` di `data/wilayah_geo_kemendagri.csv` tercakup.
- 26 kab/kota Papua dan Papua Barat memakai kode SP2020 lama (91xx, 94xx) dan dipetakan ke kode 2025 (92xx, 95xx–97xx) lewat nama; semua nama cocok.
- Total nasional 270.203.917 (cocok dengan SP2020).
- Proyeksi BPS 2025 per kab/kota belum diperoleh: PDF publikasi (`webapi.bps.go.id/download.php`) tidak bisa diunduh dari sandbox. Nilai di sini adalah sensus 2020, bukan proyeksi 2025.

## Urutan sumber BPS (2026-12-15)

Sumber utama untuk data BPS adalah WebAPI BPS (`webapi.bps.go.id`) dengan kunci milik pengguna (F57). Bila tidak tersedia, publikasi resmi BPS menjadi sumber berikutnya. Sumber lain diperbolehkan sebagai pelengkap atau cadangan dan dicatat di berkas ini.

Status: WebAPI BPS belum diakses dari sandbox (host di luar daftar yang diizinkan, dan belum ada kunci). Angka di berkas ini berasal dari halaman sensus.bps.go.id.

## Proyeksi 2025 per kab/kota (BPS, 2026-12-15)

- `proyeksi2025_bps_sultra.csv`: 17 kab/kota Sulawesi Tenggara, nilai ribu jiwa 2025. Sumber: tabel BPS Provinsi Sulawesi Tenggara "Jumlah Penduduk Menurut Kabupaten Kota dan Jenis Kelamin di Provinsi Sulawesi Tenggara (ribu jiwa), 2020-2035 (Hasil Proyeksi SP2020)", https://sultra.bps.go.id/id/statistics-table/1/NDU5MyMx/ (terakhir diperbarui 3 Juni 2024; diambil 2026-12-15). Total provinsi 2025 = 2.836,74 (selisih 0,02 karena pembulatan).
- Sulsel: halaman tabel tidak memuat isi di sandbox (konten dinamis). Sumber lain belum didapat.
