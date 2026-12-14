# UniFFI memakai JNA lewat refleksi; kelas yang dipanggil native harus dipertahankan.
-keep class com.sun.jna.** { *; }
-keep class * implements com.sun.jna.** { *; }
-dontwarn java.awt.**
-keep class uniffi.** { *; }
