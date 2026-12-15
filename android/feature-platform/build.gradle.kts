plugins {
    alias(libs.plugins.android.library)
    alias(libs.plugins.kotlin.android)
    alias(libs.plugins.kotlin.compose)
}

android {
    namespace = "app.cendekia.platform"
    compileSdk = 35
    resourcePrefix = "plat_"

    defaultConfig {
        minSdk = 26
        consumerProguardFiles("consumer-rules.pro")
    }

    buildFeatures {
        compose = true
    }

    lint {
        // Binding UniFFI dibangkitkan dengan android = true (core/cendekia-ffi/uniffi.toml); tanpa pengabaian NewApi.
        lintConfig = file("lint.xml")
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

dependencies {
    implementation(project(":contracts"))
    implementation(project(":core-ui"))
    implementation(platform(libs.androidx.compose.bom))
    implementation(libs.androidx.compose.ui)
    implementation(libs.androidx.compose.material3)
    implementation(libs.androidx.compose.material.icons.core)
    implementation(libs.androidx.navigation.compose)
    implementation(libs.androidx.work.runtime.ktx)
    implementation(libs.androidx.activity.compose)
    implementation(libs.zxing.core)
    implementation(libs.camera.core)
    implementation(libs.camera.camera2)
    implementation(libs.camera.lifecycle)
    implementation(libs.camera.view)
    implementation(libs.kotlinx.coroutines.android)
    // UniFFI memanggil pustaka native lewat JNA (dibutuhkan binding yang dibangkitkan).
    implementation(libs.jna) { artifact { type = "aar" } }
}

// Pustaka Rust (cendekia-ffi) dan binding Kotlin dibangun saat Gradle berjalan, tidak di-commit.
val ffiKotlinDir: File = layout.buildDirectory.get().asFile.resolve("generated/uniffi/kotlin")
val ffiJniDir: File = layout.buildDirectory.get().asFile.resolve("generated/uniffi/jniLibs")

val buildCoreFfi by tasks.registering(Exec::class) {
    workingDir = rootProject.projectDir.parentFile
    commandLine(
        "bash",
        "tools/ffi/build_android.sh",
        ffiJniDir.absolutePath,
        ffiKotlinDir.absolutePath,
    )
    outputs.dir(ffiJniDir)
    outputs.dir(ffiKotlinDir)
    // Binding Kotlin juga disertakan sebagai sumber Java: kompiler Kotlin membacanya dari sana.
    // Input: sumber Rust. Tanpa ini Gradle tidak tahu kapan binding harus dibangun ulang.
    inputs.dir(rootProject.projectDir.parentFile.resolve("core"))
    inputs.file(rootProject.projectDir.parentFile.resolve("Cargo.toml"))
    inputs.file(rootProject.projectDir.parentFile.resolve("tools/ffi/build_android.sh"))
}

android.sourceSets.getByName("main") {
    java.srcDir(ffiKotlinDir)
    jniLibs.srcDir(ffiJniDir)
}

tasks.matching { it.name.matches(Regex("(compile|merge|generate|pre).*(Kotlin|JniLib|Build|Sources).*")) }
    .configureEach { dependsOn(buildCoreFfi) }

// Batas wilayah dan nilai peta F49 disalin dari data/ ke aset saat build, tidak disimpan dua kali di Git.
val geoAssetsDir: File = layout.buildDirectory.get().asFile.resolve("generated/geo/assets")
val copyGeoAssets by tasks.registering(Copy::class) {
    from(rootProject.projectDir.parentFile.resolve("data/geoBoundaries-IDN-ADM2_simplified.geojson"))
    from(rootProject.projectDir.parentFile.resolve("data/nilai_peta_penduduk.csv"))
    into(geoAssetsDir.resolve("geo"))
}

android.sourceSets.getByName("main") {
    assets.srcDir(geoAssetsDir)
}

tasks.matching { it.name.matches(Regex("merge.*Assets")) }.configureEach { dependsOn(copyGeoAssets) }
