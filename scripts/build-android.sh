#!/usr/bin/env bash
# Builds an app's Rust library for Android:
#
#   scripts/build-android.sh <crate> <output folder> <abi>...
#
# Writes <output folder>/<abi>/lib<crate>.so and libjsi.so.
set -euo pipefail

MIN_API=24
ROOT=$(cd "$(dirname "$0")/.." && pwd)
CRATE=$1 OUT=$2
shift 2

NDK=${ANDROID_NDK_HOME:?set ANDROID_NDK_HOME to your NDK}
TOOLCHAIN=$(echo "$NDK"/toolchains/llvm/prebuilt/*/bin)
"$ROOT/scripts/fetch-hermes.sh" android

for abi in "$@"; do
  case $abi in
    arm64-v8a) target=aarch64-linux-android clang=aarch64-linux-android ;;
    armeabi-v7a) target=armv7-linux-androideabi clang=armv7a-linux-androideabi ;;
    x86) target=i686-linux-android clang=i686-linux-android ;;
    x86_64) target=x86_64-linux-android clang=x86_64-linux-android ;;
    *) echo "unknown ABI: $abi" >&2; exit 1 ;;
  esac
  variable=${target//-/_}
  env "CARGO_TARGET_$(echo "$variable" | tr '[:lower:]' '[:upper:]')_LINKER=$TOOLCHAIN/$clang$MIN_API-clang" \
    "CC_$variable=$TOOLCHAIN/$clang$MIN_API-clang" \
    "CXX_$variable=$TOOLCHAIN/$clang$MIN_API-clang++" \
    "AR_$variable=$TOOLCHAIN/llvm-ar" \
    cargo build --manifest-path "$ROOT/Cargo.toml" --package "$CRATE" --lib --release --target "$target"
  mkdir -p "$OUT/$abi"
  cp "${CARGO_TARGET_DIR:-$ROOT/target}/$target/release/lib${CRATE//-/_}.so" \
    "${FERROUS_HERMES_DIR:-$ROOT/.hermes}/android/$abi/libjsi.so" "$OUT/$abi/"
done
