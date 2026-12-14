#!/usr/bin/env bash
# Penegakan kepemilikan jalur (dokumen koordinasi 2.4).
# Usage: check_ownership.sh <nama-branch> <ref-dasar>
# Branch `aN/...` menentukan pemilik. Branch lain diperlakukan sebagai a1 (koordinator)
# dan hanya dilaporkan, tidak digagalkan; lihat docs/decisions/A1.md.
set -euo pipefail

branch="${1:?nama branch}"
base="${2:-origin/main}"
root="$(cd "$(dirname "$0")/../.." && pwd)"
owners="$root/docs/OWNERSHIP.yml"

if [[ "$branch" =~ ^(a[123])/ ]]; then
  owner="${BASH_REMATCH[1]}"
  enforce=1
else
  owner="a1"
  enforce=0
fi

# Muat glob milik $owner dari OWNERSHIP.yml (format: "key:" lalu "  - glob").
allowed=()
in_block=0
while IFS= read -r line; do
  if [[ "$line" =~ ^([a-z0-9]+):[[:space:]]*$ ]]; then
    [[ "${BASH_REMATCH[1]}" == "$owner" ]] && in_block=1 || in_block=0
  elif [[ $in_block -eq 1 && "$line" =~ ^[[:space:]]+-[[:space:]]+(.+)$ ]]; then
    allowed+=("${BASH_REMATCH[1]}")
  fi
done < "$owners"

mapfile -t changed < <(git -C "$root" diff --name-only "$base...HEAD")
violations=()
for f in "${changed[@]}"; do
  [[ -z "$f" ]] && continue
  ok=0
  for pat in "${allowed[@]}"; do
    # Pola tanpa `/` di akhir dicocokkan persis; `*` bash mencakup `/`.
    # shellcheck disable=SC2053
    if [[ "$f" == $pat ]]; then ok=1; break; fi
  done
  [[ $ok -eq 0 ]] && violations+=("$f")
done

echo "branch=$branch owner=$owner enforce=$enforce changed=${#changed[@]} outside=${#violations[@]}"
if [[ ${#violations[@]} -gt 0 ]]; then
  printf '  di luar jalur %s: %s\n' "$owner" "${violations[@]}"
  if [[ $enforce -eq 1 ]]; then
    echo "GAGAL: perubahan di luar jalur milik $owner (R1)." >&2
    exit 1
  fi
  echo "Catatan: branch tanpa prefiks aN/ hanya dilaporkan."
fi
echo "OK"
