#if os(macOS)
import XCTest

/// Measure the window's real controls. Checking only the presence of toolbar
/// icons misses a second title bar or buttons drawn behind the traffic lights.
final class MacToolbarTests: XCTestCase {
    @MainActor
    func testThreeColumnHeader() throws {
        continueAfterFailure = false
        let fixture = try XCTUnwrap(Bundle(for: Self.self).url(forResource: "invite", withExtension: "txt"))
        let app = XCUIApplication()
        app.launchArguments = ["-ApplePersistenceIgnoreState", "YES", "-AppleLanguages", "(en)"]
        app.launchEnvironment["MYCEL_TEST_PROFILE"] = UUID().uuidString
        app.launchEnvironment["MYCEL_NET"] = "local"
        app.launchEnvironment["MYCEL_LINKS"] = "none"
        app.launchEnvironment["MYCEL_DEBUG_NAMED"] = "1"
        app.launchEnvironment["MYCEL_DEBUG_ADD"] = try String(contentsOf: fixture, encoding: .utf8)
            .trimmingCharacters(in: .whitespacesAndNewlines)
        app.launchEnvironment["MYCEL_DEBUG_OPEN_CONTACT"] = "1"
        app.launch()
        defer { app.terminate() }

        let window = app.windows.firstMatch
        let info = window.buttons["chatActions"].firstMatch
        XCTAssertTrue(info.waitForExistence(timeout: 35))
        func record(_ name: String) {
            let capture = XCTAttachment(screenshot: window.screenshot())
            capture.name = name
            capture.lifetime = .keepAlways
            add(capture)
        }
        record("Initial toolbar")
        app.activate()
        let hide = window.buttons["hideSidebar"].firstMatch
        let compose = window.buttons["newConversation"].firstMatch
        let call = window.buttons["voiceCall"].firstMatch
        let video = window.buttons["videoCall"].firstMatch
        let controls = [hide, compose, call, video, info]
        for button in controls {
            XCTAssertTrue(button.isEnabled, button.identifier)
            XCTAssertEqual(button.frame.midY - window.frame.minY, 26, accuracy: 3, button.identifier)
        }
        for (leading, trailing) in zip(controls, controls.dropFirst()) {
            XCTAssertLessThanOrEqual(leading.frame.maxX, trailing.frame.minX + 1)
        }
        for (leading, trailing) in [(hide, compose), (call, video), (video, info)] {
            XCTAssertEqual(trailing.frame.midX - leading.frame.midX, 36, accuracy: 2)
        }
        app.typeKey("i", modifierFlags: [.option, .command])
        let title = window.descendants(matching: .any)["chatInfoTitle"].firstMatch
        XCTAssertTrue(title.waitForExistence(timeout: 5), window.debugDescription)
        XCTAssertEqual(title.frame.midY, info.frame.midY, accuracy: 3)
        XCTAssertGreaterThan(title.frame.minX, info.frame.maxX)
        record("Three-column toolbar")
        app.typeKey("i", modifierFlags: [.option, .command])
        XCTAssertTrue(title.waitForNonExistence(timeout: 5))
        app.typeKey("s", modifierFlags: [.control, .command])
        let show = window.buttons["showSidebar"].firstMatch
        XCTAssertTrue(show.waitForExistence(timeout: 5))
        XCTAssertTrue(compose.isEnabled)
        XCTAssertLessThanOrEqual(show.frame.maxX, compose.frame.minX + 1)
        app.typeKey("s", modifierFlags: [.control, .command])
        XCTAssertTrue(hide.waitForExistence(timeout: 5))
    }
}
#endif
