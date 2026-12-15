//! Pembangkit binding UniFFI (Kotlin) dari pustaka `cendekia_ffi` yang sudah dikompilasi.
//! Dipanggil oleh `tools/ffi/build_android.sh`; tidak dipakai saat runtime.

fn main() {
    uniffi::uniffi_bindgen_main()
}
