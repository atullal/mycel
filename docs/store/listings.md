# Mycel store copy

English (US) working copy for the native clients. Use the blocks as separate fields. Reserve the beta instructions for tester channels. Publish the production copy only after the integrated build passes review. The public 0.1.1 downloads support group-only links. The descriptions below assume the newer native build with optional history sharing. Check these controls on the exact store build before using the copy.

## Apple App Store

Use **Mycel Chat** for the App Store name: another developer already holds “Mycel”. The name under the icon stays Mycel. Suggested primary category is Social Networking. The iPhone and iPad use the same listing. Keep the Watch companion in that listing if it passes paired testing.

### Subtitle

Chat nearby and online

### Promotional text

Planning a trip together? Start a group chat at home, then keep sharing messages and files with people nearby when internet access drops.

### Keywords

messenger,group,local,network,encrypted,voice,files,photos,contacts,backup,offline

### Description

Exchange a contact code and start a conversation. Mycel connects your devices over the internet, a local network or Bluetooth. You can chat without giving anyone your phone number.

Make plans together

Start a private chat or invite people to a group with a QR code. Review each reply before you let someone join. Send a photo, a voice message or a file. Check whether a message has reached the other device.

Stay in touch nearby

Nearby devices can keep talking with no internet connection, over a local network or Bluetooth. Choose Local only to keep Mycel off internet routes. Messages can travel through other Mycel devices, even when you and your contact are never online at the same time. Delivery depends on a route becoming available.

Choose who can reach you

Review new requests, block a sender or compare safety codes with someone you know. Messages are encrypted end to end. Other devices can help deliver sealed messages. They can see sender and recipient identifiers, timing and approximate sizes. You can switch off this default in Settings under Delivery.

Save a note or link a device

Save reminders and files in Message yourself. Link devices you own to share selected groups. If you approve history sharing on both devices, you can also read chat text and notes on either one. Replies in copied chats go through the original device when it reconnects. Files stay on the original device.

Keep your history

Your chats live on your devices. Before changing phones, make an encrypted backup and keep the recovery key somewhere separate. Mycel cannot replace a lost key.

Mycel is open source. Delivery depends on device availability and network conditions. You may need to reopen the app to receive messages.

### Watch paragraph after device verification

Read recent conversations and reply from your Apple Watch. Replies can wait for the paired iPhone to reconnect.

### Mac adaptation

Keep the sections above “Keep your history”. Replace the paragraph under “Keep your history” with the following text.

Your chats live on your Mac. Make an encrypted backup before moving to another computer. Keep the recovery key separate from the backup. Mycel cannot replace a lost key.

Use the direct Mac beta channel for now. Mac App Store submission still depends on sandbox, storage migration and entitlement testing.

## Google Play

Use **Mycel** for the title. Suggested category is Communication. Use the actual release configuration for the Play questionnaire and support contact.

### Short description

Send encrypted messages and files over the internet, local networks or Bluetooth

### Full description

Start a group chat for a weekend trip. Share the route, send a voice message and pass around photos. If the cabin loses internet access, devices that can still reach each other over its Wi-Fi or Bluetooth can keep chatting.

Get started with a code

Choose a name, then scan a contact’s QR code or paste their invitation. Mycel works without a phone number or a central account. Review requests before you accept them, and block unwanted contacts.

Invite a group

Show one invitation code to the group, then review each reply. You can cancel the invitation at any time. Only approve people you trust with the group’s available message history.

See what arrived

Follow each message from sending to delivery. Other Mycel devices can pass a message along across several hops or hold it until a route opens. You may need to reopen the app.

Control how you connect

Choose Local only during setup or use the internet to reach people farther away. Start a 15-minute nearby session to keep Bluetooth discovery running while you use another app. You can stop it from the notification. Helping deliver messages for others is on by default. To turn it off, open Settings and look under Delivery.

Save notes and link devices

Save reminders and files in Message yourself. Link devices you own to share selected groups. If you approve history sharing on both devices, you can also read chat text and notes on either one. Replies in copied chats go through the original device when it reconnects. Files stay on the original device.

Look after your conversations

