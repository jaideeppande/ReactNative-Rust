import FerrousNative
import UIKit

@main
final class AppDelegate: UIResponder, UIApplicationDelegate {
  var window: UIWindow?

  func application(
    _ application: UIApplication,
    didFinishLaunchingWithOptions options: [UIApplication.LaunchOptionsKey: Any]?
  ) -> Bool {
    let window = UIWindow(frame: UIScreen.main.bounds)
    window.rootViewController = CounterController()
    window.makeKeyAndVisible()
    self.window = window
    return true
  }
}

final class CounterController: UIViewController {
  override func viewDidLoad() {
    super.viewDidLoad()
    view.backgroundColor = UIColor(red: 0xf4 / 255, green: 0xf1 / 255, blue: 0xee / 255, alpha: 1)
    do {
      let surface = FerrousSurface(app: try FerrousApp(), component: "Counter")
      surface.translatesAutoresizingMaskIntoConstraints = false
      view.addSubview(surface)
      let safe = view.safeAreaLayoutGuide
      NSLayoutConstraint.activate([
        surface.topAnchor.constraint(equalTo: safe.topAnchor),
        surface.bottomAnchor.constraint(equalTo: safe.bottomAnchor),
        surface.leadingAnchor.constraint(equalTo: safe.leadingAnchor),
        surface.trailingAnchor.constraint(equalTo: safe.trailingAnchor),
      ])
    } catch {
      fatalError("The app has no main.hbc: \(error)")
    }
  }
}
