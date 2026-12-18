import XCTest
import CoreImage
#if os(macOS)
import AppKit
#endif

final class InvitationTests: XCTestCase {
    @MainActor
    func testInviteIsConfirmedBeforeSavingAndOpensAConversation() async throws {
        let app = XCUIApplication()
        app.launchEnvironment["MYCEL_NET"] = "local"
        app.launchEnvironment["MYCEL_TEST_PROFILE"] = UUID().uuidString
        #if os(macOS)
        app.launchArguments = ["-ApplePersistenceIgnoreState", "YES"]
        #endif
        app.launch()
        try confirmName(app)
        XCTAssertTrue(app.staticTexts["No chats yet"].firstMatch.waitForExistence(timeout: 20), app.debugDescription)
        XCTAssertTrue(app.buttons["Start a chat"].firstMatch.exists, app.debugDescription)

        #if os(iOS)
        openMyCode(app)
        app.buttons["Share invite link"].pressControl()
        let sheet = app.descendants(matching: .any).matching(NSPredicate(format: "label == 'Copy' OR label == 'Copy Link' OR identifier == 'com.apple.UIKit.activity.CopyToPasteboard'")).firstMatch
        XCTAssertTrue(sheet.waitForExistence(timeout: 8), app.debugDescription)
        sheet.pressControl()
        app.buttons["Done"].firstMatch.pressControl()
        #endif
        let fixture = try XCTUnwrap(Bundle(for: Self.self).url(forResource: "invite", withExtension: "txt"))
        let code = try String(contentsOf: fixture, encoding: .utf8).trimmingCharacters(in: .whitespacesAndNewlines)
        var parts = URLComponents()
        parts.scheme = "mycel"
        parts.host = "invite"
        parts.fragment = ProcessInfo.processInfo.environment["MYCEL_TEST_INVITE"] ?? code
        let url = try XCTUnwrap(parts.url)
        try await openInvite(url, app: app)
        XCTAssertTrue(app.buttons["Add Contact"].waitForExistence(timeout: 10), app.debugDescription)
        app.buttons["Cancel"].firstMatch.pressControl()
        XCTAssertTrue(app.staticTexts["No chats yet"].firstMatch.exists)

        try await openInvite(url, app: app)
        XCTAssertTrue(app.buttons["Add Contact"].firstMatch.waitForExistence(timeout: 10), app.debugDescription)
        app.buttons["Add Contact"].firstMatch.pressControl()
        let composer = app.descendants(matching: .any)["messageComposer"]
        XCTAssertTrue(composer.waitForExistence(timeout: 10), app.debugDescription)
        composer.pressControl()
        composer.typeText("Hello from Mycel")
        app.buttons["Send message"].pressControl()
        XCTAssertTrue(app.staticTexts["Hello from Mycel"].waitForExistence(timeout: 10))
        #if os(macOS)
        composer.click()
        app.typeKey(.return, modifierFlags: [])
        composer.typeText("FirstLast")
        for _ in 0..<4 { app.typeKey(.leftArrow, modifierFlags: []) }
        app.typeKey(.return, modifierFlags: [.shift])
        let multiline = "First\nLast"
        XCTAssertEqual(composer.value as? String, multiline)
        app.typeKey(.return, modifierFlags: [])
        XCTAssertTrue(app.staticTexts[multiline].firstMatch.waitForExistence(timeout: 5))
        XCTAssertFalse(app.buttons["Send message"].isEnabled)
        app.typeText("Second message")
        app.typeKey(.return, modifierFlags: [])
        XCTAssertTrue(app.staticTexts["Second message"].firstMatch.waitForExistence(timeout: 5))
        #endif
        try await openInvite(url, app: app)
        XCTAssertTrue(app.buttons["Add Contact"].firstMatch.waitForExistence(timeout: 10), app.debugDescription)
        app.buttons["Add Contact"].firstMatch.pressControl()
        XCTAssertTrue(app.staticTexts["Hello from Mycel"].waitForExistence(timeout: 10))
        #if os(iOS)
        // The chat preview can contain the same text in a split view.
        let bubble = try XCTUnwrap(app.staticTexts.matching(NSPredicate(format: "label == %@", "Hello from Mycel"))
            .allElementsBoundByIndex.max { $0.frame.midX < $1.frame.midX })
        let header = app.descendants(matching: .any)["chatActions"].firstMatch
        XCTAssertTrue(header.waitForExistence(timeout: 5))
        XCTAssertTrue(bubble.isHittable)
        XCTAssertGreaterThan(bubble.frame.minY, header.frame.maxY)
        XCTAssertLessThan(bubble.frame.maxY, composer.frame.minY)
        #endif
        let conversation = XCTAttachment(screenshot: app.windows.firstMatch.screenshot())
        conversation.name = "Conversation"
        conversation.lifetime = .keepAlways
        add(conversation)
        if app.buttons["BackButton"].exists { app.buttons["BackButton"].pressControl() }
        let recent = XCTAttachment(screenshot: app.windows.firstMatch.screenshot())
        recent.name = "Chats"
        recent.lifetime = .keepAlways
        add(recent)
    }

