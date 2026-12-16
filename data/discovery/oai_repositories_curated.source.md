# oai_repositories_curated.json

Daftar kurasi repositori OAI-PMH Indonesia untuk F04 (skripsi/tesis) dan F05 (jurnal OJS) bagian
Agen 2. Dipakai bila `data/oai_repositories.json` milik Agen 1 masih kosong (`[]`); daftar ini
dibundel lewat `cendekia_sources::oai_repositories::curated()`.

## Cara verifikasi

Setiap entri diverifikasi pada **2026-12-16** dengan memanggil `verb=Identify` ke endpoint OAI
yang tercantum dan memeriksa bahwa respons berupa dokumen OAI-PMH 2.0 yang valid (memuat
`repositoryName`, `baseURL`, dan nama perangkat lunak). Verifikasi hanya pada `Identify`; belum
ada panen `ListRecords` penuh.

Perangkat lunak dibaca dari atribut `deletedRecord`/`adminEmail`/`toolkit` atau teks respons
`Identify`:

| Entri | Endpoint | Perangkat lunak | Provinsi |
|---|---|---|---|
| Lumbung Pustaka UNY | `https://eprints.uny.ac.id/cgi/oai2` | EPrints 3.3.16 | DI Yogyakarta |
| DSpace UII | `https://dspace.uii.ac.id/oai/request` | DSpace | DI Yogyakarta |
| UIN Sunan Kalijaga | `https://digilib.uin-suka.ac.id/cgi/oai2` | EPrints 3.3.16 | DI Yogyakarta |
| UIN Ar-Raniry Banda Aceh | `https://repository.ar-raniry.ac.id/cgi/oai2` | EPrints 3.4.3 | Aceh |
| Universitas Perintis Indonesia | `https://repo.upertis.ac.id/cgi/oai2` | EPrints 3.3.16 | Sumatera Barat |
| Universitas Muhammadiyah Palembang | `https://repository.um-palembang.ac.id/cgi/oai2` | EPrints 3.4.7 | Sumatera Selatan |
| UIN Sultan Syarif Kasim Riau | `https://repository.uin-suska.ac.id/cgi/oai2` | EPrints 3.3.16 | Riau |
| UMM Institutional Repository | `https://eprints.umm.ac.id/cgi/oai2` | EPrints 3.4.4 | Jawa Timur |
| UMS ETD-db | `https://eprints.ums.ac.id/cgi/oai2` | EPrints 3.3.15 | Jawa Tengah |
| IPB Scientific Repository | `https://repository.ipb.ac.id/oai/request` | DSpace | Jawa Barat |
| Universitas Terbuka Repository | `https://repository.ut.ac.id/cgi/oai2` | EPrints 3.4.6 | Banten |
| AJIE (UII) | `https://journal.uii.ac.id/ajie/oai` | OJS 3.3.0.10 | DI Yogyakarta |
| Jurnal Ilmu Sosial dan Ilmu Politik (UGM) | `https://journal.ugm.ac.id/jsp/oai` | OJS 2.4.8.1 | DI Yogyakarta |
| Indonesian Journal of Primary Education (UPI) | `https://ejournal.upi.edu/index.php/IJPE/oai` | OJS 2.4.8.5 | Jawa Barat |
| Jurnal Administrasi Kesehatan Indonesia (UNAIR) | `https://e-journal.unair.ac.id/JAKI/oai` | OJS 3.3.0.10 | Jawa Timur |

Endpoint yang gagal `Identify` saat verifikasi (HTTP 500/galat/timeout) **tidak** dimasukkan:
`repository.upiyptk.ac.id`, `digilib.uinsby.ac.id`, `etd.repository.ugm.ac.id`,
`digilib.uns.ac.id`, `repository.usk.ac.id`, `etd.unsyiah.ac.id`, `jurnal.usk.ac.id` (halaman
pemeliharaan), `journal.unnes.ac.id`, `repository.unand.ac.id`, `scholar.unand.ac.id`,
`repository.unimal.ac.id`, `lontar.ui.ac.id`, `repository.telkomuniversity.ac.id`,
`digilib.unila.ac.id`, `repository.unhas.ac.id`.

## Lisensi dan pemakaian ulang

Metadata `oai_dc` dipublikasikan untuk dipanen lewat protokol OAI-PMH (syarat umum OAI-PMH:
atribusi ke repositori asal dan tautan ke rekaman kanonis). Beberapa server EPrints belum
mengisi kebijakan metadata (`No metadata policy defined`); aplikasi tetap menautkan ke rekaman
asal dan menampilkan nama repositori sebagai sumber. Teks lengkap tiap karya mengikuti lisensi
masing-masing rekaman; aplikasi tidak menyalin berkas.

## Pembaruan

Tambahkan entri baru hanya setelah `verb=Identify` (dan sebaiknya satu `ListRecords` kecil)
diverifikasi; catat tanggal di `last_checked`. Tandai entri yang gagal dengan `"status": "mati"`
agar dilewati `alive()` tanpa dihapus.
