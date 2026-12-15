#if os(iOS)
import XCTest
import UIKit

/// Exercise the actual rendered conversation. Token contrast alone cannot
/// catch a system-dimmed prompt or a gradient missing its coordinate space.
final class ConversationAppearanceTests: XCTestCase {
    @MainActor private func launch(_ profile: String = UUID().uuidString, group: Bool = false, history: Bool = false) -> XCUIApplication {
        let app = XCUIApplication()
        app.launchEnvironment["MYCEL_TEST_PROFILE"] = profile
        app.launchEnvironment["MYCEL_NET"] = "lan"
        app.launchEnvironment["MYCEL_IP"] = "0"
        app.launchEnvironment["MYCEL_LINKS"] = "none"
        app.launchEnvironment["MYCEL_DEBUG_NAMED"] = "1"
        app.launchArguments = ["-AppleLanguages", "(en)", "-AppleLocale", "en_US"]
        if group || history {
            // Create a second, empty group on this profile without linking to any peers.
            app.launchEnvironment["MYCEL_DEBUG_GROUP"] = "Books|none"
            app.launchEnvironment["MYCEL_DEBUG_OPEN"] = "Books"
        }
        if history {
            // Force a thread taller than both an iPhone and a full-screen iPad.
            let body = (1...72).map { "Reading list \($0)" }.joined(separator: "\n")
            app.launchEnvironment["MYCEL_DEBUG_SEND"] = "Books|First book;;Books|\(body);;Books|Latest book"
        }
        app.launch()
        return app
    }

    @MainActor private func openNotes(_ app: XCUIApplication) {
        let compose = app.buttons["newConversation"].firstMatch
        guard compose.waitForExistence(timeout: 20) else { return XCTFail("Missing compose button") }
        compose.tap()
        let notes = app.buttons["messageYourself"].firstMatch
        guard notes.waitForExistence(timeout: 5) else { return XCTFail("Missing personal chat") }
        notes.tap()
    }

    @MainActor
    func testComposerAndQuotedReply() throws {
        let app = launch()
        openNotes(app)
        let field = app.descendants(matching: .any)["messageComposer"].firstMatch
        guard field.waitForExistence(timeout: 10) else { return XCTFail("Missing composer") }
        XCTAssertEqual(field.label, "Message yourself")
        capture(app, "Composer")
        let pixels = try colours(in: field)
        let luminances = pixels.map(luminance)
        let contrast = (try XCTUnwrap(luminances.max()) + 0.05) / (try XCTUnwrap(luminances.min()) + 0.05)
        XCTAssertGreaterThanOrEqual(contrast, 4.5, "Hint contrast in the empty composer")

        let original = "Pack the green thermos"
        let reply = "Packed"
        let send = app.buttons["Send message"].firstMatch
        field.tap()
        field.typeText(original)
        send.tap()
        let first = app.staticTexts[original].firstMatch
        guard first.waitForExistence(timeout: 8) else { return XCTFail("Missing original message") }
        let bubble = try XCTUnwrap(app.staticTexts.matching(NSPredicate(format: "label == %@", original))
            .allElementsBoundByIndex.max { $0.frame.midX < $1.frame.midX })
        bubble.press(forDuration: 0.7)
        let action = app.buttons["Reply"].firstMatch
        guard action.waitForExistence(timeout: 5) else { return XCTFail("Missing reply action") }
        action.tap()
        guard app.buttons["Cancel reply"].firstMatch.waitForExistence(timeout: 5) else {
            return XCTFail("Missing reply preview")
        }
        field.tap()
        field.typeText(reply)
        send.tap()
        let quote = app.buttons["Go to the message this replies to"].firstMatch
        guard quote.waitForExistence(timeout: 8) else { return XCTFail("Missing quoted message") }
        capture(app, "Quoted reply")
        let clock = app.staticTexts["messageTimestamp"].firstMatch
        XCTAssertTrue(clock.waitForExistence(timeout: 3))
        XCTAssertEqual(clock.frame.maxX, quote.frame.maxX, accuracy: 16, "Time should follow the full bubble width")

        // On iPad the last text can also appear in the Chats sidebar.
        let latest = try XCTUnwrap(app.staticTexts.matching(NSPredicate(format: "label == %@", reply))
            .allElementsBoundByIndex.max { $0.frame.midX < $1.frame.midX })
        XCTAssertTrue(latest.isHittable)
        let top = try backgroundGreen(in: app.staticTexts[original].firstMatch)
        let bottom = try backgroundGreen(in: latest)
        XCTAssertGreaterThan(top, bottom, "Outgoing messages should sample the same column gradient")
    }

