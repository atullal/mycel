import SwiftUI

/// The call itself, on a dark ground whatever the app's appearance (Paper: Outgoing call,
/// Incoming video call, Audio call, Video call, Video paused, Group call, Unanswered call,
/// Call could not connect, Microphone permission). Shown by `.callStage()`.
struct CallScreen: View {
    let call: PhoneCall
    @EnvironmentObject private var model: ChatsModel
    @ObservedObject private var stage = CallStage.shared
    @ObservedObject private var presence = PresenceStore.shared
    @Environment(\.openURL) private var openURL
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.dynamicTypeSize) private var typeSize
    @State private var pulse = false
    #if os(iOS)
    @ObservedObject private var route = CallAudioRoute.shared
    #endif
    /// VoiceOver starts on the caller's name, then the status, then Decline and Accept.
    @AccessibilityFocusState private var nameFocused: Bool
    @ScaledMetric(relativeTo: .title3) private var chevron: CGFloat = 18
    @ScaledMetric(relativeTo: .title3) private var messageGlyph: CGFloat = 18

    private var avatarKey: String {
        model.chat(for: call)?.portraitKey ?? (call.group ? call.conversation : call.peer)
    }

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Button { stage.minimize(call.id) } label: {
                    Image(systemName: "chevron.down").font(.system(size: min(chevron, 26), weight: .medium))
                        .foregroundStyle(Color.white)
                        .frame(width: 44, height: 44).contentShape(Rectangle())
                }
                    .buttonStyle(.plain)
                    .keyboardShortcut(.cancelAction)
                    .help("Back to Chats")
                    .accessibilityLabel("Back to chats")
                    .accessibilitySortPriority(0)
                Spacer()
            }
            Spacer(minLength: Theme.Space.l)
            media.accessibilitySortPriority(1)
            VStack(spacing: Theme.Space.xs) {
                // Two lines, then the middle goes, so both ends of a long name stay readable.
                Text(verbatim: call.name).mycelType(Theme.Typo.callName).foregroundStyle(Color.white)
                    .multilineTextAlignment(.center).lineLimit(2).truncationMode(.middle)
                    .accessibilityAddTraits(.isHeader)
                    .accessibilityFocused($nameFocused)
                    .accessibilitySortPriority(4)
                status.mycelType(Theme.Typo.timer)
                    .foregroundStyle(call.needsAttention ? Theme.OnBlack.danger : Theme.onBlack2)
                    .multilineTextAlignment(.center)
                    .accessibilitySortPriority(3)
            }
            .accessibilityElement(children: .contain)
            .accessibilitySortPriority(4)
            .padding(.top, Theme.Space.xl)
            if let note {
                note.mycelType(Theme.Typo.meta).foregroundStyle(Theme.onBlack2).multilineTextAlignment(.center)
                    .fixedSize(horizontal: false, vertical: true).frame(maxWidth: 360).padding(.top, Theme.Space.m)
                    .accessibilitySortPriority(3)
            }
            Spacer(minLength: Theme.Space.l)
            controls.accessibilitySortPriority(2)
        }
        .padding(Theme.Space.xl)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Theme.brandGround)
        .environment(\.colorScheme, .dark)
        .accessibilityElement(children: .contain)
        .accessibilityLabel(Text("Call with \(call.name)"))
        // The call covers the window: VoiceOver stays inside it until it's minimised.
        .accessibilityAddTraits(.isModal)
        .onAppear { nameFocused = true }
        .onChange(of: call.id) { _, _ in nameFocused = true }
    }

    // MARK: Picture

    @ViewBuilder private var media: some View {
        if call.state == "active" {
            CallVideo(call: call, layout: .stage, avatarKey: avatarKey).id(call.id).frame(maxWidth: 720)
        } else {
            ZStack {
                if ringing && !reduceMotion {
                    Circle().strokeBorder(Theme.onBlackFill, lineWidth: 2).frame(width: 96, height: 96)
                        .scaleEffect(pulse ? 1.35 : 1).opacity(pulse ? 0 : 0.8)
                        .animation(.mycelEnter(duration: 1.6).repeatForever(autoreverses: false), value: pulse)
                        .onAppear { pulse = true }
                        .accessibilityHidden(true)
                }
                if let chat = model.chat(for: call) { ConversationAvatar(chat: chat, size: MycelTokens.Sizes.avatarProfile) }
                else { PersonAvatar(id: avatarKey, name: call.name, size: MycelTokens.Sizes.avatarProfile) }
            }
        }
    }

    private var ringing: Bool { call.state == "ringing" || call.state == "connecting" }

    // MARK: Words

    @ViewBuilder private var status: some View {
        if call.state == "active" {
            if call.video.paused {
                Text("Video paused · audio continues")
            } else if call.group {
                let people = call.participants.count + 1
                CallClock(call: call) { time in Text("\(people) people · \(time)") }
            } else if call.isVideo {
                CallClock(call: call) { time in Text("Video call · \(time)") }
            } else {
                CallClock(call: call) { time in Text("Audio call · \(time)") }
            }
        } else if call.state == "ringing" && call.incoming
                    && presence.presence(of: call.peer) == .nearby {
            Text("\(call.waitingText) · Nearby")
        } else {
            Text(verbatim: call.waitingText)
        }
    }

    private var note: Text? {
        if call.unreachable {
            return Text("Try again later or leave \(call.firstName) a message. Mycel will send it when there’s a connection.")
        }
        switch call.endReason {
        case "micDenied":
            #if os(macOS)
            return Text("Allow microphone access for Mycel in System Settings to join a call.")
            #else
            return Text("Allow microphone access for Mycel in Settings to join a call.")
            #endif
        case "full": return Text("Try again when someone leaves.")
        default: break
        }
        if call.state == "active", let error = call.video.error { return Text(verbatim: error) }
        return nil
    }

    // MARK: Buttons

    @ViewBuilder private var controls: some View {
        if call.state == "ringing" && call.incoming, let chat = model.chat(for: call) {
            // A quiet ring button above the answer row: reply with a message instead.
            Button {
                model.selection = chat.id
                stage.minimize(call.id)
            } label: {
                VStack(spacing: Theme.Space.s) {
                    Image(systemName: "bubble.left.fill").font(.system(size: min(messageGlyph, 26), weight: .semibold))
                        .foregroundStyle(Color.white)
                        .frame(width: MycelTokens.Sizes.callMessageButton, height: MycelTokens.Sizes.callMessageButton)
                        .overlay(Circle().strokeBorder(Theme.onBlackFill, lineWidth: 1))
                        .accessibilityHidden(true)
                    Text("Message").mycelType(Theme.Typo.meta).foregroundStyle(Theme.onBlack3)
                }
                .frame(minWidth: 64, minHeight: 64)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel(Text("Message"))
            .accessibilityHint(Text("Opens the chat instead of answering"))
            .padding(.bottom, Theme.Space.xl)
        }
        // Decline left (read first), accept right, centres 112 apart (DESIGN.md §7.18); at
        // accessibility text sizes each button takes a wider slot, centres 180 apart, and a
        // row that no longer fits wraps two to a line.
        let large = typeSize.isAccessibilitySize
        ViewThatFits(in: .horizontal) {
            HStack(alignment: .top, spacing: large ? CallButton.accessibleGap : 48) { buttons }
            // Four buttons on a narrow phone (Mute, Video, Speaker, End).
            HStack(alignment: .top, spacing: large ? CallButton.accessibleGap : Theme.Space.l) { buttons }
            LazyVGrid(columns: Array(repeating: GridItem(.fixed(CallButton.accessibleSlot), spacing: CallButton.accessibleGap,
                                                         alignment: .top), count: 2),
                      spacing: Theme.Space.l) { buttons }
        }
    }

    @ViewBuilder private var buttons: some View {
        Group {
            switch call.state {
            case "ringing" where call.incoming:
                CallButton(icon: "phone.down.fill", title: "Decline", role: .danger) { model.control("decline_call", id: call.id) }
                if call.isVideo {
                    CallButton(icon: "phone.fill", title: "Accept", role: .accept) { model.answer(call, video: false) }
                    CallButton(icon: "video.fill", title: "Accept with video", role: .accept) { model.answer(call, video: true) }
                        .keyboardShortcut(.defaultAction)
                } else {
                    CallButton(icon: "phone.fill", title: "Accept", role: .accept) { model.answer(call, video: false) }
                        .keyboardShortcut(.defaultAction)
                }
            case "active":
                CallButton(icon: call.muted ? "mic.slash.fill" : "mic.fill", title: "Mute",
                           role: call.muted ? .on : .neutral) {
                    model.control("set_muted", id: call.id, muted: !call.muted)
                }
                .accessibilityValue(call.muted ? Text("On") : Text("Off"))
                CallButton(icon: call.video.camera == "on" ? "video.fill" : "video.slash.fill", title: "Video",
                           role: call.video.camera == "on" ? .on : .neutral) {
                    model.control("set_camera", id: call.id, camera: call.video.camera != "on")
                }
                .accessibilityValue(call.video.camera == "on" ? Text("On") : Text("Off"))
                #if os(iOS)
                speakerButton
                #endif
                CallButton(icon: "phone.down.fill", title: "End", role: .danger) {
                    model.control("end_call", id: call.id)
                }
            case "joinable":
                CallButton(icon: "phone.fill", title: "Join", role: .accept) { model.answer(call, video: false) }
                CallButton(icon: "chevron.down", title: "Not Now") { stage.minimize(call.id) }
            case "ended":
                endedControls
            default:
                CallButton(icon: "phone.down.fill", title: "End", role: .danger) {
                    model.control("end_call", id: call.id)
                }
            }
        }
    }

    #if os(iOS)
    /// Speaker (Paper Pb3 row 10): toggles the loudspeaker, or with headphones or Bluetooth
    /// connected opens the system's route menu (CallAudioRoute).
    @ViewBuilder private var speakerButton: some View {
        if route.hasExternalRoutes {
            VStack(spacing: Theme.Space.s) {
                AudioRoutePicker(tint: .white, activeTint: .white)
                    .frame(width: MycelTokens.Sizes.callButton, height: MycelTokens.Sizes.callButton)
                    .background(Theme.onBlackFill, in: Circle())
                Text("Audio").mycelType(Theme.Typo.meta).foregroundStyle(Theme.onBlack3).lineLimit(1)
                    .accessibilityHidden(true)
            }
            .frame(minWidth: 64)
            .frame(width: typeSize.isAccessibilitySize ? CallButton.accessibleSlot : nil)
            .accessibilityElement(children: .combine)
            .accessibilityLabel(Text("Audio output"))
            .accessibilityValue(Text(verbatim: route.routeName))
        } else {
            CallButton(icon: route.speaker ? "speaker.wave.3.fill" : "speaker.wave.2.fill", title: "Speaker",
                       role: route.speaker ? .on : .neutral) { route.toggleSpeaker() }
                .accessibilityValue(route.speaker ? Text("On") : Text("Off"))
        }
    }
    #endif

    @ViewBuilder private var endedControls: some View {
        let chat = model.chat(for: call)
        if call.unreachable {
            if let chat {
                CallButton(icon: "bubble.left.fill", title: "Send a Message", role: .accept) {
                    model.selection = chat.id
                    model.dismissCall(call)
                }
                CallButton(icon: "arrow.clockwise", title: "Try Again") { model.callAgain(call) }
            }
            close
        } else if call.endReason == "micDenied" {
            CallButton(icon: "gearshape.fill", title: "Open Settings", role: .accept) { openMicrophoneSettings() }
            close
        } else if call.endReason == "missed" {
            if chat != nil {
                CallButton(icon: "phone.fill", title: "Call Back", role: .accept) { model.callAgain(call) }
            }
            close
        } else {
            if chat != nil, call.endReason != "full" {
                CallButton(icon: "arrow.counterclockwise", title: "Call Again") { model.callAgain(call) }
            }
            close
        }
    }

    private var close: some View {
        CallButton(icon: "xmark", title: "Close") { model.dismissCall(call) }
    }

    private func openMicrophoneSettings() {
        #if os(macOS)
        let target = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone")
        #else
        let target = URL(string: UIApplication.openSettingsURLString)
        #endif
        if let target { openURL(target) }
        model.dismissCall(call)
    }
}
