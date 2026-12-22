import UIKit

/// A `View`, and what every widget has in common.
class BoxView: UIView {
  /// Presses the widget on behalf of a screen reader or keyboard.
  var onActivate: () -> Void = {}

  private var borderWidth: [CGFloat] = [0, 0, 0, 0]
  private var radius: [CGFloat] = [0, 0, 0, 0]
  private var clips = false
  private var pressable = false
  private var label: String?
  private var hasShapes = false
  private let background = CAShapeLayer()
  private let border = CAShapeLayer()

  /// Applies the complete props. Anything absent returns to its default.
  func update(_ props: Props) {
    alpha = props.number("opacity") ?? 1
    isHidden = props.flag("hidden")
    borderWidth = props.four("borderWidth")
    radius = props.four("borderRadius")
    clips = props.flag("clip")
    pressable = props.flag("pressable")

    withoutAnimation {
      background.fillColor = props.color("backgroundColor")?.cgColor
      border.fillColor = (props.color("borderColor") ?? .clear).cgColor
    }
    if !hasShapes && (background.fillColor != nil || borderWidth != [0, 0, 0, 0]) {
      hasShapes = true
      border.fillRule = .evenOdd
      layer.addSublayer(background)
      layer.addSublayer(border)
    }
    setNeedsLayout()

    label = props.string("accessibilityLabel")
    accessibilityHint = props.string("accessibilityHint")
    accessibilityIdentifier = props.string("testID")
    isAccessibilityElement = props.flag("accessible") || pressable || label != nil
    var traits: UIAccessibilityTraits = []
    switch props.string("accessibilityRole") {
    case "button": traits.insert(.button)
    case "header": traits.insert(.header)
    case "image": traits.insert(.image)
    case "link": traits.insert(.link)
    default: break
    }
    if props.flag("disabled") { traits.insert(.notEnabled) }
    accessibilityTraits = traits
  }

  override func layoutSubviews() {
    super.layoutSubviews()
    withoutAnimation {
      let (outer, inner) = shape()
      if hasShapes {
        background.path = outer.cgPath
        let ring = UIBezierPath(cgPath: outer.cgPath)
        ring.append(inner)
        border.path = ring.cgPath
      }
      // Behind the children, except that children are clipped along the outside
      // of the border, so then it has to cover what is left of them.
      background.zPosition = -2
      border.zPosition = clips ? 1 : -1
      if clips {
        let mask = layer.mask as? CAShapeLayer ?? CAShapeLayer()
        mask.path = outer.cgPath
        layer.mask = mask
      } else {
        layer.mask = nil
      }
    }
  }

  /// The outline of the widget, and of the space inside its border.
  private func shape() -> (outer: UIBezierPath, inner: UIBezierPath) {
    let (top, right, bottom, left) = (borderWidth[0], borderWidth[1], borderWidth[2], borderWidth[3])
    let (width, height) = (bounds.width, bounds.height)
    // As in CSS, corners that would overlap shrink together.
    let sides = [
      (radius[0] + radius[1], width), (radius[1] + radius[2], height),
      (radius[2] + radius[3], width), (radius[3] + radius[0], height),
    ]
    let shrink = sides.map { sum, size in sum > size ? size / sum : 1 }.min()!
    let corners = radius.map { CGSize(width: $0 * shrink, height: $0 * shrink) }
    let inside = CGRect(
      x: left, y: top, width: max(0, width - left - right), height: max(0, height - top - bottom))
    // How much border eats into each corner.
    let eaten = [(left, top), (right, top), (right, bottom), (left, bottom)]
    let innerCorners = zip(corners, eaten).map { corner, border in
      CGSize(width: max(0, corner.width - border.0), height: max(0, corner.height - border.1))
    }
    return (roundedRect(bounds, corners), roundedRect(inside, innerCorners))
  }

  // Without a label of its own, a widget is called what it says.
  override var accessibilityLabel: String? {
    get { label ?? (isAccessibilityElement ? spokenText : nil) }
    set { label = newValue }
  }

