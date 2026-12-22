import UIKit

/// A view that shows a component of a ``FerrousApp``. Put it anywhere in your
/// layout. It starts once it has a size.
public final class FerrousSurface: UIView {
  private enum State {
    case waiting, running(UInt32), stopped
  }

  private let app: FerrousApp
  private let component: String
  private let props: Value
  private var state = State.waiting
  private var widgets: [UInt32: BoxView] = [:]
  private var fingers: [UITouch: UInt32] = [:]
  private var lastSize = CGSize.zero

  /// - Parameters:
  ///   - component: the name passed to `AppRegistry.registerComponent`.
  ///   - props: passed to the component.
  public init(app: FerrousApp, component: String, props: [String: Value] = [:]) {
    self.app = app
    self.component = component
    self.props = .object(props)
    super.init(frame: .zero)
    isMultipleTouchEnabled = true
  }

  public required init?(coder: NSCoder) { fatalError("not supported") }

  /// Unmounts the component. The view stays empty from then on.
  public func stop() {
    if case .running(let id) = state { app.stopSurface(id) }
    state = .stopped
    subviews.forEach { $0.removeFromSuperview() }
    widgets = [:]
  }

  public override func layoutSubviews() {
    super.layoutSubviews()
    guard bounds.size != lastSize, !bounds.isEmpty else { return }
    lastSize = bounds.size
    let scale = window?.screen.scale ?? UIScreen.main.scale
    switch state {
    case .waiting:
      state = .running(
        app.startSurface(self, component: component, props: props, size: lastSize, scale: scale))
    case .running(let id): app.resizeSurface(id, size: lastSize, scale: scale)
    case .stopped: break
    }
  }

  // MARK: Touches

  // All touches go to Rust, which finds out what they hit.
  public override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
    super.hitTest(point, with: event) == nil ? nil : self
  }

  public override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
    for touch in touches {
      let used = Set(fingers.values)
      fingers[touch] = (0...).first { !used.contains($0) }
    }
    send(touches, phase: 0)
  }

  public override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
    send(touches, phase: 1)
  }

  public override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
    send(touches, phase: 2)
    touches.forEach { fingers[$0] = nil }
  }

  public override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
    send(touches, phase: 3)
    touches.forEach { fingers[$0] = nil }
  }

  private func send(_ touches: Set<UITouch>, phase: Int32) {
    guard case .running(let id) = state else { return }
    for touch in touches {
      guard let finger = fingers[touch] else { continue }
      app.touch(id, finger: finger, phase: phase, at: touch.location(in: self))
    }
  }

  // MARK: Mounting

  /// Carries out a batch of `MountOp`s, in order.
  func mount(_ batch: Value) {
    guard case .running(let id) = state else { return }
    for op in batch.array ?? [] {
      let op = op.array ?? []
      func int(_ i: Int) -> Int { Int(op[i].number!) }
      func tag(_ i: Int) -> UInt32 { UInt32(op[i].number!) }
      switch int(0) {
      case 0: widgets[tag(1)] = create(op[2].string!, tag: tag(1), surface: id)
      case 1:
        let props = Props(op[2])
        switch widget(tag(1)) {
        case let text as TextView: text.update(props, fontScale: app.fontScale)
        case let box: box.update(props)
        }
      case 2: container(tag(1)).insertSubview(widget(tag(3)), at: int(2))
      case 3: widget(tag(2)).removeFromSuperview()
      case 4: widgets[tag(1)] = nil
      case 5:
        let numbers = op[2...].map { CGFloat($0.number!) }
        let view = widget(tag(1))
        view.frame = CGRect(x: numbers[0], y: numbers[1], width: numbers[2], height: numbers[3])
        (view as? TextView)?.setInsets(
          UIEdgeInsets(top: numbers[4], left: numbers[7], bottom: numbers[6], right: numbers[5]))
      default: fatalError("unknown mount operation \(int(0))")
      }
    }
  }

  private func widget(_ tag: UInt32) -> BoxView {
    guard let widget = widgets[tag] else { fatalError("no widget has tag \(tag)") }
    return widget
  }

  private func container(_ tag: UInt32) -> UIView { tag == 0 ? self : widget(tag) }

  private func create(_ kind: String, tag: UInt32, surface: UInt32) -> BoxView {
    let view: BoxView
    switch kind {
    case "view": view = BoxView()
    case "text": view = TextView()
    default: fatalError("unknown kind of widget: \(kind)")
    }
    view.onActivate = { [weak app] in app?.activate(surface, tag: tag) }
    return view
  }
}
