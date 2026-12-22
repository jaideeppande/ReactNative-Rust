import CFerrousNative
import UIKit
import os

/// An error that JavaScript did not catch.
public struct JavaScriptError: Error, CustomStringConvertible {
  public let message: String
  public let stack: String
  public var description: String { stack.isEmpty ? message : "\(message)\n\(stack)" }
}

/// A running JavaScript app. Create one per process, usually in your app
/// delegate, and show it with ``FerrousSurface``.
@MainActor
public final class FerrousApp {
  /// The user's text size setting, as a factor.
  let fontScale: CGFloat

  private let native: NativeApp
  private var surfaces: [UInt32: WeakSurface] = [:]
  private var nextSurface: UInt32 = 1
  private let onError: (JavaScriptError) -> Void

  private struct WeakSurface {
    weak var surface: FerrousSurface?
  }

  /// - Parameters:
  ///   - bundle: the file with the app's Hermes bytecode. By default,
  ///     `main.hbc` in the main bundle.
  ///   - onError: called for every uncaught JavaScript error. By default, the
  ///     app crashes.
  public init(
    bundle: URL? = nil,
    onError: @escaping (JavaScriptError) -> Void = { fatalError($0.description) }
  ) throws {
    guard let url = bundle ?? Bundle.main.url(forResource: "main", withExtension: "hbc") else {
      throw CocoaError(.fileNoSuchFile)
    }
    let code = try Data(contentsOf: url)
    fontScale = UIFontMetrics.default.scaledValue(for: 1000) / 1000
    self.onError = onError
    let host = Host(fontScale: fontScale, screenScale: UIScreen.main.scale)
    native = NativeApp(host: host)
    host.app = self
    native.load(code, url: url.lastPathComponent)
    native.start()
  }

  deinit { native.shutdown() }

  /// Stops JavaScript for good, after everything already under way.
  public func close() {
    for entry in surfaces.values { entry.surface?.stop() }
    native.shutdown()
  }

  func startSurface(
    _ surface: FerrousSurface, component: String, props: Value, size: CGSize, scale: CGFloat
  ) -> UInt32 {
    let id = nextSurface
    nextSurface += 1
    surfaces[id] = WeakSurface(surface: surface)
    let encoded = props.encoded()
    native.use { app in
      withBytes(of: Data(component.utf8)) { name, nameCount in
        withBytes(of: encoded) { props, propsCount in
          ferrous_native_start_surface(
            app, id, name, nameCount, props, propsCount,
            Float(size.width), Float(size.height), Float(scale))
        }
      }
    }
    return id
  }

  func resizeSurface(_ id: UInt32, size: CGSize, scale: CGFloat) {
    native.use {
      ferrous_native_resize_surface($0, id, Float(size.width), Float(size.height), Float(scale))
    }
  }

  func stopSurface(_ id: UInt32) {
    surfaces[id] = nil
    native.use { ferrous_native_stop_surface($0, id) }
  }

  func touch(_ id: UInt32, finger: UInt32, phase: Int32, at point: CGPoint) {
    native.use { ferrous_native_touch($0, id, finger, phase, Float(point.x), Float(point.y)) }
  }

  func activate(_ id: UInt32, tag: UInt32) {
    native.use { ferrous_native_activate($0, id, tag) }
  }

  fileprivate func mount(_ surface: UInt32, _ batch: Value) {
    surfaces[surface]?.surface?.mount(batch)
  }

  fileprivate func report(_ error: JavaScriptError) { onError(error) }
}

/// The Rust side of an app. Makes sure that nothing uses it after it is gone.
private final class NativeApp: @unchecked Sendable {
  private let lock = NSLock()
  private var pointer: OpaquePointer?

  init(host: Host) {
    pointer = ferrous_native_create(host.callbacks())
  }

  func use(_ body: (OpaquePointer) -> Void) {
    lock.lock()
    defer { lock.unlock() }
    if let pointer { body(pointer) }
  }

  func load(_ code: Data, url: String) {
    use { app in
      withBytes(of: code) { code, codeCount in
        withBytes(of: Data(url.utf8)) { url, urlCount in
          ferrous_native_load(app, code, codeCount, url, urlCount)
        }
      }
    }
  }

