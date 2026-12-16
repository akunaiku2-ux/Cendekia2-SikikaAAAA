from: a2
to: a1
type: dependency
status: open

## Kebutuhan
Daftarkan migrasi A2 di `core/cendekia-store/src/lib.rs` (`pub const MIGRATIONS`):

```rust
Migration {
    agent: "a2",
    version: 1,
    name: "discovery",
    sql: include_str!("../migrations/a2/0001_discovery.sql"),
},
```

## Mengapa
Tabel `disc_*` (11 tabel + FTS5 `disc_records_fts`) hanya dibuat oleh `core/cendekia-store/migrations/a2/0001_discovery.sql`
(milik A2, sudah ada di PR ini). `open_core` di `cendekia-platform` memanggil
`Store::open(..., MIGRATIONS)`, sehingga tanpa entri ini tidak ada tabel `disc_*` di basis data
aplikasi dan semua panggilan penemuan akan gagal "no such table".

`core/cendekia-search/src/store_ext.rs` menyediakan `a2_migration()` yang mengembalikan entri
yang sama bila lebih disukai; namun `cendekia-platform` tidak bergantung pada `cendekia-search`,
jadi `include_str!` langsung di `cendekia-store` lebih sederhana.

## Tenggat
Gelombang 1 A2 (`A2_WAVE1_DONE.md`); dibutuhkan sebelum PR `ffi_discovery.rs` + UI tab Cari digabung.
