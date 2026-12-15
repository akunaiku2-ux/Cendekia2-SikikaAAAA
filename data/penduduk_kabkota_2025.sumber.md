# Sumber data wilayah dan penduduk (F49)

- **Nilai penduduk**: `penduduk_kabkota_2025.csv`, 514 kabupaten/kota (kode Kemendagri `PP.KK`), total 284.973.643 jiwa (jumlah 514 kab/kota = jumlah 38 provinsi).
- **Sumber**: repositori `cahyadsn/wilayah` (MIT), berkas `db/wilayah_level_1_2.sql` dan `db/wilayah_penduduk.sql`, sesuai Kepmendagri No. 300.2.2-2138 Tahun 2025. Diambil 2026-12-15 dari GitHub.
- **Catatan**: sumber penduduk pada repo tersebut tidak dijelaskan lebih rinci dalam berkas; sebelum rilis, verifikasi ke publikasi BPS (kode BPS bisa berbeda dari kode Kemendagri untuk sebagian wilayah).

# Pencocokan geoBoundaries (`wilayah_geo_kemendagri.csv`)

- **Geometri**: `data/geoBoundaries-IDN-ADM2_simplified.geojson` (geoBoundaries, lisensi ODbL, HDX).
- **Cara cocok**: nama yang dinormalisasi, lalu bila ada kembar dipilih poligon dengan IoU terbesar; alias untuk nama yang berbeda (lihat kolom `catatan`).
- **status**: `ok` = jarak pusat poligon <= 0,3 derajat dan IoU >= 0,05; `tinjau` = perlu dicek manual; `bukan_wilayah` = danau/hutan/waduk, tidak diwarnai.
- Hasil: 519 fitur; 514 `ok`, 0 `tinjau`, 5 `bukan_wilayah`; 514 kabupaten/kota tercakup tanpa duplikat.
- Hasil: 519 fitur; 513 `ok`, 1 `tinjau` (Jember), 5 `bukan_wilayah`; 514 kabupaten/kota tercakup tanpa duplikat.
- Naik ke `ok` lewat verifikasi titik perwakilan (`tools/geo/verifikasi_titik.py`): titik perwakilan poligon geoBoundaries berada di dalam kabupaten/kota, dan IoU >= 0,3 atau sebaliknya.
- Kode BPS belum dipakai: daftar kode BPS (SIG BPS 2026, Kaggle) tidak bisa diunduh dari sandbox. Kolom `kode_kemendagri` harus dipetakan ke kode BPS sebelum angka BPS dipakai.

- Kode 11 wilayah dicek ke sumber web (dokumen Kemendagri dan turunan yang mengutipnya): Bengkulu Tengah 17.09, Kota Langsa 11.74, Kota Tanjung Pinang 21.72, Kota Pontianak 61.71, Kota Kendari 74.71, Kota Semarang 33.74, Manokwari 92.02, Serdang Bedagai 12.18, Tulang Bawang Barat 18.12, Pangandaran 32.18; Maluku Tenggara Barat (sebelum 2019) = Kepulauan Tanimbar 81.03.
- Jember 35.09 diverifikasi: SK Kemendagri 100.1.1-6117 Tahun 2022 (lampiran) dan turunan Wikipedia/kodepos.
- Jember (35.09) belum pasti: sumber yang ditemukan saling bertentangan.
