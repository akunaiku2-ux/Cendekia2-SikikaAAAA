# Verifikasi repositori OAI-PMH untuk F56 (2026-12-16)

Aturan: repositori hanya masuk `data/oai_repositories.json` bila kebijakan metadatanya terbuka dan terverifikasi lewat `verb=Identify`. Kebijakan kosong berarti tidak ada hak yang diberikan.

| Repositori | Endpoint | Hasil Identify | Kebijakan metadata | Keputusan |
|---|---|---|---|---|
| Universitas PGRI Yogyakarta (UPY) | repository.upy.ac.id/cgi/oai2 | OK (EPrints 3.3.14) | Akses gratis; boleh dipakai ulang tanpa izin **untuk tujuan nirlaba**, dengan atribusi | Belum dimasukkan. Menunggu keputusan pemilik: apakah penggunaan di APK gratis ini dianggap nirlaba |
| Universitas Negeri Yogyakarta (UNY) | eprints.uny.ac.id/cgi/oai2 | OK (EPrints 3.3.16) | "No metadata policy defined" | Ditolak: tidak ada hak |
| UNAIR | repository.unair.ac.id/cgi/oai2 | OK (EPrints 3.3.16) | "No metadata policy defined" | Ditolak: tidak ada hak |
| UMS | eprints.ums.ac.id/cgi/oai2 | OK (EPrints 3.3.15) | "No metadata policy defined" | Ditolak: tidak ada hak |
| UNILA | digilib.unila.ac.id/cgi/oai2 | HTTP 500 | - | Belum bisa diverifikasi |
| UPI | - | Gagal diakses | - | Belum bisa diverifikasi |

Sebelumnya (2026-12-14): USU, UNDIP, Upertis, UNM, UPI ditolak; UI, ITB, UGM, Andalas, UNSRI gagal diakses.

Status `data/oai_repositories.json` tetap `[]`. Rilis `index-latest` tidak diperbarui.
