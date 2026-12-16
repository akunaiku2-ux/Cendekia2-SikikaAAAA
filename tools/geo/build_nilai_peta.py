#!/usr/bin/env python3
"""Menggabungkan pencocokan geoBoundaries dan penduduk SP2020 (BPS) menjadi data/nilai_peta_penduduk.csv.

Hanya wilayah berstatus `ok` di data/wilayah_geo_kemendagri.csv yang masuk. Wilayah `tinjau`
dan `bukan_wilayah` tidak diberi nilai, sehingga peta menampilkannya abu-abu.
Usage: python3 tools/geo/build_nilai_peta.py
"""
import csv
import pathlib

ROOT = pathlib.Path(__file__).resolve().parents[2]
DATA = ROOT / "data"


def main() -> None:
    penduduk = {}
    with (DATA / "penduduk_kabkota_sp2020.csv").open(encoding="utf-8", newline="") as f:
        for row in csv.DictReader(f):
            penduduk[row["kode_kemendagri"]] = row["penduduk_sp2020"]

    out_rows = []
    with (DATA / "wilayah_geo_kemendagri.csv").open(encoding="utf-8", newline="") as f:
        for row in csv.DictReader(f):
            if row["status"] != "ok":
                continue
            value = penduduk.get(row["kode_kemendagri"])
            if value is None:
                raise SystemExit(f"galat: kode {row['kode_kemendagri']} tidak ada di data penduduk")
            out_rows.append((row["geo_id"], value))

    with (DATA / "nilai_peta_penduduk.csv").open("w", encoding="utf-8", newline="") as f:
        w = csv.writer(f, lineterminator="\n")
        w.writerow(["geo_id", "nilai"])
        w.writerows(out_rows)
    print(f"{len(out_rows)} baris ditulis")


if __name__ == "__main__":
    main()
