import UIKit
import XCTest

@testable import FerrousNative

final class ValueTests: XCTestCase {
  func testRoundTrip() throws {
    let value: Value = [
      "text": "héllo 👋", "list": [nil, true, false, 1.5, -2, []], "empty": [:],
    ]
    XCTAssertEqual(try decode(value.encoded()), value)
  }

  /// Rust, Kotlin and Swift all read the same examples.
  func testSharedVectors() throws {
    let expected: [Value] = [
      nil,  // `undefined`, which Swift does not have.
      nil, false, true, -1.5, "h\u{e9}\u{1f980}", [1, "a", nil],
      ["a": true, "b": [["c": 2]]],
    ]
    let url = Bundle(for: Self.self).url(forResource: "value-vectors", withExtension: "txt")
    let lines = try String(contentsOf: XCTUnwrap(url), encoding: .utf8).split(separator: "\n")
    let vectors = lines.filter { !$0.hasPrefix("#") }.map { line in
      let hex = Array(line.prefix { $0 != " " })
      return Data(stride(from: 0, to: hex.count, by: 2).map { UInt8(String(hex[$0...$0 + 1]), radix: 16)! })
    }
    XCTAssertEqual(try vectors.map(decode), expected)
    XCTAssertEqual(try decode(expected.last!.encoded()), expected.last)
  }

  func testDamagedData() {
    for bytes: [UInt8] in [[], [9], [4, 0], [1, 1], [5, 255, 255, 255, 255]] {
      XCTAssertThrowsError(try decode(Data(bytes)))
    }
  }

  private func decode(_ data: Data) throws -> Value {
    try data.withUnsafeBytes { try Value(decoding: $0) }
  }
}

/// Runs the real app, and looks at the pixels.
@MainActor
final class SurfaceTests: XCTestCase {
  private var errors: [JavaScriptError] = []
  private var app: FerrousApp!
  private var surface: FerrousSurface!
  private var window: UIWindow!

  override func setUp() async throws {
    app = try FerrousApp(onError: { [unowned self] in errors.append($0) })
    surface = FerrousSurface(app: app, component: "Counter")
    surface.frame = CGRect(x: 0, y: 0, width: 400, height: 800)
    window = UIWindow(frame: surface.frame)
    window.rootViewController = UIViewController()
    window.rootViewController!.view.addSubview(surface)
    window.isHidden = false
    try await wait("the first render") { self.find("count") != nil }
  }

  override func tearDown() async throws {
    app.close()
    window.isHidden = true
    XCTAssert(errors.isEmpty, "\(errors)")
  }

  func testLooksRight() async throws {
    let button = try XCTUnwrap(find("Increase"))
    let frame = button.convert(button.bounds, to: surface)
    XCTAssertEqual(frame.width, 168)
    XCTAssertEqual(color(at: CGPoint(x: 2, y: 2)), 0xf4f1ee)
    // Inside the button but clear of its text, and outside its round corner.
    XCTAssertEqual(color(at: CGPoint(x: frame.minX + 15, y: frame.midY)), 0xb7410e)
    XCTAssertEqual(color(at: CGPoint(x: frame.minX, y: frame.minY)), 0xf4f1ee)
  }

  func testScreenReaders() async throws {
    let button = try XCTUnwrap(find("Increase"))
    XCTAssert(button.isAccessibilityElement)
    XCTAssert(button.accessibilityTraits.contains(.button))
    XCTAssert(button.accessibilityActivate())
    try await wait("1") { self.find("count")?.accessibilityLabel == "1" }
  }

  func testFollowsItsSize() async throws {
    surface.frame.size = CGSize(width: 200, height: 400)
    try await wait("a narrower button") { self.find("Increase")?.frame.width == 68 }
  }

  func testStopping() async throws {
    surface.stop()
    try await Task.sleep(nanoseconds: 100_000_000)
    XCTAssert(surface.subviews.isEmpty)
  }

  private func wait(_ what: String, until condition: () -> Bool) async throws {
    for _ in 0..<1000 {
      if condition() { return }
      try await Task.sleep(nanoseconds: 10_000_000)
    }
    XCTFail("timed out waiting for \(what); errors: \(errors)")
  }

  /// The widget with this `testID` or label.
  private func find(_ name: String) -> UIView? {
    var queue: [UIView] = [surface]
    while let view = queue.popLast() {
      if view.accessibilityIdentifier == name || view.accessibilityLabel == name { return view }
      queue += view.subviews
    }
    return nil
  }

  private func color(at point: CGPoint) -> UInt32 {
    surface.layoutIfNeeded()
    var pixel: [UInt8] = [0, 0, 0, 0]
    let context = CGContext(
      data: &pixel, width: 1, height: 1, bitsPerComponent: 8, bytesPerRow: 4,
      space: CGColorSpace(name: CGColorSpace.sRGB)!,
      bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    context.translateBy(x: -point.x, y: -point.y)
    surface.layer.render(in: context)
    return UInt32(pixel[0]) << 16 | UInt32(pixel[1]) << 8 | UInt32(pixel[2])
  }
}
