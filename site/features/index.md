---
title: Features
headline: Everything Mycel does, and what it doesn’t yet
description: What Mycel does today, from chats and calls to delivery while you’re away, and what isn’t there yet.
lede: Mycel sends messages, voice notes, files and calls from one device to another. There is no account to make and no Mycel server in the middle. This page lists what it does today and where each part stands.
note: **Which app this page describes.** These features and screenshots reflect the native apps built from current source. Earlier preview builds on GitHub may have different features and defaults.
---
<!-- sources: see the comments beside each claim; copy from features.md -->

## Chats

Add someone by code or find them nearby. When you send a message to someone, you can check how far it has travelled.

::art chats

### Add people by code or in person

Share your code as a link, as text or as a QR code, or find people on the same Wi‑Fi or close by.
<!-- SCREENS.md §3 New chat; SCREENS.md §2.1 "Your code"; NATIVE_PRODUCTION_ROADMAP.md "What to keep" table, row "Join, choose a name, invite" -->

### Message yourself

Choose **New chat → Message yourself** to keep a shopping list, a link or a file in a private chat. Your notes stay with this profile. Linking another device doesn’t copy them.
<!-- Native profile command self_chat, crates/mycel-node/src/runtime.rs -->

### Reply, react and edit

Answer a particular message, react to it, or correct your own; nobody can edit or delete a message but the person who wrote it.
<!-- NATIVE_PRODUCTION_ROADMAP.md §Implementation update (Android exchanged replies, edits, reactions); RUNTIME_API.md §Sending and delivery ("Only the author can edit or delete") -->

### Delete for you or for everyone

In the preview builds you can hide a message on your own device, or remove one of yours from every device as they sync; copies people saved elsewhere stay.
<!-- USER_GUIDE.md §Delete a message; RUNTIME_API.md §Sending and delivery (delete_message_local) -->

### See where each message is

A message moves from *Waiting to send* to *Sent*, *Delivered* and *Read*, and message info lists each person in a group chat separately. In the preview builds the marks are a clock, one tick and two ticks.
<!-- NATIVE_PRODUCTION_ROADMAP.md §How delivery should feel; RUNTIME_API.md §Sending and delivery (message_delivery_details); USER_GUIDE.md §Send messages (mark table) -->

### Search your history

Search finds words in messages and file names across everything synced to your device, and opens the chat at the result.
<!-- RUNTIME_API.md §Pagination and search; NATIVE_PRODUCTION_ROADMAP.md §Implementation update ("history search") -->

### Drafts that stay

A half-written message is still there after you leave the chat or restart the app.
<!-- NATIVE_PRODUCTION_ROADMAP.md §Implementation update ("composer draft through relaunch", iPhone simulator) -->

## Group chats

A group chat is a list of members that its admins sign. Every device in the group checks that list, so nobody can add themselves or post under someone else’s name.
<!-- ARCHITECTURE.md §L2 Trust; TRUST.md §1 Adversaries defended against -->

::art group

### Admins run the group chat

They add and remove people and rename it; anyone can leave, except the last admin.
<!-- USER_GUIDE.md §Manage a group; RUNTIME_API.md §Groups and membership; SCREENS.md §5 items 3, 4, 6 -->

### Removing someone changes the key

A removed person can’t read what is written once the others have learned of the removal, though they keep what they had already read.
<!-- ARCHITECTURE.md §L2 Trust; TRUST.md §1 Out of scope -->

### One-to-one history stays one-to-one

Adding a third person to a one-to-one chat starts a new group chat, and the earlier messages aren’t shared with them.
<!-- RUNTIME_API.md §Direct conversations ("add_members starts a new group ... history is not shared") -->

### Leave and keep your copy

After you leave, the group chat’s history stays readable on your device and no new messages arrive.
<!-- USER_GUIDE.md §Manage a group; RUNTIME_API.md §Groups and membership -->

### Sized for small groups

Each key change costs about 1.2 kB per member, which is fine up to a few hundred people.
<!-- TRUST.md §10 Scale -->

## Voice notes and calls

Calls go straight from device to device, with no call server, and they keep going when the connection underneath changes.
<!-- ARCHITECTURE.md §Calls -->

::art call

### Voice notes

Record a voice note from the composer and listen back before you send it; in the preview builds a note can run to 5 minutes.
<!-- USER_GUIDE.md §Send messages; NATIVE_PRODUCTION_ROADMAP.md §Implementation update ("native clients expose media, voice notes") -->

### Voice and video calls

Start a call from the chat; the person called can answer with or without video.
<!-- SCREENS.md §5 item 2, §7; USER_GUIDE.md §Start or answer a call -->

