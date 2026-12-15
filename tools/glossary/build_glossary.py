#!/usr/bin/env python3
"""Membangun data/glossary_id_en.csv dari label Wikidata (F33).

Hanya menulis entri yang punya label bahasa Indonesia dan Inggris dari Wikidata, lengkap dengan
`sumber` (QID) dan `tanggal`. Tidak ada entri yang ditulis dari ingatan. Pemakaian:

    python3 tools/glossary/build_glossary.py --out data/glossary_id_en.csv [--limit 5000]

Gunakan variabel lingkungan CENDEKIA_CONTACT_EMAIL (opsional) untuk User-Agent yang sopan.
"""
import argparse
import csv
import datetime
import json
import os
import sys
import urllib.parse
import urllib.request

ENDPOINT = "https://query.wikidata.org/sparql"
# Bidang studi dan disiplin akademik (dan turunannya) sebagai cakupan istilah.
QUERY = """
SELECT ?item ?id ?en WHERE {{
  ?item wdt:P31/wdt:P279* wd:Q11862829 .
  ?item rdfs:label ?id . FILTER(LANG(?id) = "id")
  ?item rdfs:label ?en . FILTER(LANG(?en) = "en")
  FILTER(?id != ?en)
}} LIMIT {limit}
"""
HEADER = ["id", "en", "sumber", "tanggal"]


def fetch(limit: int) -> list:
    contact = os.environ.get("CENDEKIA_CONTACT_EMAIL", "").strip()
    agent = "CendekiaGlossaryBuilder/1.0 (https://github.com/akunaiku2-ux/Cendekia2-SikikaAAAA"
    agent += f"; mailto:{contact})" if contact else ")"
    url = ENDPOINT + "?" + urllib.parse.urlencode({"query": QUERY.format(limit=limit), "format": "json"})
    req = urllib.request.Request(url, headers={"Accept": "application/sparql-results+json", "User-Agent": agent})
    with urllib.request.urlopen(req, timeout=120) as resp:
        return json.load(resp)["results"]["bindings"]


def rows(bindings: list, today: str):
    seen = set()
    for b in bindings:
        idv = b["id"]["value"].strip()
        env = b["en"]["value"].strip()
        qid = b["item"]["value"].rsplit("/", 1)[-1]
        key = (idv.lower(), env.lower())
        if not idv or not env or key in seen:
            continue
        seen.add(key)
        yield [idv, env, f"wikidata:{qid}", today]


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", required=True)
    ap.add_argument("--limit", type=int, default=5000)
    args = ap.parse_args()
    today = datetime.datetime.now(datetime.timezone.utc).date().isoformat()
    try:
        data = list(rows(fetch(args.limit), today))
    except Exception as e:  # jaringan gagal: jangan menimpa data yang sudah ada
        print(f"build_glossary: gagal mengambil Wikidata: {e}", file=sys.stderr)
        return 1
    with open(args.out, "w", newline="", encoding="utf-8") as f:
        w = csv.writer(f, lineterminator="\n")
        w.writerow(HEADER)
        w.writerows(data)
    print(f"build_glossary: {len(data)} entri ditulis ke {args.out}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
