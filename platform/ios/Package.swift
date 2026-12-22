// swift-tools-version:5.9
import PackageDescription

// The app must also link its own Rust library, which defines the functions in
// ferrous_native.h, and Hermes. See examples/counter/ios.
let package = Package(
  name: "FerrousNative",
  platforms: [.iOS("15.1")],
  products: [.library(name: "FerrousNative", targets: ["FerrousNative"])],
  targets: [
    .systemLibrary(name: "CFerrousNative"),
    .target(name: "FerrousNative", dependencies: ["CFerrousNative"]),
  ]
)
