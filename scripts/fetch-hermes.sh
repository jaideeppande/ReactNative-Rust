#!/usr/bin/env bash
# Gets the Hermes JavaScript engine for the given platforms:
#
#   scripts/fetch-hermes.sh [host] [android] [ios]
#
# Phones use the binaries that Meta publishes on Maven Central. The host, for
# running tests on a computer, is built from source at the same version.
# Everything goes to .hermes, or $FERROUS_HERMES_DIR. Does nothing for
# platforms that are already there.
#
# When changing the version, update crates/hermes/vendor and the
# hermes-compiler npm package too.
set -euo pipefail

VERSION=260318099.0.9
COMMIT=68272abc6b3079246c1972be443f595be07dde08
ANDROID_SHA256=5c9a32e7ef12c83e506eb9904b53d7648e572beb8e910559961139ed01ae1eca
IOS_SHA256=41d2afb0a90a6c2acdf70951323ff95251bfdbfdee2165b5bd907dad2e9b2219
MIN_ANDROID_API=24

ROOT=$(cd "$(dirname "$0")/.." && pwd)
OUT=${FERROUS_HERMES_DIR:-$ROOT/.hermes}
MAVEN=${MAVEN_CENTRAL:-https://repo1.maven.org/maven2}/com/facebook/hermes
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

download() { # url file sha256
  curl --fail --silent --show-error --location --retry 5 --output "$2" "$1"
  local actual
  actual=$( (sha256sum "$2" 2>/dev/null || shasum -a 256 "$2") | cut -d' ' -f1)
  if [ "$actual" != "$3" ]; then
    echo "error: $1 has checksum $actual, expected $3" >&2
    exit 1
  fi
}

# Moves a finished folder into place, so an interrupted run leaves nothing.
install_dir() { # from name
  mkdir -p "$OUT"
  echo "$VERSION" > "$1/version"
  rm -rf "${OUT:?}/$2"
  mv "$1" "$OUT/$2"
  echo "Hermes $VERSION for $2 is in $OUT/$2"
}

is_current() { [ "$(cat "$OUT/$1/version" 2>/dev/null)" = "$VERSION" ]; }

fetch_host() {
  git init --quiet "$WORK/src"
  git -C "$WORK/src" fetch --quiet --depth 1 https://github.com/facebook/hermes "$COMMIT"
  git -C "$WORK/src" checkout --quiet FETCH_HEAD
  # UNICODE_LITE avoids needing ICU. It only affects locale-aware functions.
  # The tools include hermesc, which compiles the JavaScript inside Hermes.
  cmake -S "$WORK/src" -B "$WORK/build" -G Ninja \
    -DCMAKE_BUILD_TYPE=Release \
    -DCMAKE_POSITION_INDEPENDENT_CODE=ON \
    -DHERMES_ENABLE_TEST_SUITE=OFF \
    -DHERMES_ENABLE_DEBUGGER=OFF \
    -DHERMES_ENABLE_TOOLS=ON \
    -DHERMES_UNICODE_LITE=ON
  cmake --build "$WORK/build" --target hermesvm_a boost_context
  mkdir "$WORK/host"
  find "$WORK/build" \( -name libhermesvm_a.a -o -name libboost_context.a \) \
    -exec cp {} "$WORK/host/" \;
  install_dir "$WORK/host" host
}

fetch_android() {
  local ndk=${ANDROID_NDK_HOME:?set ANDROID_NDK_HOME to your NDK} toolchain abi triple
  toolchain=$(echo "$ndk"/toolchains/llvm/prebuilt/*/bin)
  download "$MAVEN/hermes-android/$VERSION/hermes-android-$VERSION-release.aar" \
    "$WORK/hermes.aar" "$ANDROID_SHA256"
  mkdir "$WORK/android"
  for abi in arm64-v8a armeabi-v7a x86 x86_64; do
    case $abi in
      arm64-v8a) triple=aarch64-linux-android ;;
      armeabi-v7a) triple=armv7a-linux-androideabi ;;
      x86) triple=i686-linux-android ;;
      x86_64) triple=x86_64-linux-android ;;
    esac
    unzip -q -j "$WORK/hermes.aar" "jni/$abi/libhermesvm.so" -d "$WORK/android/$abi"
    # Hermes for Android expects the app to bring libjsi.so.
    "$toolchain/$triple$MIN_ANDROID_API-clang++" -std=c++17 -O2 -fPIC -shared \
      -I "$ROOT/crates/hermes/vendor" "$ROOT/crates/hermes/vendor/jsi/jsi.cpp" \
      -Wl,-soname,libjsi.so -o "$WORK/android/$abi/libjsi.so"
  done
  install_dir "$WORK/android" android
}

fetch_ios() {
  download "$MAVEN/hermes-ios/$VERSION/hermes-ios-$VERSION-hermes-ios-release.tar.gz" \
    "$WORK/hermes.tar.gz" "$IOS_SHA256"
  mkdir "$WORK/ios"
  tar -xzf "$WORK/hermes.tar.gz" -C "$WORK"
  mv "$WORK/destroot/Library/Frameworks/universal/hermesvm.xcframework" "$WORK/ios/"
  install_dir "$WORK/ios" ios
}

for platform in "${@:-host}"; do
  case $platform in
    host | android | ios) is_current "$platform" || "fetch_$platform" ;;
    *) echo "unknown platform: $platform" >&2; exit 1 ;;
  esac
done
