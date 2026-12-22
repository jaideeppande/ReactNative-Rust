import UIKit

/// Turns the text content of a widget into something that can be measured and
/// drawn. Both use this, so they cannot disagree. Works on any thread, but
/// each instance only on one.
final class TextLayout {
  let text: NSAttributedString
  private let storage: NSTextStorage
  private let manager = NSLayoutManager()
  private let container = NSTextContainer(size: .zero)

  /// - Parameter fontScale: the user's text size setting, as a factor.
  init(_ props: Props, fontScale: CGFloat) {
    let paragraph = NSMutableParagraphStyle()
    switch props.string("align") {
    case "left": paragraph.alignment = .left
    case "center": paragraph.alignment = .center
    case "right": paragraph.alignment = .right
    case "justify": paragraph.alignment = .justified
    default: paragraph.alignment = .natural
    }
    let text = NSMutableAttributedString()
    for span in props.list("spans") {
      let attributes = Self.attributes(span, paragraph: paragraph, scale: fontScale)
      text.append(NSAttributedString(string: span.string("text") ?? "", attributes: attributes))
    }
    self.text = text
    storage = NSTextStorage(attributedString: text)
    storage.addLayoutManager(manager)
    manager.addTextContainer(container)
    manager.usesFontLeading = false
    container.lineFragmentPadding = 0
    if let lines = props.number("numberOfLines"), lines > 0 {
      container.maximumNumberOfLines = Int(lines)
      container.lineBreakMode = .byTruncatingTail
    }
  }

  /// The size of the text when wrapped to `width`.
  func size(width: CGFloat) -> CGSize {
    wrap(width)
    return manager.usedRect(for: container).size
  }

  /// Draws the text in the current graphics context.
  func draw(in rect: CGRect) {
    wrap(rect.width)
    let glyphs = manager.glyphRange(for: container)
    manager.drawBackground(forGlyphRange: glyphs, at: rect.origin)
    manager.drawGlyphs(forGlyphRange: glyphs, at: rect.origin)
  }

  private func wrap(_ width: CGFloat) {
    // The margin keeps rounding errors from wrapping text that just fits.
    let size = CGSize(width: width + 0.01, height: .greatestFiniteMagnitude)
    if container.size != size { container.size = size }
    manager.ensureLayout(for: container)
  }

  private static func attributes(
    _ span: Props, paragraph: NSParagraphStyle, scale: CGFloat
  ) -> [NSAttributedString.Key: Any] {
    let font = font(span, scale: scale)
    var attributes: [NSAttributedString.Key: Any] = [
      .font: font,
      .foregroundColor: span.color("color") ?? .black,
      .paragraphStyle: paragraph,
    ]
    if let height = span.number("lineHeight").map({ $0 * scale }) {
      let fixed = paragraph.mutableCopy() as! NSMutableParagraphStyle
      fixed.minimumLineHeight = height
      fixed.maximumLineHeight = height
      attributes[.paragraphStyle] = fixed
      // UIKit puts extra space above the text. This centers it.
      attributes[.baselineOffset] = (height - font.lineHeight) / 2
    }
    if let spacing = span.number("letterSpacing") { attributes[.kern] = spacing * scale }
    let single = NSUnderlineStyle.single.rawValue
    if span.flag("underline") { attributes[.underlineStyle] = single }
    if span.flag("strike") { attributes[.strikethroughStyle] = single }
    return attributes
  }

  private static func font(_ span: Props, scale: CGFloat) -> UIFont {
    let size = (span.number("fontSize") ?? 14) * scale
    let weight = weight(span.number("fontWeight") ?? 400)
    var descriptor: UIFontDescriptor
    if let family = span.string("fontFamily") {
      descriptor = UIFontDescriptor(fontAttributes: [
        .family: family, .traits: [UIFontDescriptor.TraitKey.weight: weight],
      ])
    } else {
      descriptor = UIFont.systemFont(ofSize: size, weight: weight).fontDescriptor
    }
    if span.flag("italic") {
      let traits = descriptor.symbolicTraits.union(.traitItalic)
      descriptor = descriptor.withSymbolicTraits(traits) ?? descriptor
    }
    return UIFont(descriptor: descriptor, size: size)
  }

  private static func weight(_ number: CGFloat) -> UIFont.Weight {
    switch number {
    case ..<150: .ultraLight
    case ..<250: .thin
    case ..<350: .light
    case ..<450: .regular
    case ..<550: .medium
    case ..<650: .semibold
    case ..<750: .bold
    case ..<850: .heavy
    default: .black
    }
  }
}