### Call one person or a small group

In a group call every device connects to every other, so the person who started the call can leave without ending it, and anyone who missed it can join while it lasts.
<!-- USER_GUIDE.md §Group calls; RUNTIME_API.md §Call rules -->

### Calls that change paths

If the Wi‑Fi drops, a call moves to whatever path is left, with a few seconds of silence while it switches.
<!-- USER_GUIDE.md §Start or answer a call; TESTING.md §Integration tests (call moves after ~5.8 s) -->

### Quality set by the path

Voice runs at up to 32 kbps on a shared network and 12 kbps over Bluetooth; video reaches 720p on a shared network and pauses over Bluetooth while voice carries on.
<!-- USER_GUIDE.md §Call quality on each path -->

### Echo cancellation on Apple devices and Android

The Windows and Linux preview builds have none, so use headphones there.
<!-- USER_GUIDE.md §Echo; PLATFORMS.md §Echo cancellation -->

## Files and photos

Send a file of any size. It travels in sealed pieces, each piece is checked when it arrives, and a download that stops picks up where it left off.
<!-- ARCHITECTURE.md §Attachments; RUNTIME_API.md §How attachments work -->

::art files

### No size limit

A file of up to 16 MiB goes to everyone in the chat at once; a bigger one downloads when the person opens it.
<!-- USER_GUIDE.md §Send files; RUNTIME_API.md §How attachments work -->

### Downloads from several devices at once

A large file comes in parallel from every device in the chat that has it, and keeps going if one of them leaves.
<!-- USER_GUIDE.md §Send files; TESTING.md §Multi-source download -->

### Held for people who are away

If someone can’t be reached, your device also hands the encrypted file to a few willing contacts or nearby devices, which can’t open it, and the person fetches it from them later.
<!-- USER_GUIDE.md §Files for people who are away; TRUST.md §7c When a member cannot be reached -->

### Private by default

Each file is sealed with fresh keys, so nobody outside the chat can tell what it is. In the preview builds you can mark a file *Public* instead, which saves space when many people share it but lets anyone who has the same file tell that you sent it.
<!-- USER_GUIDE.md §Choose private or public for each file; TRUST.md §7c Private and public files -->

### Room left on your disk

A transfer is refused if it would leave less than 1 GiB free.
<!-- USER_GUIDE.md §Send files; TRUST.md §7b Push rules -->

## Nearby, without the internet

Devices that are close together talk directly. None of these paths needs the internet, so Mycel keeps working when the router has lost its connection.
<!-- USER_GUIDE.md §Use Mycel without the internet -->

::art nearby

### On the same Wi‑Fi

Devices on one network find each other within seconds; guest, hotel and office networks often block this.
<!-- USER_GUIDE.md §On the same network; USER_GUIDE.md §A device does not appear in Nearby -->

### Bluetooth

Macs and iPhones reach each other over Bluetooth with Wi‑Fi off, at tens of kilobytes a second: fine for text, slow for photos. Linux has Bluetooth too, not yet tried between real machines.
<!-- USER_GUIDE.md §Connect with no shared network; PLATFORMS.md §Peer-to-peer Wi-Fi, Bluetooth and Wi-Fi Direct -->

### Peer-to-peer Wi‑Fi

Macs, iPhones and iPads can link with Wi‑Fi on and no shared network, the way AirDrop does; this has been tested on emulated links only.
<!-- USER_GUIDE.md §Connect with no shared network; PLATFORMS.md §What works where -->

### A cable

A cable between two computers becomes a path of its own, with no network at all.
<!-- USER_GUIDE.md §Cables and other network interfaces -->

### Through several devices

A message can hop from phone to laptop over Bluetooth, then on to another device over Wi‑Fi. The devices between you pass along encrypted traffic without joining your chat.
<!-- USER_GUIDE.md §The mesh; ARCHITECTURE.md §The mesh -->

### Local only

Choose **Local only** and Mycel never touches the internet: same network, peer-to-peer Wi‑Fi and Bluetooth.
<!-- SCREENS.md §6 item 4 (footnote text); ARCHITECTURE.md §Network modes and outside services -->

## Reaching people far away

Over the internet, Mycel connects two devices directly when the routers allow it, and passes the encrypted traffic through a relay when they don’t.
<!-- USER_GUIDE.md §Over the internet -->

::art network

### Direct when it can be

Two devices first try to reach each other straight through their routers.
<!-- USER_GUIDE.md §Over the internet -->

### Relayed when it can’t

By default the relay is one of n0’s public servers; it passes on encrypted traffic and can’t read it.
<!-- USER_GUIDE.md §Over the internet; ARCHITECTURE.md §Connections and protocols -->

