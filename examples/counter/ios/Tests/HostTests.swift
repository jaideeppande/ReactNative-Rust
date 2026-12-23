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
    surface.frame = CGRect(x: 0, y: 0, width: 300, height: 600)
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
    XCTAssertEqual(frame.width, 118)

    let picture = screenshot("surface")
    assertColor(of: picture, at: CGPoint(x: 2, y: 2), is: 0xf4f1ee)
    // Inside the button but clear of its text, and outside its round corner.
    assertColor(of: picture, at: CGPoint(x: frame.minX + 15, y: frame.midY), is: 0xb7410e)
    assertColor(of: picture, at: CGPoint(x: frame.minX, y: frame.minY), is: 0xf4f1ee)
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

  /// What is really on the screen, unlike `CALayer.render(in:)`.
  private func screenshot(_ name: String) -> UIImage {
    let format = UIGraphicsImageRendererFormat()
    format.scale = 1
    format.preferredRange = .standard
    let image = UIGraphicsImageRenderer(bounds: surface.bounds, format: format).image { _ in
      XCTAssert(surface.drawHierarchy(in: surface.bounds, afterScreenUpdates: true))
    }
    let attachment = XCTAttachment(image: image)
    attachment.name = name
    attachment.lifetime = .keepAlways
    add(attachment)
    return image
  }

  /// Allows for rounding between color spaces.
  private func assertColor(
    of image: UIImage, at point: CGPoint, is expected: Int, line: UInt = #line
  ) {
    let area = CGRect(x: floor(point.x), y: floor(point.y), width: 1, height: 1)
    var pixel: [UInt8] = [0, 0, 0, 0]
    let context = CGContext(
      data: &pixel, width: 1, height: 1, bitsPerComponent: 8, bytesPerRow: 4,
      space: CGColorSpace(name: CGColorSpace.sRGB)!,
      bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    context.draw(image.cgImage!.cropping(to: area)!, in: CGRect(x: 0, y: 0, width: 1, height: 1))
    let actual = pixel[0..<3].map(Int.init)
    let wanted = [expected >> 16, expected >> 8 & 0xff, expected & 0xff]
    let close = zip(actual, wanted).allSatisfy { abs($0 - $1) <= 2 }
    XCTAssert(close, "the color at \(point) is \(actual), expected \(wanted)", line: line)
  }
}
