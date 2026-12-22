import XCTest

/// Uses the app from outside, the way a person would.
final class CounterUITests: XCTestCase {
  func testCountsAndCallsRust() {
    continueAfterFailure = false
    let app = XCUIApplication()
    app.launch()

    func waitFor(_ text: String) {
      XCTAssert(app.staticTexts[text].waitForExistence(timeout: 30), "never showed: \(text)")
    }
    waitFor("0")
    waitFor("0 is not prime, says Rust")

    for _ in 0..<3 { app.buttons["Increase"].tap() }
    waitFor("3")
    waitFor("3 is prime, says Rust")

    app.buttons["Decrease"].tap()
    waitFor("2")

    app.buttons["Find prime"].tap()
    waitFor("Prime number 2 is 3")

    let screenshot = XCTAttachment(screenshot: app.screenshot())
    screenshot.name = "counter"
    screenshot.lifetime = .keepAlways
    add(screenshot)

    XCUIDevice.shared.orientation = .landscapeLeft
    waitFor("2")
    XCTAssertGreaterThan(app.buttons["Find prime"].frame.width, 500)
    XCUIDevice.shared.orientation = .portrait
  }
}