    @MainActor func testMyCodeRendersAndCanBeEntered() throws {
        let app = XCUIApplication()
        app.launchEnvironment["MYCEL_NET"] = "local"
        app.launchEnvironment["MYCEL_TEST_PROFILE"] = UUID().uuidString
        app.launch()
        try confirmName(app)
        openMyCode(app)
        let copy = app.buttons["Copy Mycel code"].firstMatch
        XCTAssertTrue(copy.waitForExistence(timeout: 8))
        let screenshot = app.windows.firstMatch.screenshot()
        #if os(macOS)
        let png = try XCTUnwrap(screenshot.image.tiffRepresentation)
        #else
        let png = screenshot.pngRepresentation
        #endif
        let attachment = XCTAttachment(screenshot: screenshot)
        attachment.name = "Compact-invite"
        attachment.lifetime = .keepAlways
        add(attachment)
        let image = try XCTUnwrap(CIImage(data: png))
        let detector = try XCTUnwrap(CIDetector(ofType: CIDetectorTypeQRCode, context: nil,
                                               options: [CIDetectorAccuracy: CIDetectorAccuracyHigh]))
        let code = try XCTUnwrap((detector.features(in: image).first as? CIQRCodeFeature)?.messageString)
        XCTAssertTrue(code.hasPrefix("MC1-"))
        XCTAssertLessThan(code.count, 90)
        copy.pressControl()
        XCTAssertTrue(app.buttons["Copied"].firstMatch.exists)
        #if os(macOS)
        app.radioButtons["Enter code"].firstMatch.pressControl()
        #else
        app.buttons["Enter code"].firstMatch.pressControl()
        #endif
        let field = app.descendants(matching: .any)["inviteInput"].firstMatch
        field.pressControl()
        field.typeText(code)
        app.buttons["Continue"].firstMatch.pressControl()
        XCTAssertTrue(app.staticTexts["This is your own Mycel code."].firstMatch.waitForExistence(timeout: 6))
    }

    @MainActor func testEnteringAnotherDevicesCompactCodeOpensChat() throws {
        guard let code = ProcessInfo.processInfo.environment["MYCEL_TEST_COMPACT"] else {
            throw XCTSkip("Requires a running peer with a compact invitation.")
        }
        let app = XCUIApplication()
        app.launchEnvironment["MYCEL_NET"] = "local"
        app.launchEnvironment["MYCEL_TEST_PROFILE"] = UUID().uuidString
        app.launch()
        try confirmName(app)
        openMyCode(app)
        #if os(macOS)
        app.radioButtons["Enter code"].firstMatch.pressControl()
        #else
        app.buttons["Enter code"].firstMatch.pressControl()
        #endif
        let field = app.descendants(matching: .any)["inviteInput"].firstMatch
        field.pressControl()
        field.typeText(code)
        app.buttons["Continue"].firstMatch.pressControl()
        XCTAssertTrue(app.staticTexts["Chat with Robin?"].firstMatch.waitForExistence(timeout: 12))
        app.buttons["Start chat"].firstMatch.pressControl()
        XCTAssertTrue(app.descendants(matching: .any)["messageComposer"].firstMatch.waitForExistence(timeout: 12))
    }

