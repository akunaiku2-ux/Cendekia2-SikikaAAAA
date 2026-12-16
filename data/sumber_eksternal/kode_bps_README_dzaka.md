# Data Wilayah Indonesia + Kode Pos

Provinsi, kabupaten/kota, kecamatan, dan desa/kelurahan Indonesia, lengkap dengan kode BPS, kode Kemendagri, dan kode pos. Tersedia dalam CSV dan JSON.

Data disusun dari situs BPS dan Pos Indonesia, diambil pada 14 Desember 2026. Repo ini bukan terbitan resmi dan tidak berafiliasi dengan keduanya.

## Isi

| File di `data/` | Baris | Kolom |
|---|---|---|
| `provinsi` | 38 | kode_bps, kode_kemendagri, nama |
| `kabupaten` | 514 | kode_bps, kode_kemendagri, provinsi_bps, nama |
| `kecamatan` | 7.286 | kode_bps, kode_kemendagri, kabupaten_bps, nama |
| `desa` | 83.781 | kode_bps, kode_kemendagri, kecamatan_bps, nama, kode_pos, cara_cocok |
| `desa_perkiraan` | 9 | desa yang kode posnya perkiraan, perlu dikonfirmasi |
| `entri_tanpa_kode_kemendagri` | 509 | entri BPS yang belum berkode Kemendagri, tidak dimasukkan ke `desa` |

Tidak ada nilai kosong di file utama. Simpan semua kode sebagai teks, bukan angka.

## Sumber

- **Wilayah dan kode:** Badan Pusat Statistik, "Kode Relasi", periode BPS 2025 semester 1 dan Kemendagri 2025. <https://sig.bps.go.id/kode-relasi>, diakses 14 Desember 2026.
- **Kode pos:** Pos Indonesia, "Kodepos Indonesia". <https://kodepos.posindonesia.co.id/>, diakses 14 Desember 2026.

## Cara kode pos dicocokkan

Kedua sumber tidak punya kode yang sama, jadi desa dipasangkan lewat nama kabupaten, kecamatan, dan desa.

Cara pencocokan tiap desa dicatat di kolom `cara_cocok`:

| `cara_cocok` | Arti | Desa |
|---|---|---|
| persis | Nama desa sama di kecamatan yang sama | 82.160 |
| mirip | Ejaan mirip di kecamatan yang sama | 822 |
| satu kode pos sekecamatan | Nama desa tidak ditemukan, tetapi kecamatannya hanya punya satu kode pos | 392 |
| beda kecamatan | Kecamatan tidak dikenali, nama desa hanya ada satu di kabupaten itu | 366 |
| beda ejaan | Dipasangkan manual, misalnya "Sungai Alam" dan "Sei Alam" | 32 |
| perkiraan | Tidak ditemukan, memakai kode pos dari kecamatan yang sama | 9 |

Hasilnya juga dibandingkan dengan [laravel-indonesian-territory](https://github.com/caturseptian/laravel-indonesian-territory), yang juga memakai data Pos Indonesia: 72.312 dari 72.342 desa yang bisa dibandingkan punya kode pos sama.

## Keterbatasan

- Desa persiapan dan unit transmigrasi yang belum berkode Kemendagri tidak dimasukkan.
- Sebagian nagari persiapan di Sumatera Barat berbagi kode Kemendagri dengan nagari induknya, jadi pakai `kode_bps` sebagai kunci unik.
- Sepuluh desa di Kepulauan Banda menunjuk kecamatan `8103011` yang tidak ada di daftar BPS. Di sini dipasangkan ke Kec. Banda (`8103010`) sesuai kode Kemendagrinya.
- Nama mengikuti ejaan BPS.

## Memperbarui data

Butuh Python 3, tanpa pustaka tambahan. Jalankan dari folder utama repo:

```bash
python3 skrip/ambil.py
python3 skrip/susun.py
```

Pengambilan butuh sekitar 1.100 permintaan dengan jeda 1,5 detik. Hasil mentahnya disimpan di `mentah/`, jadi bisa dilanjutkan kalau terputus. Hapus folder itu untuk mengambil ulang dari awal.

## Koreksi

Laporkan lewat Issue dengan menyertakan kode BPS desa, data yang benar, dan sumbernya.

## Lisensi

- **Skrip:** MIT, lihat `skrip/LICENSE`.
- **Data wilayah:** mengikuti [ketentuan penggunaan BPS](https://www.bps.go.id/id/term-of-use). Cantumkan BPS sebagai sumber.
- **Data kode pos:** hak tetap pada Pos Indonesia. Situsnya tidak mencantumkan ketentuan penyebaran ulang.