    @MainActor
    func testChatColorScopePersistenceAndReset() throws {
        continueAfterFailure = false
        let profile = UUID().uuidString

        func openPicker(_ app: XCUIApplication, expected: String) {
            let info = app.descendants(matching: .any)["chatActions"].firstMatch
            XCTAssertTrue(info.waitForExistence(timeout: 20))
            info.tap()
            let row = app.buttons["chatColor"].firstMatch
            XCTAssertTrue(row.waitForExistence(timeout: 5))
            row.tap()
            let choice = app.buttons["chatColor." + expected].firstMatch
            XCTAssertTrue(choice.waitForExistence(timeout: 5))
            XCTAssertTrue(choice.isSelected)
        }

        var app = launch(profile)
        openNotes(app)
        openPicker(app, expected: "default")
        for color in ["petrol", "pine", "periwinkle", "cranberry"] {
            let choice = app.buttons["chatColor." + color].firstMatch
            choice.tap()
            XCTAssertTrue(choice.isSelected)
            XCTAssertFalse(app.buttons["chatColor.default"].firstMatch.isSelected)
        }
        capture(app, "Cranberry preview")
        app.buttons["Done"].firstMatch.tap()
        let composer = app.descendants(matching: .any)["messageComposer"].firstMatch
        XCTAssertTrue(composer.waitForExistence(timeout: 5))
        composer.tap()
        composer.typeText("A red bookmark")
        app.buttons["Send message"].firstMatch.tap()
        let message = app.staticTexts["A red bookmark"].firstMatch
        XCTAssertTrue(message.waitForExistence(timeout: 8))
        let bubble = try XCTUnwrap(app.staticTexts.matching(NSPredicate(format: "label == %@", "A red bookmark"))
            .allElementsBoundByIndex.max { $0.frame.midX < $1.frame.midX })
        let red = try XCTUnwrap(colours(in: bubble).map { ($0 >> 16) & 255 }.min())
        XCTAssertTrue((125...180).contains(red), "Cranberry should recolor the outgoing message")
        capture(app, "Cranberry message")
        app.terminate()

        app = launch(profile, group: true)
        openPicker(app, expected: "default")
        capture(app, "Independent group color")
        app.terminate()

        app = launch()
        openNotes(app)
        openPicker(app, expected: "default")
        app.terminate()

        app = launch(profile)
        openNotes(app)
        openPicker(app, expected: "cranberry")
        let reset = app.buttons["chatColor.default"].firstMatch
        reset.tap()
        XCTAssertTrue(reset.isSelected)
        app.terminate()

        app = launch(profile)
        openNotes(app)
        openPicker(app, expected: "default")
    }

    @MainActor
    func testAdaptiveChatNavigation() {
        continueAfterFailure = false
        let app = launch()
        openNotes(app)
        let back = app.buttons["BackButton"].firstMatch
        if UIDevice.current.userInterfaceIdiom != .pad {
            XCTAssertTrue(back.waitForExistence(timeout: 8))
            XCTAssertFalse(app.buttons["chatInspector"].firstMatch.exists)
            return
        }
        let collapse = app.buttons["hideSidebar"].firstMatch
        let expand = app.buttons["showSidebar"].firstMatch
        let info = app.buttons["chatInspector"].firstMatch
        XCTAssertTrue(info.waitForExistence(timeout: 8))
        XCTAssertFalse(back.exists)
        XCTAssertTrue(collapse.waitForExistence(timeout: 5))
        collapse.tap()
        XCTAssertTrue(expand.waitForExistence(timeout: 5))
        info.tap()
        let done = app.buttons["Done"].firstMatch
        XCTAssertTrue(done.waitForExistence(timeout: 5))
        capture(app, "Chat inspector")
        done.tap()
        XCTAssertTrue(expand.waitForExistence(timeout: 5))
        expand.tap()
        XCTAssertTrue(collapse.waitForExistence(timeout: 5))
        info.tap()
        XCTAssertTrue(done.waitForExistence(timeout: 5))
        done.tap()
        XCTAssertTrue(collapse.waitForExistence(timeout: 5))
    }

