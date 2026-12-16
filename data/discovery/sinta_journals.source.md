# sinta_journals.json

Berkas lencana SINTA (F14/F05) untuk `cendekia_sources::sinta::SintaIndex`. Berisi **array kosong
`[]`** karena belum ada sumber data akreditasi SINTA yang lisensi/syaratnya mengizinkan penggunaan
ulang dari repositori ini (dokumen 5.6 melarang *scraping* SINTA dan Portal Garuda).

Format satu entri (lihat `SintaEntry` di `core/cendekia-sources/src/sinta.rs`):

```json
{"issn":"0378-5955","e_issn":"2049-3630","name":"Nama Jurnal","akreditasi":"S2","peringkat":null,"sumber":"<sumber sah>","tanggal":"YYYY-MM-DD"}
```

Bila kelak ada sumber sah (mis. izin tertulis pemilik data atau berkas yang diterbitkan dengan
lisensi terbuka), isi array tersebut, catat sumber dan tanggal per baris, lalu perbarui baris
F14/F05 di `docs/limits/A2.md`. Selama kosong, lencana SINTA tidak ditampilkan dan halaman jurnal
hanya menampilkan ISSN, penerbit, dan status DOAJ.
