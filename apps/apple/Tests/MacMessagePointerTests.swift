#if os(macOS)
import XCTest

/// Exercise real pointer travel on an isolated profile. Snapshot mode disables hover.
final class MacMessagePointerTests: XCTestCase {
    @MainActor
    func testMessageActionsStayBesideTheBubble() throws {
        continueAfterFailure = false
        let app = XCUIApplication()
        app.launchArguments = ["-ApplePersistenceIgnoreState", "YES", "-AppleLanguages", "(en)"]
        app.launchEnvironment["MYCEL_TEST_PROFILE"] = UUID().uuidString
        app.launchEnvironment["MYCEL_NET"] = "lan"
        app.launchEnvironment["MYCEL_IP"] = "0"
        app.launchEnvironment["MYCEL_LINKS"] = "none"
        app.launchEnvironment["MYCEL_DEBUG_NAMED"] = "1"
        app.launchEnvironment["MYCEL_DEBUG_GROUP"] = "Books|none"
        app.launchEnvironment["MYCEL_DEBUG_OPEN"] = "Books"
        let short = "Short note"
        let long = String(repeating: "Weekend reading list ", count: 5) + "end"
        app.launchEnvironment["MYCEL_DEBUG_SEND"] = "Books|\(short);;Books|\(long);;Books|Last note"
        app.launch()
        defer { app.terminate() }
        let window = app.windows.firstMatch
        let composer = window.descendants(matching: .any)["messageComposer"].firstMatch
        guard composer.waitForExistence(timeout: 40) else { return XCTFail("Missing test chat") }
        app.activate()
        func record(_ name: String) {
            let capture = XCTAttachment(screenshot: window.screenshot())
            capture.name = name
            capture.lifetime = .keepAlways
            add(capture)
        }
        func point(_ x: CGFloat, _ y: CGFloat) -> XCUICoordinate {
            window.coordinate(withNormalizedOffset: .zero).withOffset(CGVector(dx: x - window.frame.minX, dy: y - window.frame.minY))
        }
        let more = window.buttons["More actions"].firstMatch
        for (text, compact) in [(short, false), (long, false), (short, true)] {
            if compact {
                let info = window.buttons["chatActions"].firstMatch
                let originalWidth = composer.frame.width
                XCTAssertTrue(info.waitForExistence(timeout: 5), "Missing Chat info button")
                let center = info.frame
                point(center.midX, center.midY).hover()
                point(center.midX, center.midY).click()
                let title = window.descendants(matching: .any)["chatInfoTitle"].firstMatch
                let opened = title.waitForExistence(timeout: 5)
                record("Chat info after click")
                XCTAssertTrue(opened, "Clicking Chat info must open the inspector")
                XCTAssertLessThan(composer.frame.width, originalWidth, "Inspector must narrow the conversation")
            }
            let label = window.staticTexts[text].firstMatch
            guard label.waitForExistence(timeout: 4) else {
                record("Missing message")
                return XCTFail(window.debugDescription)
            }
            let frame = label.frame
            point(composer.frame.minX + 8, frame.midY).hover()
            record("Empty space")
            XCTAssertFalse(more.exists, "Empty space must not reveal controls")
            point(frame.midX, frame.midY).hover()
            record("Hover")
            guard more.waitForExistence(timeout: 3) else { return XCTFail(window.debugDescription) }
            XCTAssertLessThanOrEqual(more.frame.maxX, frame.minX - 12)
            XCTAssertGreaterThan(more.frame.minX, window.frame.minX)
            XCTAssertEqual(frame, label.frame)
            let target = more.frame
            point(frame.minX - 15, target.midY).hover()
            record("Bridge")
            point(target.midX, target.midY).hover()
            record("Over more")
            XCTAssertTrue(more.exists, "More vanished while the pointer crossed to the button")
            point(target.midX, target.midY).click()
            let close = app.buttons["Close"].firstMatch
            guard close.waitForExistence(timeout: 3) else { return XCTFail(app.debugDescription) }
            record("Actions")
            close.click()
            XCTAssertTrue(close.waitForNonExistence(timeout: 3), "Message actions stayed open")
            if !compact && text == short {
                point(frame.midX, frame.midY).hover()
                let react = window.buttons["React"].firstMatch
                guard react.waitForExistence(timeout: 3) else { return XCTFail("Missing reaction control") }
                point(react.frame.midX, react.frame.midY).click()
                let choice = app.buttons["React with 👍"].firstMatch
                guard choice.waitForExistence(timeout: 3) else { return XCTFail("Missing reaction picker") }
                point(choice.frame.midX, choice.frame.midY).hover()
                XCTAssertTrue(choice.exists, "Picker vanished on hover")
                record("Reaction picker")
                choice.click()
                XCTAssertTrue(choice.waitForNonExistence(timeout: 3), "Picker stayed open after choosing a reaction")
            }
        }
    }
}
#endif