### Devices relay for each other

A device the internet can reach directly can relay for one that can’t, so the public relays aren’t the only way in. This has been tested on one computer, not across real routers.
<!-- USER_GUIDE.md §Over the internet; ARCHITECTURE.md §Status and limitations -->

### Found by key, not by account

Each device publishes a signed note of where it can be reached, in the BitTorrent DHT and on a lookup server run by n0.
<!-- USER_GUIDE.md §Over the internet; ROUTING.md §Reachability records -->

### A phone with only Bluetooth can still be reached

A nearby device that has the internet acts as its gateway, so it can be messaged and called from anywhere.
<!-- USER_GUIDE.md §Gateways; ARCHITECTURE.md §Gateways and global routing -->

### Outside services can be turned off

In the desktop preview builds, n0’s relays, n0’s lookup server and the DHT can each be switched off when Mycel is started from a terminal; the phone apps have no way to set this.
<!-- USER_GUIDE.md §Network settings; CONFIGURATION.md §Phones -->

## Delivery while you’re away

You and the recipient can be online at different times. Other Mycel devices can carry encrypted messages between you, or you can choose an always-on delivery device.
<!-- USER_GUIDE.md §Deliver messages to someone who is offline -->

::art delivery

### Saved first

Mycel saves your message locally first. **No live connection** means the app can’t see the other person right now. You can still send. Other devices can carry the encrypted message. Attached files wait for a connection to a device that has them.
<!-- RUNTIME_API.md §Sending and delivery; USER_GUIDE.md §Deliver messages to someone who is offline -->

### A delivery device

Pick an always-on device, such as a spare computer, to hold encrypted copies of a chat and pass them on; it can’t read them. You choose it by pasting the device’s code. Admins set one per group chat, and you can set one for all your chats.
<!-- SCREENS.md §5 item 4, §6 item 5, §8 ("Default keeper"); RUNTIME_API.md §Native profile, carrier and keeper commands ("A default keeper requires its full signed contact card"); ARCHITECTURE.md §Keepers -->

### Help deliver messages for others

By default, your device can hold encrypted messages for others and pass them along later. It can hold up to 64 MiB in total and 4 MiB per sender for up to 7 days. In the native apps, turn off **Help deliver messages for others** in Settings → Delivery to clear those messages and stop carrying them.
<!-- RUNTIME_API.md §Native profile, carrier and keeper commands ("Carriage starts enabled on personal devices"); CONFIGURATION.md §Do not relay for others; USER_GUIDE.md §Carried messages -->

### Receipts find their way back

When a carried message arrives, the recipient’s signed receipt returns to you, possibly through a different device; a carrier’s word alone never marks a message *Delivered*.
<!-- RUNTIME_API.md §Recipients reached by a carrier -->

### Deliver while Mycel is closed

This opt-in setting uses a wake service to wake a phone when a contact writes. The service never sees messages or chat names, but it does see the phone’s push token, device ID, IP address, which contacts may wake it and when.
<!-- SCREENS.md §6 item 5; TRUST.md §10 Keys at rest -->

## Privacy controls

Each device makes its own identity key. You can chat without an account, phone number or email address. Nearby name sharing is off by default. Share a contact code only with people you want to see your name.
<!-- USER_GUIDE.md §Before you start; ARCHITECTURE.md §L1 Identity; SCREENS.md §1 (helper text) -->

::art privacy

### Encrypted end to end

Messages, voice notes, files and calls are encrypted between the devices in the chat.
<!-- ARCHITECTURE.md §Goals and non-goals; TRUST.md §7, §8 -->

### Message requests

Someone you haven’t added arrives as a request; until you allow replies, your device sends nothing back, not even a read receipt, and their files stay closed.
<!-- USER_GUIDE.md §Answer a message request; RUNTIME_API.md §How message requests work; NATIVE_PRODUCTION_ROADMAP.md "What to keep" table, row "Receive an unknown sender" -->

### Blocking

A blocked person’s invitations are refused before they reach the app.
<!-- USER_GUIDE.md §Answer a message request; SCREENS.md §6 item 3 -->

### Read receipts and typing are yours to share

Each can be turned off in Settings.
<!-- SCREENS.md §6 item 3; RUNTIME_API.md §Sending and delivery ("Explicit read receipts follow the recipient's privacy preference") -->

### Safety codes

Compare a code with someone in a one-to-one chat to check that you have the right person’s key, and mark it checked.
<!-- SCREENS.md §5 item 5; NATIVE_PRODUCTION_ROADMAP.md §Implementation update ("same verification fingerprint") -->

### Choose what alerts show