    @MainActor
    func testFirstAndLatestMessagesClearHeaderAndComposer() throws {
        continueAfterFailure = false
        let app = launch(history: true)
        let header = app.descendants(matching: .any)["chatActions"].firstMatch
        XCTAssertTrue(header.waitForExistence(timeout: 60))
        if UIDevice.current.userInterfaceIdiom == .pad {
            let hide = app.buttons["hideSidebar"].firstMatch
            XCTAssertTrue(hide.waitForExistence(timeout: 5))
            XCTAssertEqual(header.frame.midY, hide.frame.midY, accuracy: 10, "Both columns need one top bar")
        }
        let composer = app.descendants(matching: .any)["messageComposer"].firstMatch
        XCTAssertTrue(composer.waitForExistence(timeout: 10))
        let latest = try XCTUnwrap(app.staticTexts.matching(NSPredicate(format: "label == %@", "Latest book"))
            .allElementsBoundByIndex.max { $0.frame.midX < $1.frame.midX })
        XCTAssertTrue(latest.isHittable)
        XCTAssertGreaterThan(latest.frame.minX, header.frame.minX)
        XCTAssertLessThan(latest.frame.maxY, composer.frame.minY)
        capture(app, "Latest message clear of composer")

        // Scroll the conversation, never the sidebar alongside it on iPad.
        let first = app.staticTexts["First book"].firstMatch
        let origin = app.coordinate(withNormalizedOffset: CGVector(dx: 0.75, dy: 0.30))
        for _ in 0..<5 {
            if first.exists && first.isHittable && first.frame.minY > header.frame.maxY { break }
            origin.press(forDuration: 0.06, thenDragTo: app.coordinate(withNormalizedOffset: CGVector(dx: 0.75, dy: 0.83)))
        }
        XCTAssertTrue(first.waitForExistence(timeout: 5))
        XCTAssertTrue(first.isHittable)
        XCTAssertGreaterThan(first.frame.minY, header.frame.maxY)
        capture(app, "First message clear of header")
    }

    @MainActor private func capture(_ app: XCUIApplication, _ title: String) {
        let attachment = XCTAttachment(screenshot: app.windows.firstMatch.screenshot())
        attachment.name = title
        attachment.lifetime = .keepAlways
        add(attachment)
    }

    @MainActor private func colours(in element: XCUIElement) throws -> Set<UInt32> {
        let image = try XCTUnwrap(element.screenshot().image.cgImage)
        let space = try XCTUnwrap(CGColorSpace(name: CGColorSpace.sRGB))
        let format = CGBitmapInfo.byteOrder32Little.rawValue | CGImageAlphaInfo.premultipliedFirst.rawValue
        let context = try XCTUnwrap(CGContext(data: nil, width: image.width, height: image.height,
                                             bitsPerComponent: 8, bytesPerRow: 4 * image.width,
                                             space: space, bitmapInfo: format))
        context.draw(image, in: CGRect(x: 0, y: 0, width: image.width, height: image.height))
        let data = try XCTUnwrap(context.data).assumingMemoryBound(to: UInt32.self)
        return Set(UnsafeBufferPointer(start: data, count: image.width * image.height))
    }

    private func luminance(_ pixel: UInt32) -> Double {
        func linear(_ channel: UInt32) -> Double {
            let v = Double(channel & 255) / 255
            return v <= 0.04045 ? v / 12.92 : pow((v + 0.055) / 1.055, 2.4)
        }
        return 0.2126 * linear(pixel >> 16) + 0.7152 * linear(pixel >> 8) + 0.0722 * linear(pixel)
    }

    @MainActor private func backgroundGreen(in text: XCUIElement) throws -> UInt32 {
        // White text and antialiasing can only lighten the bubble.
        let green = try XCTUnwrap(colours(in: text).map { ($0 >> 8) & 255 }.min())
        XCTAssertTrue((65...120).contains(green), "Expected the petrol background")
        return green
    }
}
#endif
