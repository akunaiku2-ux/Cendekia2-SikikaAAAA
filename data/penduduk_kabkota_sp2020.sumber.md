# Sumber penduduk peta (F49)

- **Nilai**: `penduduk_kabkota_sp2020.csv`, 514 kabupaten/kota, hasil Sensus Penduduk 2020 (SP2020, September 2020), total 270.203.917 jiwa. Sama dengan total nasional SP2020.
- **Sumber**: BPS, tabel SP2020 per kabupaten/kota, https://sensus.bps.go.id/topik/tabular/sp2020/1/{id}/4 (id provinsi 1–35). Diambil 2026-12-15.
- **Pemetaan kode**: kode BPS ke kode Kemendagri lewat `data/sumber_eksternal/penduduk_kabkota_sp2020_kode2025.csv` (kode BPS 2025 dari DzakaAl/data-wilayah-indonesia, CC0; data wilayah mengikuti BPS). 26 kab/kota Papua dan Papua Barat dipetakan lewat nama, karena kode SP2020 lama.
- **Batasan**: angka ini sensus 2020, bukan proyeksi 2025. Proyeksi BPS 2025 per kab/kota belum tersedia di repo (lihat `data/sumber_eksternal/SUMBER.md`).
- **Pembangun**: `tools/geo/build_nilai_peta.py` → `data/nilai_peta_penduduk.csv`.

## Kode BPS ↔ geoBoundaries (`kode_bps_geo.csv`)

- 514 baris, satu per kab/kota `ok`. Dibangun oleh `tools/geo/build_kode_bps_geo.py` dari `wilayah_geo_kemendagri.csv` dan `sumber_eksternal/penduduk_kabkota_sp2020_kode2025.csv`.
- `kode_wilayah_override.csv` kosong: tidak ada wilayah yang perlu pengecualian, karena pemetaan kode BPS ↔ Kemendagri satu-satu untuk 514 wilayah.
