---
type: integration-request
from: a3
to: a1
status: open
---

Mohon `cendekia-store::MIGRATIONS` mengikutsertakan file `migrations/a3/0001_library.sql` (dan migrasi A3 berikutnya) melalui mekanisme registri migrasi yang sudah ada. Pemilik A3 tidak mengubah `core/cendekia-store/src/lib.rs` menurut tabel kepemilikan. Saat ini `LibraryService::new` menjalankan schema A3 secara idempoten langsung agar layanan terisolasi dapat diinisialisasi, tetapi ini belum menggantikan pencatatan `schema_versions` pada migrasi aplikasi.

Bukti/tes yang perlu dipertahankan: migrasi A3 berjalan sekali, tercatat di `schema_versions(agent='a3', version=1)`, dan aman dijalankan ulang. Tidak ada perubahan pada kontrak publik yang diminta.
