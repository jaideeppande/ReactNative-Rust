import UIKit

/// The props of a widget.
struct Props {
  private let values: [String: Value]

  init(_ value: Value = .object([:])) { values = value.object ?? [:] }

  func flag(_ key: String) -> Bool { values[key] == .bool(true) }

  func string(_ key: String) -> String? { values[key]?.string }

  func number(_ key: String) -> CGFloat? { values[key]?.number.map { CGFloat($0) } }

  /// Colors are sent as 0xAARRGGBB.
  func color(_ key: String) -> UIColor? {
    guard let number = values[key]?.number else { return nil }
    let argb = UInt32(number)
    func channel(_ shift: UInt32) -> CGFloat { CGFloat((argb >> shift) & 0xff) / 255 }
    return UIColor(red: channel(16), green: channel(8), blue: channel(0), alpha: channel(24))
  }

  /// Four numbers, or zeros.
  func four(_ key: String) -> [CGFloat] {
    values[key]?.array?.map { CGFloat($0.number ?? 0) } ?? [0, 0, 0, 0]
  }

  func list(_ key: String) -> [Props] { (values[key]?.array ?? []).map { Props($0) } }
}
