plugins { id("com.android.library") }

android {
    namespace = "dev.ferrousnative"
    compileSdk = 36
    defaultConfig {
        minSdk = 24
        consumerProguardFiles("consumer-rules.pro")
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

kotlin { explicitApi() }

dependencies {
    // Keep in step with scripts/fetch-hermes.sh.
    implementation("com.facebook.hermes:hermes-android:260318099.0.9")
    // Hermes needs this for locale-aware functions, but does not say so.
    implementation("com.facebook.fbjni:fbjni:0.7.0")
    testImplementation("junit:junit:4.13.2")
}
