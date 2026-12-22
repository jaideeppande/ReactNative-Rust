#!/usr/bin/env bash
# Builds an app's Rust library for iOS. Runs as an Xcode build phase:
#
#   scripts/build-ios.sh <crate> <output folder>
#
# Writes <output folder>/lib<crate>.a for the platform and architectures that
# Xcode is building for.
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CRATE=$1 OUT=$2
export PATH="$HOME/.cargo/bin:$PATH"
export IPHONEOS_DEPLOYMENT_TARGET=${IPHONEOS_DEPLOYMENT_TARGET:-15.1}
# Xcode's value is for iOS, but cargo also builds programs for this Mac.
unset SDKROOT

libraries=()
for arch in ${ARCHS:-arm64}; do
  case ${PLATFORM_NAME:-iphonesimulator}-$arch in
    iphoneos-arm64) target=aarch64-apple-ios ;;
    iphonesimulator-arm64) target=aarch64-apple-ios-sim ;;
    iphonesimulator-x86_64) target=x86_64-apple-ios ;;
    *) echo "error: cannot build for $PLATFORM_NAME on $arch" >&2; exit 1 ;;
  esac
  # A static library only: the app links it with Hermes.
  cargo rustc --manifest-path "$ROOT/Cargo.toml" --package "$CRATE" --lib --release \
    --target "$target" --crate-type staticlib
  libraries+=("${CARGO_TARGET_DIR:-$ROOT/target}/$target/release/lib${CRATE//-/_}.a")
done
mkdir -p "$OUT"
lipo -create "${libraries[@]}" -output "$OUT/lib${CRATE//-/_}.a"
