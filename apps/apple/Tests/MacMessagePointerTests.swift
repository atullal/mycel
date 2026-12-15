#if os(macOS)
import AppKit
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
        func pointerPosition() -> CGPoint {
            let cursor = NSEvent.mouseLocation
            return CGPoint(x: cursor.x, y: (NSScreen.screens.first?.frame.maxY ?? 0) - cursor.y)
        }
        let more = window.buttons["More actions"].firstMatch
        let info = window.buttons["chatActions"].firstMatch
        let title = window.descendants(matching: .any)["chatInfoTitle"].firstMatch
        let originalWidth = composer.frame.width
        // Exercise both transitions, including a second trip to compact mode.
        for (index, entry) in [(short, false), (long, false), (short, true), (long, true),
                               (short, false), (short, true)].enumerated() {
            let (text, compact) = entry
            if compact != title.exists {
                XCTAssertTrue(info.waitForExistence(timeout: 5), "Missing Chat info button")
                let center = info.frame
                point(center.midX, center.midY).hover()
                point(center.midX, center.midY).click()
                if compact {
                    XCTAssertTrue(title.waitForExistence(timeout: 5), "Chat info did not open")
                    XCTAssertLessThan(composer.frame.width, originalWidth, "Inspector must narrow the conversation")
                } else {
                    XCTAssertTrue(title.waitForNonExistence(timeout: 5), "Chat info did not close")
                    XCTAssertEqual(composer.frame.width, originalWidth, accuracy: 1)
                }
                record("Chat info after click")
            }
            let label = window.staticTexts[text].firstMatch
            guard label.waitForExistence(timeout: 4) else {
                record("Missing message")
                return XCTFail(window.debugDescription)
            }
            // In a narrow thread the reserved slot can overlap the left edge
            // of the composer. Start in the margin, beyond that slot.
            point(composer.frame.minX - 20, label.frame.midY).hover()
            guard more.waitForNonExistence(timeout: 2) else {
                record("Stale actions in margin")
                return XCTFail("Empty space revealed controls at step \(index). More \(more.frame), text \(label.frame), pointer \(pointerPosition())")
            }
            // The empty strip itself must not start a hover. It is part of the
            // path to More only after the pointer first enters the bubble.
            point(label.frame.minX - 24, label.frame.midY).hover()
            record("Empty space")
            XCTAssertFalse(more.exists, "Hidden action strip responded before entering the bubble")
            let frame = label.frame
            point(frame.midX, frame.midY).hover()
            guard more.waitForExistence(timeout: 3) else {
                record("Missing actions")
                return XCTFail("No More at step \(index). Target \(frame), now \(label.frame), pointer \(pointerPosition()), sheets \(app.sheets.count), alerts \(app.alerts.count)")
            }
            record("Hover")
            XCTAssertEqual(window.buttons["React"].exists, !compact)
            XCTAssertLessThanOrEqual(more.frame.maxX, frame.minX - 12)
            XCTAssertGreaterThan(more.frame.minX, window.frame.minX)
            XCTAssertEqual(frame, label.frame)
            let target = more.frame
            XCTAssertEqual(target.midY, frame.midY, accuracy: 2, "More must be centered beside the message")
            point(frame.minX - 15, target.midY).hover()
            record("Bridge")
            XCTAssertTrue(more.exists, "Lost More crossing gap at step \(index). Target \(target), text \(label.frame), pointer \(pointerPosition())")
            point(target.midX, target.midY).hover()
            record("Over more")
            XCTAssertTrue(more.exists, "Lost More over button at step \(index). Target \(target), text \(label.frame), pointer \(pointerPosition())")
            point(target.midX, target.midY).click()
            let close = app.buttons["Close"].firstMatch
            guard close.waitForExistence(timeout: 3) else { return XCTFail(app.debugDescription) }
            record("Actions")
            close.click()
            XCTAssertTrue(close.waitForNonExistence(timeout: 3), "Message actions stayed open")
            record("After closing actions")
            if text == long && compact {
                XCTAssertGreaterThan(frame.height, 38, "The fixture must exercise a tall bubble")
                point(frame.midX, frame.midY).hover()
                XCTAssertTrue(more.waitForExistence(timeout: 3))
                point(frame.minX - 24, frame.minY + 1).hover()
                XCTAssertTrue(more.waitForNonExistence(timeout: 2), "Blank area beside a tall message kept controls open")
                record("Outside bridge")
            }
            if index == 0 {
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
