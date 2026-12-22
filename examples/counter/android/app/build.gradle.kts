import javax.inject.Inject

plugins { id("com.android.application") }

val repository = rootDir.resolve("../../..").canonicalFile

// For example: ./gradlew assembleDebug -Pabis=x86_64
val abis = providers.gradleProperty("abis").getOrElse("arm64-v8a,x86_64").split(",")

android {
    namespace = "dev.ferrousnative.counter"
    compileSdk = 36
    ndkVersion = "28.2.13676358"
    defaultConfig {
        applicationId = "dev.ferrousnative.counter"
        minSdk = 24
        targetSdk = 36
        versionCode = 1
        versionName = "0.1.0"
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        ndk { abiFilters += abis }
    }
    buildTypes {
        release {
            isMinifyEnabled = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"))
            // So that anyone can install the example. A real app needs its own key.
            signingConfig = signingConfigs["debug"]
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    testOptions {
        unitTests.isIncludeAndroidResources = true
        // An emulator that Gradle manages: ./gradlew phoneDebugAndroidTest
        managedDevices.localDevices.create("phone") {
            device = "Pixel 6"
            apiLevel = 35
            systemImageSource = "aosp"
            testedAbi = "x86_64"
        }
    }
}

dependencies {
    implementation(project(":ferrous-native"))
    testImplementation("junit:junit:4.13.2")
    testImplementation("org.robolectric:robolectric:4.18.1")
    androidTestImplementation("androidx.test:runner:1.7.0")
    androidTestImplementation("androidx.test.ext:junit:1.3.0")
    androidTestImplementation("androidx.test.uiautomator:uiautomator:2.3.0")
}

/** Runs a command that fills a folder with generated files. */
abstract class Generate @Inject constructor(private val exec: ExecOperations) : DefaultTask() {
    @get:Input abstract val command: ListProperty<String>

    @get:Internal abstract val directory: DirectoryProperty

    @get:Internal abstract val environment: MapProperty<String, String>

    @get:OutputDirectory abstract val output: DirectoryProperty

    @TaskAction
    fun run() {
        val folder = output.get().asFile.path
        exec.exec {
            workingDir(directory)
            environment(this@Generate.environment.get())
            commandLine(command.get().map { if (it == "OUTPUT") folder else it })
        }
    }
}

val bundleJavaScript by tasks.registering(Generate::class) {
    description = "Bundles the JavaScript and compiles it to Hermes bytecode."
    command = listOf("node", "scripts/bundle.mjs", "examples/counter", "OUTPUT")
    directory = repository
    // Metro has its own cache, and knows better what changed.
    outputs.upToDateWhen { false }
}

val buildRust by tasks.registering(Generate::class) {
    description = "Builds the Rust library for every ABI."
    command = listOf("scripts/build-android.sh", "counter", "OUTPUT") + abis
    directory = repository
    environment.put("ANDROID_NDK_HOME", androidComponents.sdkComponents.ndkDirectory.map { it.asFile.path })
    // Cargo knows better what changed.
    outputs.upToDateWhen { false }
}

androidComponents.onVariants { variant ->
    variant.sources.assets?.addGeneratedSourceDirectory(bundleJavaScript, Generate::output)
    variant.sources.jniLibs?.addGeneratedSourceDirectory(buildRust, Generate::output)
}

// The unit tests run the real app on this computer, with a Rust library built
// for it.
val buildRustForHost by tasks.registering(Exec::class) {
    workingDir = repository
    commandLine("cargo", "build", "--package", "counter", "--lib", "--features", "jni")
}

tasks.withType<Test>().configureEach {
    dependsOn(buildRustForHost)
    systemProperty("counter.library", repository.resolve("target/debug/${System.mapLibraryName("counter")}").path)
    systemProperty("counter.screenshots", layout.buildDirectory.dir("screenshots").get().asFile.path)
    systemProperty("robolectric.graphicsMode", "NATIVE")
    testLogging { exceptionFormat = org.gradle.api.tasks.testing.logging.TestExceptionFormat.FULL }
}
