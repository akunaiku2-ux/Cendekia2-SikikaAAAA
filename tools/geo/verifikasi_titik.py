#!/usr/bin/env python3
"""Memverifikasi ulang status `tinjau` di data/wilayah_geo_kemendagri.csv dengan titik perwakilan.

Aturan naik ke `ok` (keduanya harus terpenuhi):
- titik perwakilan poligon geoBoundaries berada di dalam poligon kabupaten/kota Kemendagri, DAN
- IoU >= 0,3, atau titik perwakilan kabupaten/kota juga berada di dalam poligon geoBoundaries.
Baris lain tetap `tinjau`. Tanpa --apply hanya dicetak.

Sumber poligon kabupaten/kota: db/wilayah_level_1_2.sql dari github.com/cahyadsn/wilayah (MIT).
Usage: python3 tools/geo/verifikasi_titik.py <path wilayah_level_1_2.sql> [--apply]
"""
import csv
import json
import pathlib
import re
import sys

from shapely.geometry import Polygon, shape
from shapely.ops import unary_union
from shapely.validation import make_valid

ROOT = pathlib.Path(__file__).resolve().parents[2]
DATA = ROOT / "data"


def load_polygons(sql_path: pathlib.Path) -> dict:
    out = {}
    pat = re.compile(
        r"^\('([0-9.]+)','(?:[^']|'')*','(?:[^']|'')*', ?[^,]+, ?[^,]+, ?[^,]+, ?[^,]+, ?[^,]+, ?\d+, "
        r"'(.*)', ?\d+\)[,;]?\s*$"
    )
    for line in sql_path.read_text(encoding="utf-8").splitlines():
        m = pat.match(line)
        if not m or len(m.group(1)) != 5:
            continue
        rings = []

        def walk(x):
            if x and isinstance(x[0], (int, float)):
                return
            if x and isinstance(x[0][0], (int, float)):
                rings.append([(p[1], p[0]) for p in x])  # [lat, lon] -> (lon, lat)
                return
            for y in x:
                walk(y)

        walk(json.loads(m.group(2)))
        parts = [make_valid(Polygon(r)) for r in rings if len(r) >= 3]
        parts = [p.buffer(0) if not p.is_valid else p for p in parts]
        out[m.group(1)] = unary_union(parts)
    return out


def main() -> None:
    if len(sys.argv) < 2:
        raise SystemExit(__doc__)
    apply = "--apply" in sys.argv
    kab = load_polygons(pathlib.Path(sys.argv[1]))
    geo = {}
    with (DATA / "geoBoundaries-IDN-ADM2_simplified.geojson").open(encoding="utf-8") as f:
        for ft in json.load(f)["features"]:
            geo[ft["properties"]["shapeID"]] = make_valid(shape(ft["geometry"]))

    path = DATA / "wilayah_geo_kemendagri.csv"
    with path.open(encoding="utf-8", newline="") as f:
        reader = csv.DictReader(f)
        fields = reader.fieldnames
        rows = list(reader)

    naik = 0
    for row in rows:
        if row["status"] != "tinjau" or not row["kode_kemendagri"]:
            continue
        g = geo[row["geo_id"]]
        c = kab[row["kode_kemendagri"]]
        inter = g.intersection(c).area
        iou = inter / max(g.union(c).area, 1e-12)
        g_in_c = c.contains(g.representative_point())
        c_in_g = g.contains(c.representative_point())
        ok = g_in_c and (iou >= 0.3 or c_in_g)
        print(f"{row['nama_geo']:26s} {row['kode_kemendagri']:6s} naik={ok!s:5s} iou={iou:.3f}")
        if ok and apply:
            row["status"] = "ok"
            row["catatan"] = (row["catatan"] + "; diverifikasi titik perwakilan").strip("; ")
            naik += 1

    if apply:
        with path.open("w", encoding="utf-8", newline="") as f:
            w = csv.DictWriter(f, fieldnames=fields, lineterminator="\n")
            w.writeheader()
            w.writerows(rows)
        print(f"{naik} baris naik ke ok")


if __name__ == "__main__":
    main()
