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
    @State private var pulse = false

    private var avatarKey: String {
        model.chat(for: call)?.portraitKey ?? (call.group ? call.conversation : call.peer)
    }

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Button { stage.minimize(call.id) } label: {
                    Image(systemName: "chevron.down").font(.system(size: 18, weight: .medium)).foregroundStyle(Color.white)
                        .frame(width: 44, height: 44).contentShape(Rectangle())
                }
                    .buttonStyle(.plain)
                    .keyboardShortcut(.cancelAction)
                    .help("Back to chats")
                    .accessibilityLabel("Back to chats")
                Spacer()
            }
            Spacer(minLength: Theme.Space.l)
            media
            VStack(spacing: Theme.Space.xs) {
                Text(call.name).mycelType(Theme.Typo.callName).foregroundStyle(Color.white)
                    .multilineTextAlignment(.center).lineLimit(2)
                status.font(.system(size: 15)).foregroundStyle(call.needsAttention ? Theme.danger : Theme.onBlack2)
            }
            .padding(.top, Theme.Space.xl)
            if let note {
                Text(note).font(Theme.meta).foregroundStyle(Theme.onBlack2).multilineTextAlignment(.center)
                    .fixedSize(horizontal: false, vertical: true).frame(maxWidth: 360).padding(.top, Theme.Space.m)
            }
            Spacer(minLength: Theme.Space.l)
            controls
        }
        .padding(Theme.Space.xl)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Theme.brandGround)
        .environment(\.colorScheme, .dark)
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Call with " + call.name)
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
            } else {
                CallClock(call: call) { activeLabel + " · " + $0 }
            }
        } else if call.state == "ringing" && call.incoming
                    && presence.presence(of: call.peer) == .nearby {
            Text(call.waitingText + " · Nearby")
        } else {
            Text(call.waitingText)
        }
    }

    private var activeLabel: String {
        if call.group { return "\(call.participants.count + 1) people" }
        return call.isVideo ? "Video call" : "Audio call"
    }

    private var note: String? {
        if call.unreachable {
            return "Try again later or leave \(call.firstName) a message. Mycel will send it when there’s a connection."
        }
        switch call.endReason {
        case "micDenied":
            #if os(macOS)
            return "Allow microphone access for Mycel in System Settings to join a call."
            #else
            return "Allow microphone access for Mycel in Settings to join a call."
            #endif
        case "full": return "Try again when someone leaves."
        default: break
        }
        if call.state == "active", let error = call.video.error { return error }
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
                    Image(systemName: "bubble.left.fill").font(.system(size: 18, weight: .semibold))
                        .foregroundStyle(Color.white)
                        .frame(width: MycelTokens.Sizes.callMessageButton, height: MycelTokens.Sizes.callMessageButton)
                        .overlay(Circle().strokeBorder(Theme.onBlackFill, lineWidth: 1))
                    Text("Message").font(.system(size: 13)).foregroundStyle(Theme.onBlack3)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Message")
            .padding(.bottom, Theme.Space.xl)
        }
        // Decline left, accept right, centres 112 apart (DESIGN.md §7.18).
        HStack(alignment: .top, spacing: 48) {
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
                .accessibilityValue(call.muted ? "On" : "Off")
                CallButton(icon: call.video.camera == "on" ? "video.fill" : "video.slash.fill", title: "Video",
                           role: call.video.camera == "on" ? .on : .neutral) {
                    model.control("set_camera", id: call.id, camera: call.video.camera != "on")
                }
                .accessibilityValue(call.video.camera == "on" ? "On" : "Off")
                CallButton(icon: "phone.down.fill", title: "End", role: .danger) {
                    model.control("end_call", id: call.id)
                }
            case "joinable":
                CallButton(icon: "phone.fill", title: "Join", role: .accept) { model.answer(call, video: false) }
                CallButton(icon: "chevron.down", title: "Not now") { stage.minimize(call.id) }
            case "ended":
                endedControls
            default:
                CallButton(icon: "phone.down.fill", title: "End", role: .danger) {
                    model.control("end_call", id: call.id)
                }
            }
        }
    }

    @ViewBuilder private var endedControls: some View {
        let chat = model.chat(for: call)
        if call.unreachable {
            if let chat {
                CallButton(icon: "bubble.left.fill", title: "Send a message", role: .accept) {
                    model.selection = chat.id
                    model.dismissCall(call)
                }
                CallButton(icon: "arrow.clockwise", title: "Try again") { model.callAgain(call) }
            }
            close
        } else if call.endReason == "micDenied" {
            CallButton(icon: "gearshape.fill", title: "Open Settings", role: .accept) { openMicrophoneSettings() }
            close
        } else if call.endReason == "missed" {
            if chat != nil {
                CallButton(icon: "phone.fill", title: "Call back", role: .accept) { model.callAgain(call) }
            }
            close
        } else {
            if chat != nil, call.endReason != "full" {
                CallButton(icon: "arrow.counterclockwise", title: "Call again") { model.callAgain(call) }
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