Notifications show the sender’s name by default. In Settings, you can include the message preview or hide both the name and the message.
<!-- SCREENS.md §6 item 6 footnote; PLATFORMS.md §Notifications -->

## Your devices, on every platform

The native apps share one engine, so a chat works the same way on a Mac, an iPhone, an Android phone or a Linux desktop.
<!-- NATIVE_PRODUCTION_ROADMAP.md §What to keep ("The native bridge already delegates most commands to the shared node") -->

::art devices

### Mac, iPhone and iPad, Android and Linux

Each has a native app; Windows has only the preview build of the earlier app.
<!-- NATIVE_PRODUCTION_ROADMAP.md §Implementation update (Mac, iPhone/iPad, Android, Linux GTK packages); site-copy.md §Every platform -->

### Apple Watch

The Watch shows your recent chats, lets you read them and sends replies through your iPhone; so far it has run on the simulator only.
<!-- NATIVE_PRODUCTION_ROADMAP.md §What works today, row "Watch"; RUNTIME_API.md §Durable companion replies -->

### Linked devices

You can link two devices that already have profiles and chats. Each keeps its own identity, contacts and conversations. You can share groups you manage, including their available history. You can remove a device later.

For a one-to-one conversation, both people can agree to start a new chat with the devices they approve. Earlier messages stay in the original chat. [How to link devices](../support/#link-devices)
<!-- NATIVE_PRODUCTION_ROADMAP.md §Implementation update ("Devices and recovery"); TRUST.md §10 Keys at rest -->

### Encrypted backup

A backup holds your identity, chats and the files you include, locked with a recovery key made fresh for each backup; without that key the file can’t be opened.
<!-- RUNTIME_API.md §Native profile, carrier and keeper commands; TRUST.md §10 Keys at rest -->

### Bring your older profile

**Import older Mycel profile** copies a profile from the earlier app and checks it before switching.
<!-- SCREENS.md §6 item 8; RUNTIME_API.md §Native profile, carrier and keeper commands (import_legacy_profile) -->

### Keys kept by the system

iPhone keeps your key in the Keychain, Android under an Android Keystore key, and Linux can move it into the desktop keyring.
<!-- TRUST.md §10 Keys at rest; SCREENS.md §6 item 8 ("Protect identity in desktop keyring") -->

## Not there yet

### Native apps are in testing

The [download section](../#download) lists available builds. Some features shown here require building the current source.
<!-- NATIVE_PRODUCTION_ROADMAP.md §Implementation update ("Hardware sign-off remains open") -->

### No independent security review

Mycel’s cryptography has had internal reviews only. Don’t use it for anything that must stay secret yet.
<!-- USER_GUIDE.md intro; TRUST.md §10 No external review -->

### Locked phones

In the preview builds a suspended iPhone gets messages only when Mycel is opened again. The native wake service is built, but delivery to a locked phone hasn’t been shown on a real deployment.
<!-- USER_GUIDE.md §Phones in the background; NATIVE_PRODUCTION_ROADMAP.md §Implementation update ("Vendor delivery to a locked handset needs a provisioned deployment") -->

### Android radio support varies

Nearby Bluetooth is optional and requires Android 10 or later with compatible Bluetooth LE hardware. Peer-to-peer Wi‑Fi is unavailable on Android.
<!-- PLATFORMS.md §What works where; USER_GUIDE.md §Connect with no shared network -->

### Some radio links are untested on real hardware

Peer-to-peer Wi‑Fi, and Bluetooth and Wi‑Fi Direct on Linux, have run on emulated links only.
<!-- USER_GUIDE.md §Connect with no shared network; TESTING.md §Between real devices -->

### Everyone in a chat needs the same version while Mycel is in preview

The format on the wire still changes between builds.
<!-- USER_GUIDE.md §Before you start -->

### One identity per device, for now

Linked devices work, but one identity for a person across all their chats is still being built. Without a backup, a lost device can’t be recovered.
<!-- NATIVE_PRODUCTION_ROADMAP.md §Implementation update ("remaining identity work includes a stable person identity"); USER_GUIDE.md §The identity key -->

### Who talks to whom is visible to machines on the way

Devices that relay or carry your messages, and delivery devices, can see which two devices are talking, when, and how much.
<!-- TRUST.md §10 Metadata, §8b What a relay learns, §8c -->

### Files you’ve downloaded are stored decrypted, and there is no app lock

<!-- TRUST.md §10 Keys at rest -->

### No disappearing messages

Messages stay in your chat until you delete them. Someone else may keep their own copy.
<!-- NATIVE_PRODUCTION_ROADMAP.md §Milestones ("Later product scope") -->
