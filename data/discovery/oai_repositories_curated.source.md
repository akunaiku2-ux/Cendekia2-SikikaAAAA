# oai_repositories_curated.json

Daftar kurasi repositori OAI-PMH Indonesia untuk F04 (skripsi/tesis) dan F05 (jurnal OJS) bagian
Agen 2. Dipakai bila `data/oai_repositories.json` milik Agen 1 masih kosong (`[]`); daftar ini
dibundel lewat `cendekia_sources::oai_repositories::curated()`.

**Aturan seleksi (direkonsiliasi 2026-12-16 dengan `data/sumber_eksternal/OAI_VERIFIKASI.md`
milik Agen 1):** repositori hanya masuk bila (1) `verb=Identify` berhasil dan (2) kebijakan
metadata yang terbuka terverifikasi (lisensi CC, kebijakan metadata eksplisit, atau kebijakan
repositori yang membolehkan panen metadata). Server EPrints yang menjawab `No metadata policy
defined` (bawaan EPrints: "if in doubt assume that NO rights at all are granted to this data")
**ditolak** walaupun `Identify`-nya sehat. Karena itu daftar menyusut dari 15 menjadi **5** entri:
1 repositori EPrints + 4 jurnal OJS.

## Cara verifikasi

Setiap entri diverifikasi pada **2026-12-16** dengan memanggil `verb=Identify` ke endpoint OAI
yang tercantum dan memeriksa bahwa respons berupa dokumen OAI-PMH 2.0 yang valid (memuat
`repositoryName`, `baseURL`, dan nama perangkat lunak). Verifikasi hanya pada `Identify`; belum
ada panen `ListRecords` penuh.

Perangkat lunak dibaca dari atribut `deletedRecord`/`adminEmail`/`toolkit` atau teks respons
`Identify`:

| Entri | Endpoint | Perangkat lunak | Dasar kebijakan metadata | Provinsi |
|---|---|---|---|---|
| Universitas Muhammadiyah Palembang | `https://repository.um-palembang.ac.id/cgi/oai2` | EPrints 3.4.7 | `Identify` + halaman `policies.html`: metadata "may be freely accessed, harvested, and re-used in any medium without prior permission for academic, educational, indexing, and non-commercial purposes", dengan tautan ke URI asli | Sumatera Selatan |
| AJIE (UII) | `https://journal.uii.ac.id/ajie/oai` | OJS 3.3.0.10 | Lisensi CC BY-SA 4.0 (halaman *Copyright and License Statement*) | DI Yogyakarta |
| Jurnal Ilmu Sosial dan Ilmu Politik (UGM) | `https://journal.ugm.ac.id/jsp/oai` | OJS 2.4.8.1 | Lisensi CC BY-SA 4.0 per artikel | DI Yogyakarta |
| Indonesian Journal of Primary Education (UPI) | `https://ejournal.upi.edu/index.php/IJPE/oai` | OJS 2.4.8.5 | Lisensi CC BY-SA 4.0 (halaman *Editorial Policies* + *About*) | Jawa Barat |
| Jurnal Administrasi Kesehatan Indonesia (UNAIR) | `https://e-journal.unair.ac.id/JAKI/oai` | OJS 3.3.0.10 | Lisensi CC BY-SA 4.0 (halaman *Editorial Policies* — Copyright Notice) | Jawa Timur |

Ditolak karena `No metadata policy defined` (bawaan EPrints, "NO rights at all are granted") pada
`Identify` 2026-12-16: `eprints.uny.ac.id`, `digilib.uin-suka.ac.id`,
`repository.ar-raniry.ac.id`, `repo.upertis.ac.id`, `repository.uin-suska.ac.id`,
`eprints.umm.ac.id`, `eprints.ums.ac.id`, `repository.ut.ac.id`; DSpace `dspace.uii.ac.id` dan
`repository.ipb.ac.id` tidak mencantumkan kebijakan metadata di `Identify` maupun OpenDOAR
(rec. 10793 dan 2049: "no policy links"). Daftar lengkap penolakan juga dicatat di
`data/sumber_eksternal/OAI_VERIFIKASI.md` dan `docs/limits/A2.md`.

Endpoint yang gagal `Identify` saat verifikasi (HTTP 500/galat/timeout) **tidak** dimasukkan:
`repository.upiyptk.ac.id`, `digilib.uinsby.ac.id`, `etd.repository.ugm.ac.id`,
`digilib.uns.ac.id`, `repository.usk.ac.id`, `etd.unsyiah.ac.id`, `jurnal.usk.ac.id` (halaman
pemeliharaan), `journal.unnes.ac.id`, `repository.unand.ac.id`, `scholar.unand.ac.id`,
`repository.unimal.ac.id`, `lontar.ui.ac.id`, `repository.telkomuniversity.ac.id`,
`digilib.unila.ac.id`, `repository.unhas.ac.id`.

## Lisensi dan pemakaian ulang

Setiap entri lolos aturan kebijakan metadata di atas. Untuk jurnal OJS, artikel berlisensi
CC BY-SA 4.0 sehingga metadata dan tautan aman dipakai dengan atribusi. Untuk UM Palembang,
kebijakan repositori membolehkan panen metadata non-komersial dengan tautan ke URI rekaman.
Aplikasi tetap menautkan ke rekaman kanonis dan menampilkan nama repositori sebagai sumber; teks
lengkap mengikuti lisensi masing-masing rekaman dan aplikasi tidak menyalin berkas.

## Pembaruan

Tambahkan entri baru hanya setelah `verb=Identify` (dan sebaiknya satu `ListRecords` kecil)
diverifikasi; catat tanggal di `last_checked`. Tandai entri yang gagal dengan `"status": "mati"`
agar dilewati `alive()` tanpa dihapus.
