#!/usr/bin/env bash
# Membangun pustaka Rust (arm64-v8a) dan binding Kotlin UniFFI untuk modul Android.
# Usage: build_android.sh <dir-jniLibs-keluaran> <dir-kotlin-keluaran>
# Prasyarat: rustup target aarch64-linux-android, cargo-ndk, dan NDK (ANDROID_NDK_HOME).
set -euo pipefail

root="$(cd "$(dirname "$0")/../.." && pwd)"
jni_out="${1:?direktori jniLibs}"
kt_out="${2:?direktori Kotlin}"
cd "$root"

# Pustaka untuk perangkat (arm64-v8a) dimasukkan ke jniLibs.
cargo ndk -t arm64-v8a -o "$jni_out" build -p cendekia-ffi --release

# Pustaka host profil debug dipakai untuk membangkitkan binding Kotlin. Profil release memakai
# `strip = true` dan LTO, yang menghapus simbol metadata UniFFI sehingga tidak ada yang dihasilkan.
cargo build -p cendekia-ffi
rm -rf "$kt_out"
mkdir -p "$kt_out"
cargo run -p cendekia-ffi --bin uniffi-bindgen -- generate \
  --library target/debug/libcendekia_ffi.so \
  --language kotlin \
  --config core/cendekia-ffi/uniffi.toml \
  --no-format \
  --out-dir "$kt_out"

# Galat jelas bila pembangkit tidak menulis berkas Kotlin (jalur keluaran berbeda dari yang diharapkan).
kt_files="$(find "$kt_out" -name '*.kt' -print)"
if [[ -z "$kt_files" ]]; then
  echo "galat: binding Kotlin tidak dihasilkan di $kt_out" >&2
  echo "isi keluaran:" >&2
  find "$kt_out" -print >&2 || true
  echo "pustaka host:" >&2
  ls -la target/debug/*.so >&2 || true
  exit 1
fi
echo "Binding Kotlin:"
echo "$kt_files"
