#!/usr/bin/env bash
# Memposting keluaran galat sebuah langkah CI sebagai komentar PR (dipakai bila log job tidak dapat diakses).
# Usage: post_failure.sh <nama-langkah> <berkas-log>. Tanpa PR_NUMBER (mis. push ke main) tidak melakukan apa pun.
set -uo pipefail
name="${1:?nama langkah}"
log="${2:?berkas log}"
if [[ -z "${PR_NUMBER:-}" ]]; then
  exit 0
fi
body="$(mktemp)"
{
  echo "### Galat CI: ${name}"
  echo '```'
  tail -c 50000 "$log" 2>/dev/null || echo "(log kosong)"
  echo '```'
} > "$body"
gh pr comment "$PR_NUMBER" --body-file "$body" || true
