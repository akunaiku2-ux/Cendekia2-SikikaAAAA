#!/usr/bin/env python3
"""Membangun data/kode_bps_geo.csv: kode BPS ↔ geo_id geoBoundaries lewat kode Kemendagri.

Hanya wilayah berstatus `ok`. Gagal bila ada kode Kemendagri tanpa padanan BPS atau kode BPS ganda.
Usage: python3 tools/geo/build_kode_bps_geo.py
"""
import csv
import pathlib

ROOT = pathlib.Path(__file__).resolve().parents[2]
DATA = ROOT / "data"


def main() -> None:
    with (DATA / "sumber_eksternal" / "penduduk_kabkota_sp2020_kode2025.csv").open(encoding="utf-8", newline="") as f:
        bps = {row["kode_kemendagri"]: row["kode_bps"] for row in csv.DictReader(f)}
    with (DATA / "wilayah_geo_kemendagri.csv").open(encoding="utf-8", newline="") as f:
        geo = [r for r in csv.DictReader(f) if r["status"] == "ok"]

    rows = []
    for g in sorted(geo, key=lambda r: r["kode_kemendagri"]):
        kode_bps = bps.get(g["kode_kemendagri"])
        if kode_bps is None:
            raise SystemExit(f"galat: kode Kemendagri {g['kode_kemendagri']} tidak punya padanan BPS")
        rows.append([kode_bps, g["geo_id"], g["kode_kemendagri"], g["nama_geo"], g["nama_kemendagri"]])
    if len({r[0] for r in rows}) != len(rows) or len({r[1] for r in rows}) != len(rows):
        raise SystemExit("galat: kode BPS atau geo_id ganda")

    with (DATA / "kode_bps_geo.csv").open("w", encoding="utf-8", newline="") as f:
        w = csv.writer(f, lineterminator="\n")
        w.writerow(["kode_bps", "geo_id", "kode_kemendagri", "nama_geo", "nama_kemendagri"])
        w.writerows(rows)
    print(f"{len(rows)} baris ditulis")


if __name__ == "__main__":
    main()
