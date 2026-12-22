import Foundation

/// A plain data value that can be passed to JavaScript.
///
/// Write it with literals: `["name": "Ada", "tags": ["a", "b"], "age": 36]`.
public enum Value: Equatable, Sendable {
  /// `null`, and also `undefined`, which Swift does not have.
  case null
  case bool(Bool)
  case number(Double)
  case string(String)
  case array([Value])
  case object([String: Value])
}

extension Value: ExpressibleByNilLiteral, ExpressibleByBooleanLiteral,
  ExpressibleByIntegerLiteral, ExpressibleByFloatLiteral, ExpressibleByStringLiteral,
  ExpressibleByArrayLiteral, ExpressibleByDictionaryLiteral
{
  public init(nilLiteral: ()) { self = .null }
  public init(booleanLiteral value: Bool) { self = .bool(value) }
  public init(integerLiteral value: Int) { self = .number(Double(value)) }
  public init(floatLiteral value: Double) { self = .number(value) }
  public init(stringLiteral value: String) { self = .string(value) }
  public init(arrayLiteral elements: Value...) { self = .array(elements) }
  public init(dictionaryLiteral elements: (String, Value)...) {
    self = .object(Dictionary(elements) { _, last in last })
  }
}

extension Value {
  var number: Double? { if case .number(let value) = self { value } else { nil } }
  var string: String? { if case .string(let value) = self { value } else { nil } }
  var array: [Value]? { if case .array(let value) = self { value } else { nil } }
  var object: [String: Value]? { if case .object(let value) = self { value } else { nil } }
}

// The format is described in crates/core/src/value.rs.

struct DecodingError: Error {
  let message: String
}

extension Value {
  init(decoding bytes: UnsafeRawBufferPointer) throws {
    var reader = Reader(rest: bytes[...])
    self = try reader.value()
    if !reader.rest.isEmpty { throw DecodingError(message: "trailing bytes after value") }
  }

  func encoded() -> Data {
    var data = Data()
    encode(into: &data)
    return data
  }

  private func encode(into data: inout Data) {
    func append(_ count: Int) {
      withUnsafeBytes(of: UInt32(count).littleEndian) { data.append(contentsOf: $0) }
    }
    func append(_ text: String) {
      append(text.utf8.count)
      data.append(contentsOf: text.utf8)
    }
    switch self {
    case .null: data.append(1)
    case .bool(let value): data.append(value ? 3 : 2)
    case .number(let value):
      data.append(4)
      withUnsafeBytes(of: value.bitPattern.littleEndian) { data.append(contentsOf: $0) }
    case .string(let value):
      data.append(5)
      append(value)
    case .array(let items):
      data.append(6)
      append(items.count)
      for item in items { item.encode(into: &data) }
    case .object(let entries):
      data.append(7)
      append(entries.count)
      for (key, item) in entries {
        append(key)
        item.encode(into: &data)
      }
    }
  }
}

private struct Reader {
  var rest: Slice<UnsafeRawBufferPointer>

  mutating func value() throws -> Value {
    let tag = try take(1).first!
    switch tag {
    case 0, 1: return .null
    case 2: return .bool(false)
    case 3: return .bool(true)
    case 4:
      let bits = UnsafeRawBufferPointer(rebasing: try take(8)).loadUnaligned(as: UInt64.self)
      return .number(Double(bitPattern: UInt64(littleEndian: bits)))
    case 5: return .string(try text())
    case 6:
      var items: [Value] = []
      for _ in 0..<(try count()) { items.append(try value()) }
      return .array(items)
    case 7:
      var entries: [String: Value] = [:]
      for _ in 0..<(try count()) {
        let key = try text()
        entries[key] = try value()
      }
      return .object(entries)
    default: throw DecodingError(message: "unknown tag \(tag)")
    }
  }

  private mutating func count() throws -> Int {
    let bytes = UnsafeRawBufferPointer(rebasing: try take(4))
    return Int(UInt32(littleEndian: bytes.loadUnaligned(as: UInt32.self)))
  }

  private mutating func text() throws -> String {
    String(decoding: try take(try count()), as: UTF8.self)
  }

  private mutating func take(_ count: Int) throws -> Slice<UnsafeRawBufferPointer> {
    guard rest.count >= count else { throw DecodingError(message: "unexpected end") }
    defer { rest = rest.dropFirst(count) }
    return rest.prefix(count)
  }
}
