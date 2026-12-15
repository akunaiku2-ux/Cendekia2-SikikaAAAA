# UniFFI memakai JNA lewat refleksi; kelas yang dipanggil native harus dipertahankan.
-keep class com.sun.jna.** { *; }
-keep class * implements com.sun.jna.** { *; }
-dontwarn java.awt.**
-keep class uniffi.** { *; }
# ZXing core (pembuat QR, F54) dipakai hanya untuk membuat gambar; R8 tidak boleh gagal karena rujukan
# ke kelas yang tidak ada di Android.
-dontwarn com.google.zxing.**