    @MainActor func testDraftAndSearchSurviveRelaunch() async throws {
        let app = XCUIApplication()
        app.launchEnvironment["MYCEL_NET"] = "local"
        app.launchEnvironment["MYCEL_TEST_PROFILE"] = UUID().uuidString
        #if os(macOS)
        app.launchArguments = ["-ApplePersistenceIgnoreState", "YES"]
        #endif
        app.launch()
        try confirmName(app)
        let fixture = try XCTUnwrap(Bundle(for: Self.self).url(forResource: "invite", withExtension: "txt"))
        let code = try String(contentsOf: fixture, encoding: .utf8).trimmingCharacters(in: .whitespacesAndNewlines)
        var parts = URLComponents()
        parts.scheme = "mycel-native"
        parts.host = "invite"
        parts.fragment = code
        let url = try XCTUnwrap(parts.url)
        try await openInvite(url, app: app)
        let start = app.buttons["Add Contact"].firstMatch
        XCTAssertTrue(start.waitForExistence(timeout: 10))
        start.pressControl()
        let composer = app.descendants(matching: .any)["messageComposer"].firstMatch
        XCTAssertTrue(composer.waitForExistence(timeout: 10))
        composer.pressControl()
        composer.typeText("Meeting by the clock")
        app.buttons["Send message"].firstMatch.pressControl()
        XCTAssertTrue(app.staticTexts["Meeting by the clock"].firstMatch.waitForExistence(timeout: 5))
        // A message still waiting for a connection explains the connection first.
        let info = app.buttons["messageInfo"].firstMatch
        XCTAssertTrue(info.label.contains("Waiting"), info.label)
        info.pressControl()
        XCTAssertTrue(app.staticTexts["No connection yet"].firstMatch.waitForExistence(timeout: 8), app.debugDescription)
        app.buttons["Close"].firstMatch.pressControl()
        composer.pressControl()
        composer.typeText("Keep this draft")
        // Drafts are saved after a short pause in typing (ChatPreferences.draftDelay).
        try await Task.sleep(nanoseconds: 1_500_000_000)
        app.terminate()
        app.launch()
        try await openInvite(url, app: app)
        XCTAssertTrue(start.waitForExistence(timeout: 10))
        start.pressControl()
        XCTAssertTrue(composer.waitForExistence(timeout: 10))
        XCTAssertEqual(composer.value as? String, "Keep this draft")
        let actions = app.descendants(matching: .any)["chatActions"].firstMatch
        actions.pressControl()
        let search = app.descendants(matching: .any).matching(NSPredicate(format: "label == 'Search messages' OR title == 'Search messages'")).firstMatch
        search.pressControl()
        let query = app.textFields["historySearch"].firstMatch
        XCTAssertTrue(query.waitForExistence(timeout: 5))
        query.pressControl()
        query.typeText("clock")
        let hit = app.buttons.matching(NSPredicate(format: "identifier BEGINSWITH %@", "historyResult-")).firstMatch
        XCTAssertTrue(hit.waitForExistence(timeout: 5))
        hit.pressControl()
        XCTAssertTrue(app.buttons["Back to latest messages"].firstMatch.waitForExistence(timeout: 5))
    }