Messages are encrypted end to end. Compare safety codes with a contact through a channel you already trust. Network services and devices that help with delivery can observe connection details, including sender and recipient identifiers, timing and approximate message sizes.

Save an encrypted backup before changing devices. Keep your recovery key separate from the backup. If you lose the key, Mycel cannot recover it for you.

Mycel is open source.

## TestFlight, Google Play internal testing and direct beta

### Beta description

Try Mycel with someone you know. Exchange a contact code, send a message and try a group chat. The devices can connect over Wi-Fi, Bluetooth or the internet. This beta has not had an independent security audit. Use made-up names and non-sensitive test conversations.

### What to test

1. For this test, install the candidate on two devices. Choose how to connect, enter different names, exchange a contact code and approve the request.
2. Send a short message and reply from the other device. Try a photo and a voice message.
3. On a shared network that allows devices to communicate, try Local only. Disconnect one device, send another message and reconnect. Check for a single copy and an accurate delivery status.
4. Restart both apps. Check that the conversation is still there. If an upgrade asks you to create a new identity, stop and preserve the original installation.
5. Save different test notes in New chat → Message yourself on each device. Create a group-only link with a test group you manage. Check that group history arrives and earlier private chats and notes stay separate.
   - Choose Share chat history on that link. Cancel once and verify the group still works. Start again and approve on both devices. Look for one copy of each note and the earlier chat text on each device.
   - Send a text from a copied chat while the original device is offline. Restart both devices and reconnect. Check that the recipient gets one reply in the original conversation. Verify that a file label in a copied chat does not expose the file.
6. Check that Help deliver messages for others starts on. Switch it off and restart. Confirm your choice is remembered.
7. Create a group invitation. Review its reference on both devices and approve the reply. Check that the new member can send and receive messages.
8. Report the build, operating system, steps and expected result. Leave out chat contents, invitation codes, keys, addresses and backups. Use private vulnerability reporting for security issues.

### Reviewer notes

Mycel creates a local identity. No central login or test password is needed. Install on two supported devices with network access. Choose the same network mode, enter separate display names and add a contact using the code from the second device. Approve the request and send a reply. Local discovery can require platform permissions. The code-entry path avoids camera access. Notification delivery while the app is closed depends on the build and device state.

Before submission, rehearse this path with the actual review build. Supply a second accessible installation path or a staffed review peer and a short demonstration if the reviewer cannot use two devices. Keep live invitation codes and reviewer contact details in the private console.

## Linux and alternative channels

**AppStream and GNOME Software** use the [packaged metadata](../../apps/linux/com.atullal.mycel.nativeapp.metainfo.xml). Keep the release history tied to public builds. For a future Flathub submission, review the reverse-DNS ID and prove domain ownership before changing any existing D-Bus or desktop identifier.

**Direct Linux beta and package summaries**

Mycel is an open-source messenger that works with or without the internet. Exchange a contact code, start a group chat and share files or voice messages. Your chats stay on your devices. Make an encrypted backup before switching computers. This beta is for non-sensitive conversations.

**Alternative Android catalogs** can reuse the Play text after confirming compatibility, signing and distribution terms for each catalog. Keep the standard build free of proprietary notification dependencies. Check the source build and bundled dependencies separately before proposing F-Droid. Avoid listing an untested Windows client as equivalent to the native beta.

## Submission checklist

- Confirm publisher name, category, rights, age ratings, encryption and export questions, territories and current screenshots. Keep device limits in the supported-device settings.
- Recheck the live [marketing page](https://mycel-chat.com/), [support](https://mycel-chat.com/support/), [app privacy](https://mycel-chat.com/app-privacy/) and [terms](https://mycel-chat.com/terms/) on the public domain. Verify the private reporting route and monitored store email before submission.
- Check [Apple’s listing fields](https://developer.apple.com/help/app-store-connect/reference/app-information/platform-version-information/) and [Google’s listing fields](https://support.google.com/googleplay/android-developer/answer/9859152?hl=en) against the final localization. The Apple keywords must fit 100 UTF-8 bytes. Test the optional Watch paragraph only on the paired release.
- Avoid guarantees of anonymity, universal offline delivery or always-on notifications. Omit claims about an independent audit, phone background delivery or profile photos on older clients.