  /// All text in this widget.
  var spokenText: String? {
    let texts = subviews.compactMap { ($0 as? BoxView)?.spokenText }
    return texts.isEmpty ? nil : texts.joined(separator: " ")
  }

  override func accessibilityActivate() -> Bool {
    if pressable { onActivate() }
    return pressable
  }
}

/// A `Text`.
final class TextView: BoxView {
  private let canvas = TextCanvas()

  override init(frame: CGRect) {
    super.init(frame: frame)
    addSubview(canvas)
  }

  required init?(coder: NSCoder) { fatalError("not supported") }

  func update(_ props: Props, fontScale: CGFloat) {
    canvas.layout = TextLayout(props, fontScale: fontScale)
    update(props)
    isAccessibilityElement = true
    accessibilityTraits.insert(.staticText)
  }

  /// The space around the text.
  func setInsets(_ insets: UIEdgeInsets) { canvas.insets = insets }

  override func layoutSubviews() {
    super.layoutSubviews()
    canvas.frame = bounds
  }

  override var spokenText: String? { canvas.layout?.text.string }
}

/// Separate from ``TextView``, because a layer draws its own content behind
/// its background shape.
private final class TextCanvas: UIView {
  var layout: TextLayout? { didSet { setNeedsDisplay() } }
  var insets = UIEdgeInsets.zero { didSet { if insets != oldValue { setNeedsDisplay() } } }

  override init(frame: CGRect) {
    super.init(frame: frame)
    isOpaque = false
    contentMode = .redraw
  }

  required init?(coder: NSCoder) { fatalError("not supported") }

  override func draw(_ rect: CGRect) { layout?.draw(in: bounds.inset(by: insets)) }
}

private func withoutAnimation(_ body: () -> Void) {
  CATransaction.begin()
  CATransaction.setDisableActions(true)
  body()
  CATransaction.commit()
}

/// `corners` are top left, top right, bottom right, bottom left.
private func roundedRect(_ rect: CGRect, _ corners: [CGSize]) -> UIBezierPath {
  if corners.allSatisfy({ $0.width == 0 || $0.height == 0 }) { return UIBezierPath(rect: rect) }
  // How far the control points of a curve are from its ends, for a circle.
  let k: CGFloat = 1 - 0.5522847498
  let (tl, tr, br, bl) = (corners[0], corners[1], corners[2], corners[3])
  let path = UIBezierPath()
  path.move(to: CGPoint(x: rect.minX + tl.width, y: rect.minY))
  path.addLine(to: CGPoint(x: rect.maxX - tr.width, y: rect.minY))
  path.addCurve(
    to: CGPoint(x: rect.maxX, y: rect.minY + tr.height),
    controlPoint1: CGPoint(x: rect.maxX - tr.width * k, y: rect.minY),
    controlPoint2: CGPoint(x: rect.maxX, y: rect.minY + tr.height * k))
  path.addLine(to: CGPoint(x: rect.maxX, y: rect.maxY - br.height))
  path.addCurve(
    to: CGPoint(x: rect.maxX - br.width, y: rect.maxY),
    controlPoint1: CGPoint(x: rect.maxX, y: rect.maxY - br.height * k),
    controlPoint2: CGPoint(x: rect.maxX - br.width * k, y: rect.maxY))
  path.addLine(to: CGPoint(x: rect.minX + bl.width, y: rect.maxY))
  path.addCurve(
    to: CGPoint(x: rect.minX, y: rect.maxY - bl.height),
    controlPoint1: CGPoint(x: rect.minX + bl.width * k, y: rect.maxY),
    controlPoint2: CGPoint(x: rect.minX, y: rect.maxY - bl.height * k))
  path.addLine(to: CGPoint(x: rect.minX, y: rect.minY + tl.height))
  path.addCurve(
    to: CGPoint(x: rect.minX + tl.width, y: rect.minY),
    controlPoint1: CGPoint(x: rect.minX, y: rect.minY + tl.height * k),
    controlPoint2: CGPoint(x: rect.minX + tl.width * k, y: rect.minY))
  path.close()
  return path
}