  /// Runs JavaScript on its own thread until ``shutdown()``.
  func start() {
    use { app in
      let thread = Thread { [self] in
        ferrous_native_run(app)
        lock.lock()
        defer { lock.unlock() }
        pointer = nil
        ferrous_native_destroy(app)
      }
      thread.name = "ferrous-js"
      thread.qualityOfService = .userInteractive
      // React and layout both recurse, and need more stack than the default.
      thread.stackSize = Int(FERROUS_NATIVE_STACK_SIZE)
      thread.start()
    }
  }

  func shutdown() {
    use {
      ferrous_native_shutdown($0)
      pointer = nil
    }
  }
}

/// What Rust calls, on the JavaScript thread.
private final class Host: @unchecked Sendable {
  /// Set before the thread starts, and only used on the main thread.
  weak var app: FerrousApp?
  private let fontScale: CGFloat
  private let screenScale: CGFloat
  private let logger = Logger(subsystem: Bundle.main.bundleIdentifier ?? "", category: "JavaScript")

  init(fontScale: CGFloat, screenScale: CGFloat) {
    self.fontScale = fontScale
    self.screenScale = screenScale
  }

  /// The returned struct keeps this object alive until Rust calls `release`.
  func callbacks() -> FerrousHost {
    FerrousHost(
      context: Unmanaged.passRetained(self).toOpaque(),
      mount: { context, surface, batch, count in
        Host.from(context).mount(surface, UnsafeRawBufferPointer(start: batch, count: count))
      },
      measure_text: { context, content, count, maxWidth, width, height in
        let size = Host.from(context).measure(
          UnsafeRawBufferPointer(start: content, count: count),
          maxWidth: maxWidth < 0 ? 1_000_000 : CGFloat(maxWidth))
        width!.pointee = Float(size.width)
        height!.pointee = Float(size.height)
      },
      log: { context, level, message, count in
        Host.from(context).log(level, text(message, count))
      },
      error: { context, message, messageCount, stack, stackCount in
        Host.from(context).report(
          JavaScriptError(message: text(message, messageCount), stack: text(stack, stackCount)))
      },
      release: { Unmanaged<Host>.fromOpaque($0!).release() }
    )
  }

  private static func from(_ context: UnsafeMutableRawPointer?) -> Host {
    Unmanaged<Host>.fromOpaque(context!).takeUnretainedValue()
  }

  private func mount(_ surface: UInt32, _ bytes: UnsafeRawBufferPointer) {
    let batch = decode(bytes)
    DispatchQueue.main.async { self.app?.mount(surface, batch) }
  }

  private func measure(_ bytes: UnsafeRawBufferPointer, maxWidth: CGFloat) -> CGSize {
    autoreleasepool {
      let layout = TextLayout(Props(decode(bytes)), fontScale: fontScale)
      let size = layout.size(width: maxWidth)
      func roundUp(_ length: CGFloat) -> CGFloat { ceil(length * screenScale) / screenScale }
      return CGSize(width: min(roundUp(size.width), maxWidth), height: roundUp(size.height))
    }
  }

  private func log(_ level: Int32, _ message: String) {
    switch level {
    case 0: logger.debug("\(message, privacy: .public)")
    case 2: logger.warning("\(message, privacy: .public)")
    case 3: logger.error("\(message, privacy: .public)")
    default: logger.info("\(message, privacy: .public)")
    }
  }

  private func report(_ error: JavaScriptError) {
    DispatchQueue.main.async { self.app?.report(error) }
  }

  private func decode(_ bytes: UnsafeRawBufferPointer) -> Value {
    do { return try Value(decoding: bytes) } catch { fatalError("invalid data from Rust: \(error)") }
  }
}

private func text(_ bytes: UnsafePointer<UInt8>?, _ count: Int) -> String {
  String(decoding: UnsafeBufferPointer(start: bytes, count: count), as: UTF8.self)
}

private func withBytes(of data: Data, _ body: (UnsafePointer<UInt8>?, Int) -> Void) {
  data.withUnsafeBytes { body($0.bindMemory(to: UInt8.self).baseAddress, $0.count) }
}
