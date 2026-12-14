import Foundation
import Intents

/// Communication intents: the sender's name and photo on alerts, Focus allow-lists, and
/// recent chats in the share sheet's people row (SCREENS.md §10, §16). Nothing is donated
/// while Show in alerts is Nothing.
@MainActor
enum CommunicationIntents {
    static func person(id: String, name: String, image: INImage?, isMe: Bool = false) -> INPerson {
        INPerson(personHandle: INPersonHandle(value: id, type: .unknown), nameComponents: nil, displayName: name,
                 image: image, contactIdentifier: nil, customIdentifier: id, isMe: isMe, suggestionType: .none)
    }

    /// A message someone sent you. Groups name the chat and list everyone else as recipients,
    /// which is what makes the system style it as a group.
    static func incomingMessage(from sender: INPerson, in chat: AlertConversation, body: String?) -> INSendMessageIntent {
        let others = chat.direct ? [] : chat.members.filter { $0.id != sender.customIdentifier }
            .map { person(id: $0.id, name: $0.name, image: nil, isMe: $0.isMe) }
        let intent = INSendMessageIntent(recipients: others.isEmpty ? nil : others, outgoingMessageType: .outgoingMessageText,
                                         content: body, speakableGroupName: chat.direct ? nil : INSpeakableString(spokenPhrase: chat.title),
                                         conversationIdentifier: chat.stableID, serviceName: nil, sender: sender, attachments: nil)
        return intent
    }

    /// Records that you messaged a chat, so it appears in the share sheet and Siri suggestions.
    static func didSend(to conversation: String) async {
        guard AlertDetail.current.showsNames else { return }
        let engine = ChatsModel.shared.engine
        guard let chat: AlertConversation = try? await engine.call("get_conversation", ["id": conversation]),
              !chat.request else { return }
        var recipients: [INPerson] = []
        for member in chat.members where !member.isMe {
            let image = chat.direct ? await image(member.photo, engine: engine) : nil
            recipients.append(person(id: member.id, name: member.name, image: image))
        }
        guard !recipients.isEmpty else { return }
        let intent = INSendMessageIntent(recipients: recipients, outgoingMessageType: .outgoingMessageText, content: nil,
                                         speakableGroupName: chat.direct ? nil : INSpeakableString(spokenPhrase: chat.title),
                                         conversationIdentifier: chat.stableID, serviceName: nil, sender: nil, attachments: nil)
        await donate(intent, incoming: false)
    }

    static func donate(_ intent: INIntent, incoming: Bool) async {
        guard AlertDetail.current.showsNames else { return }
        let interaction = INInteraction(intent: intent, response: nil)
        interaction.direction = incoming ? .incoming : .outgoing
        try? await interaction.donate()
    }

    /// Show in alerts changed to Nothing, or the profile changed: remove every donation.
    static func forgetAll() {
        INInteraction.deleteAll { _ in }
    }

    /// A profile photo for the system, if it's on this device. A photo that isn't yet is
    /// fetched in the background, so the next alert has it.
    static func image(_ photo: AlertConversation.Photo?, engine: Engine) async -> INImage? {
        guard let photo else { return nil }
        guard let path = photo.localPath else {
            Task.detached { let _: String? = try? await engine.call("fetch_attachment", ["blob": photo.blob]) }
            return nil
        }
        guard let data = try? Data(contentsOf: URL(fileURLWithPath: path)), !data.isEmpty else { return nil }
        return INImage(imageData: data)
    }
}
