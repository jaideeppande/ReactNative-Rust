//! Compiles the C++ shim and links the Hermes that `scripts/fetch-hermes.sh`
//! downloaded or built.

use std::env;
use std::path::{Path, PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=cpp");
    println!("cargo:rerun-if-changed=vendor");
    println!("cargo:rerun-if-env-changed=FERROUS_HERMES_DIR");

    let os = env::var("CARGO_CFG_TARGET_OS").unwrap();
    let mut build = cc::Build::new();
    build
        .cpp(true)
        .std("c++17")
        .include("vendor")
        .file("cpp/shim.cpp")
        .flag_if_supported("-fvisibility=hidden")
        .flag_if_supported("-Wno-unused-parameter");
    if os != "android" {
        // On Android, Hermes and the shim must share one libjsi.so.
        // Elsewhere, Hermes contains its own copy and we need ours.
        build.file("vendor/jsi/jsi.cpp");
    }
    build.compile("ferrous_hermes_shim");

    match os.as_str() {
        "android" => {
            let abi = match env::var("CARGO_CFG_TARGET_ARCH").unwrap().as_str() {
                "aarch64" => "arm64-v8a",
                "arm" => "armeabi-v7a",
                "x86" => "x86",
                "x86_64" => "x86_64",
                other => panic!("Hermes is not available for Android on {other}"),
            };
            link_dir(&hermes_dir().join("android").join(abi));
            println!("cargo:rustc-link-lib=dylib=hermesvm");
            println!("cargo:rustc-link-lib=dylib=jsi");
        }
        // The app links hermesvm.xcframework, so there is nothing to do here.
        "ios" => {}
        _ => {
            link_dir(&hermes_dir().join("host"));
            println!("cargo:rustc-link-lib=static=hermesvm_a");
            println!("cargo:rustc-link-lib=static=boost_context");
            if os == "macos" {
                println!("cargo:rustc-link-lib=framework=Foundation");
            }
        }
    }
}

fn hermes_dir() -> PathBuf {
    env::var_os("FERROUS_HERMES_DIR").map_or_else(
        || Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../.hermes"),
        PathBuf::from,
    )
}

fn link_dir(dir: &Path) {
    println!("cargo:rerun-if-changed={}", dir.display());
    if !dir.is_dir() {
        // Only a warning, because `cargo check` works without Hermes.
        println!(
            "cargo:warning=Hermes not found in {}. Run scripts/fetch-hermes.sh first.",
            dir.display()
        );
    }
    println!("cargo:rustc-link-search=native={}", dir.display());
}