    @MainActor func testMessageYourselfSurvivesRelaunch() throws {
        let app = XCUIApplication()
        app.launchEnvironment["MYCEL_NET"] = "local"
        app.launchEnvironment["MYCEL_TEST_PROFILE"] = UUID().uuidString
        #if os(macOS)
        app.launchArguments = ["-ApplePersistenceIgnoreState", "YES"]
        #endif
        app.launch()
        try confirmName(app)
        func openNotes() {
            let compose = app.buttons["newConversation"].firstMatch
            XCTAssertTrue(compose.waitForExistence(timeout: 15), app.debugDescription)
            compose.pressControl()
            let notes = app.buttons["messageYourself"].firstMatch
            XCTAssertTrue(notes.waitForExistence(timeout: 5), app.debugDescription)
            notes.pressControl()
        }
        openNotes()
        let composer = app.descendants(matching: .any)["messageComposer"].firstMatch
        XCTAssertTrue(composer.waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertFalse(app.descendants(matching: .any)["offlineNotice"].firstMatch.exists)
        composer.pressControl()
        let note = "Return the library books"
        composer.typeText(note)
        app.buttons["Send message"].firstMatch.pressControl()
        XCTAssertTrue(app.staticTexts[note].firstMatch.waitForExistence(timeout: 8), app.debugDescription)
        XCTAssertFalse(app.buttons["messageInfo"].firstMatch.exists)

        app.terminate()
        app.launch()
        openNotes()
        XCTAssertTrue(composer.waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertTrue(app.staticTexts[note].firstMatch.waitForExistence(timeout: 8), app.debugDescription)
    }

    #if os(iOS)
    @MainActor private func capture(_ name: String, app: XCUIApplication) {
        let attachment = XCTAttachment(screenshot: app.windows.firstMatch.screenshot())
        attachment.name = name
        attachment.lifetime = .keepAlways
        add(attachment)
    }

    @MainActor func testEraseProfileNeedsTheWordAndStartsFresh() throws {
        continueAfterFailure = false
        let app = XCUIApplication()
        app.launchEnvironment["MYCEL_NET"] = "local"
        app.launchEnvironment["MYCEL_TEST_PROFILE"] = UUID().uuidString
        app.launchEnvironment["MYCEL_DEBUG_NAMED"] = "1"
        app.launch()
        func openNotes() {
            let compose = app.buttons["newConversation"].firstMatch
            XCTAssertTrue(compose.waitForExistence(timeout: 15), app.debugDescription)
            compose.tap()
            let notes = app.buttons["messageYourself"].firstMatch
            XCTAssertTrue(notes.waitForExistence(timeout: 5), app.debugDescription)
            notes.tap()
        }
        openNotes()
        let composer = app.descendants(matching: .any)["messageComposer"].firstMatch
        XCTAssertTrue(composer.waitForExistence(timeout: 10), app.debugDescription)
        composer.tap()
        let note = "Spare key under the blue pot"
        composer.typeText(note)
        app.buttons["Send message"].firstMatch.tap()
        XCTAssertTrue(app.staticTexts[note].firstMatch.waitForExistence(timeout: 8), app.debugDescription)
        app.terminate()
        app.launch()

        let menu = app.descendants(matching: .any)["youMenu"].firstMatch
        XCTAssertTrue(menu.waitForExistence(timeout: 15), app.debugDescription)
        menu.tap()
        let settings = app.buttons["Settings"].firstMatch
        XCTAssertTrue(settings.waitForExistence(timeout: 10))
        settings.tap()
        let erase = app.buttons["eraseProfile"].firstMatch
        XCTAssertTrue(erase.waitForExistence(timeout: 12), app.debugDescription)
        for _ in 0..<6 where !erase.isHittable { app.swipeUp() }
        func confirm(_ word: String) {
            erase.tap()
            let alert = app.alerts["Erase this profile?"].firstMatch
            XCTAssertTrue(alert.waitForExistence(timeout: 5), app.debugDescription)
            capture("Erase confirmation", app: app)
            let field = alert.textFields.firstMatch
            field.tap()
            field.typeText(word)
            alert.buttons["Erase"].firstMatch.tap()
        }
        confirm("ERAS")
        let refused = app.staticTexts["Nothing was erased. Type ERASE to confirm."].firstMatch
        XCTAssertTrue(refused.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(erase.exists, "A wrong word must leave Settings and the profile in place")
        confirm("ERASE")
        let done = app.staticTexts["This profile was erased"].firstMatch
        XCTAssertTrue(done.waitForExistence(timeout: 20), app.debugDescription)
        capture("Profile erased", app: app)

        app.terminate()
        app.launch()
        openNotes()
        XCTAssertTrue(composer.waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertFalse(app.staticTexts[note].firstMatch.waitForExistence(timeout: 4), "The note must not survive an erase")
        capture("Fresh profile after erase", app: app)
    }

    @MainActor func testLocalOnlyBeforeStartupAndResourceOptOut() throws {
        continueAfterFailure = false
        let app = XCUIApplication()
        app.launchEnvironment["MYCEL_TEST_PROFILE"] = UUID().uuidString
        // Exercise the real LAN mode without advertising a test device on
        // the developer's network or carrying traffic for nearby devices.
        app.launchEnvironment["MYCEL_LINKS"] = "none"
        app.launchEnvironment["MYCEL_IP"] = "0"
        app.launchEnvironment["MYCEL_DEBUG_NAMED"] = "1"
        app.launch()
        let local = app.buttons["networkChoice.lan"].firstMatch
        XCTAssertTrue(local.waitForExistence(timeout: 10), app.debugDescription)
        local.tap()
        XCTAssertTrue(local.isSelected)
        capture("Local network choice", app: app)
        app.buttons["networkContinue"].firstMatch.tap()

        func openResources() {
            let menu = app.descendants(matching: .any)["youMenu"].firstMatch
            XCTAssertTrue(menu.waitForExistence(timeout: 15), app.debugDescription)
            menu.tap()
            let settings = app.buttons["Settings"].firstMatch
            XCTAssertTrue(settings.waitForExistence(timeout: 10))
            settings.tap()
            let resources = app.buttons.matching(NSPredicate(format: "label CONTAINS 'Forwarding and storage'")).firstMatch
            XCTAssertTrue(resources.waitForExistence(timeout: 12), app.debugDescription)
            if !resources.isHittable { app.swipeUp() }
            resources.tap()
        }
        openResources()
        let off = app.buttons["stopHelping"].firstMatch
        XCTAssertTrue(off.waitForExistence(timeout: 8), app.debugDescription)
        capture("Delivery resources", app: app)
        off.tap()
        app.buttons["Stop helping"].firstMatch.tap()
        let stopped = app.descendants(matching: .any)["helpingStopped"].firstMatch
        XCTAssertTrue(stopped.waitForExistence(timeout: 8), app.debugDescription)
        app.terminate()
        app.launch()
        openResources()
        XCTAssertTrue(stopped.waitForExistence(timeout: 8), app.debugDescription)
        XCTAssertFalse(off.exists)
        capture("Resource opt out after restart", app: app)
    }

    @MainActor func testReviewGroupInvite() throws {
        continueAfterFailure = false
        let app = XCUIApplication()
        app.launchEnvironment["MYCEL_TEST_PROFILE"] = UUID().uuidString
        app.launchEnvironment["MYCEL_NET"] = "local"
        app.launchEnvironment["MYCEL_LINKS"] = "none"
        app.launchEnvironment["MYCEL_DEBUG_NAMED"] = "1"
        app.launchEnvironment["MYCEL_DEBUG_SET_NAME"] = "Casey"
        app.launch()
        let compose = app.buttons["newConversation"].firstMatch
        XCTAssertTrue(compose.waitForExistence(timeout: 12))
        compose.tap()
        let join = app.buttons["Join a group by code"].firstMatch
        XCTAssertTrue(join.waitForExistence(timeout: 8), app.debugDescription)
        join.tap()
        let input = app.textFields["groupCodeInput"].firstMatch
        XCTAssertTrue(input.waitForExistence(timeout: 8), app.debugDescription)
        capture("Enter group invitation", app: app)
        let code = ProcessInfo.processInfo.environment["MYCEL_TEST_GROUP_OFFER"]
        input.tap()
        input.typeText(code ?? "MG1-incomplete")
        app.buttons["Review code"].firstMatch.tap()
        let create = app.buttons["Create response"].firstMatch
        if code == nil {
            XCTAssertTrue(app.descendants(matching: .any)["groupFailure"].firstMatch.waitForExistence(timeout: 6))
            XCTAssertFalse(create.exists)
            return
        }
        XCTAssertTrue(create.waitForExistence(timeout: 12), app.debugDescription)
        capture("Group admission review", app: app)
        create.tap()
        let copy = app.buttons["Copy code"].firstMatch
        XCTAssertTrue(copy.waitForExistence(timeout: 8), app.debugDescription)
        capture("Group response", app: app)
        copy.tap()
        XCTAssertTrue(app.buttons["Copied"].firstMatch.waitForExistence(timeout: 5))
    }

    /// The requester need not own a companion. Only the other participant
    /// can choose devices on their side. No fixture traffic leaves this test.
    @MainActor func testShareRequestWithoutLocalCompanions() async throws {
        continueAfterFailure = false
        let app = XCUIApplication()
        let fixture = try XCTUnwrap(Bundle(for: Self.self).url(forResource: "invite", withExtension: "txt"))
        app.launchArguments = ["-AppleLanguages", "(en)"]
        app.launchEnvironment["MYCEL_TEST_PROFILE"] = UUID().uuidString
        app.launchEnvironment["MYCEL_NET"] = "lan"
        app.launchEnvironment["MYCEL_IP"] = "0"
        app.launchEnvironment["MYCEL_LINKS"] = "none"
        app.launchEnvironment["MYCEL_DEBUG_NAMED"] = "1"
        app.launch()
        defer { app.terminate() }
        XCTAssertTrue(app.buttons["Start a chat"].firstMatch.waitForExistence(timeout: 20))
        var invite = URLComponents()
        invite.scheme = "mycel-native"
        invite.host = "invite"
        invite.fragment = try String(contentsOf: fixture, encoding: .utf8).trimmingCharacters(in: .whitespacesAndNewlines)
        try await openInvite(XCTUnwrap(invite.url), app: app)
        let add = app.buttons["Add Contact"].firstMatch
        XCTAssertTrue(add.waitForExistence(timeout: 10))
        add.tap()

        let info = app.descendants(matching: .any)["chatActions"].firstMatch
        XCTAssertTrue(info.waitForExistence(timeout: 25))
        info.tap()
        let sharing = app.buttons["shareWithDevices"].firstMatch
        XCTAssertTrue(sharing.waitForExistence(timeout: 8))
        if !sharing.isHittable { app.swipeUp() }
        sharing.tap()

        let start = app.buttons["sharingStart"].firstMatch
        XCTAssertTrue(start.waitForExistence(timeout: 10))
        XCTAssertTrue(start.wait(for: \.isEnabled, toEqual: true, timeout: 8))
        XCTAssertTrue(app.staticTexts["Share chat"].firstMatch.isHittable)
        capture("Request without a local companion", app: app)
        if !start.isHittable { app.swipeUp() }
        start.tap()
        let cancel = app.buttons["sharingCancelRequest"].firstMatch
        XCTAssertTrue(cancel.waitForExistence(timeout: 10))
        capture("Waiting for the other person", app: app)
        if !cancel.isHittable { app.swipeUp() }
        cancel.tap()
        XCTAssertTrue(start.waitForExistence(timeout: 10))
        XCTAssertTrue(start.wait(for: \.isEnabled, toEqual: true, timeout: 8))
    }

    /// Restarting between each exchange also exercises recovery of the pending offer
    /// and response. Both profiles use disposable, independent storage.
    @MainActor func testLinkTwoProfilesAcrossRelaunches() throws {
        continueAfterFailure = false
        let app = XCUIApplication()
        app.launchEnvironment["MYCEL_NET"] = "local"
        app.launchEnvironment["MYCEL_LINKS"] = "none"
        let first = UUID().uuidString, second = UUID().uuidString

        func tap(_ name: String) {
            let button = app.buttons[name].firstMatch
            XCTAssertTrue(button.waitForExistence(timeout: 12), "Expected " + name)
            button.tap()
        }
        func open(_ profile: String, name: String? = nil) throws {
            app.launchEnvironment["MYCEL_TEST_PROFILE"] = profile
            app.launch()
            if let name { try confirmName(app, name: name) }
            let menu = app.descendants(matching: .any)["youMenu"].firstMatch
            XCTAssertTrue(menu.waitForExistence(timeout: 20))
            menu.tap()
            tap("Linked devices")
        }
        func code() throws -> String {
            let text = app.descendants(matching: .any)["pairingCode"].firstMatch
            XCTAssertTrue(text.waitForExistence(timeout: 10))
            let value = text.label.hasPrefix("ML1-") ? text.label : try XCTUnwrap(text.value as? String)
            XCTAssertTrue(value.hasPrefix("ML1-"))
            return value
        }
        func submit(_ value: String, confirm: String) {
            let input = app.textFields["linkCode"].firstMatch
            XCTAssertTrue(input.waitForExistence(timeout: 10))
            input.tap()
            input.typeText(value)
            tap("Continue")
            tap(confirm)
        }

        try open(first, name: "Robin Phone")
        tap("Link a new device")
        let invitation = try code()
        try open(second, name: "Robin Tablet")
        submit(invitation, confirm: "Accept invitation")
        let response = try code()
        try open(first)
        submit(response, confirm: "Authorize device")
        let receipt = try code()
        try open(second)
        submit(receipt, confirm: "Finish linking")
        XCTAssertTrue(app.staticTexts["Device linked."].firstMatch.waitForExistence(timeout: 12))
        XCTAssertTrue(app.buttons["Unlink"].firstMatch.exists)
    }
    #endif

    @MainActor func testCapturePreparedConversation() throws {
        let env = ProcessInfo.processInfo.environment
        guard let directory = env["MYCEL_SCREEN_PROFILE"], let id = env["MYCEL_SCREEN_CHAT"] else {
            throw XCTSkip("Requires an isolated screenshot profile.")
        }
        let app = XCUIApplication()
        app.launchEnvironment["MYCEL_DATA_DIR"] = directory
        app.launchEnvironment["MYCEL_NET"] = "local"
        #if os(macOS)
        app.launchArguments = ["-ApplePersistenceIgnoreState", "YES"]
        #endif
        app.launch()
        let row = app.descendants(matching: .any)["chat-" + id].firstMatch
        XCTAssertTrue(row.waitForExistence(timeout: 15), app.debugDescription)
        let chats = XCTAttachment(screenshot: app.windows.firstMatch.screenshot())
        chats.name = "Paper-Chats"
        chats.lifetime = .keepAlways
        add(chats)
        #if os(macOS)
        row.click()
        #else
        row.pressControl()
        #endif
        XCTAssertTrue(app.staticTexts["Absolutely. Doors open at ten."].firstMatch.waitForExistence(timeout: 12), app.debugDescription)
        XCTAssertTrue(app.buttons["Open Side A.png"].firstMatch.waitForExistence(timeout: 8), app.debugDescription)
        let chat = XCTAttachment(screenshot: app.windows.firstMatch.screenshot())
        chat.name = "Paper-Conversation"
        chat.lifetime = .keepAlways
        add(chat)
    }

    /// A new profile starts on the black name screen (SCREENS.md §1): the field is empty,
    /// Continue on an empty field asks for a name, then a typed name goes through.
    @MainActor private func confirmName(_ app: XCUIApplication, name: String = "Robin Test") throws {
        let field = app.descendants(matching: .any)["nameField"].firstMatch
        XCTAssertTrue(field.waitForExistence(timeout: 20), app.debugDescription)
        XCTAssertTrue((field.value as? String ?? "").isEmpty || field.value as? String == "Your name",
                      "name field should start empty, found \(String(describing: field.value))")
        app.buttons["Continue"].firstMatch.pressControl()
        XCTAssertTrue(app.staticTexts["Enter your name"].firstMatch.waitForExistence(timeout: 5), app.debugDescription)
        field.pressControl()
        field.typeText(name)
        app.buttons["Continue"].firstMatch.pressControl()
        let skip = app.buttons["Skip"].firstMatch
        XCTAssertTrue(skip.waitForExistence(timeout: 10), app.debugDescription)
        skip.pressControl()
        for title in ["Find people near you", "Know when a message arrives"] {
            XCTAssertTrue(app.staticTexts[title].firstMatch.waitForExistence(timeout: 10), app.debugDescription)
            app.buttons["Continue"].firstMatch.pressControl()
            #if os(iOS)
            // Exercise the denied path on first launch. Later runs may have no system prompt.
            let system = XCUIApplication(bundleIdentifier: "com.apple.springboard")
            let deny = system.alerts.buttons.matching(NSPredicate(format: "label IN %@", ["Don’t Allow", "Don't Allow"])).firstMatch
            for _ in 0..<2 {
                if !deny.waitForExistence(timeout: 2) { break }
                deny.tap()
            }
            #endif
        }
        XCTAssertTrue(app.descendants(matching: .any)["youMenu"].firstMatch.waitForExistence(timeout: 10), app.debugDescription)
    }

    /// Your code opens from the you menu in the Chats header (SCREENS.md §2.1): a popover on
    /// the Mac, a sheet on iPhone.
    @MainActor private func openMyCode(_ app: XCUIApplication) {
        let you = app.descendants(matching: .any)["youMenu"].firstMatch
        XCTAssertTrue(you.waitForExistence(timeout: 15), app.debugDescription)
        you.pressControl()
        let item = app.buttons["Your code"].firstMatch
        XCTAssertTrue(item.waitForExistence(timeout: 5), app.debugDescription)
        item.pressControl()
    }

    @MainActor private func openInvite(_ url: URL, app: XCUIApplication) async throws {
        #if os(macOS)
        let running = try XCTUnwrap(NSRunningApplication.runningApplications(withBundleIdentifier: "com.atullal.mycel.native").first(where: { $0.isActive })?.bundleURL)
        _ = try await NSWorkspace.shared.open([url], withApplicationAt: running, configuration: NSWorkspace.OpenConfiguration())
        #else
        app.open(url)
        #endif
    }
}

private extension XCUIElement {
    @MainActor func pressControl() {
        #if os(macOS)
        click()
        #else
        tap()
        #endif
    }
}
