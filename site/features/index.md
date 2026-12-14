---
title: Features
headline: What you can do with Mycel
description: See how to start a chat, share files, call a group and send messages when the internet is down. Check which features your version supports.
lede: Swap codes with someone you know and start a chat. You can send messages over the internet, on a shared Wi-Fi network or through other Mycel devices.
note: **Trying the beta?** The [December beta](../#download) runs on Mac, Linux and Android. The screens here also show features in development, including private notes. Use the same release as your contacts and stick to non-sensitive conversations.
---

## Chats

Choose a name and share your code. You can start talking without exchanging phone numbers or creating an account.

::art chats

### Add a contact

Open **New chat → Add someone by code**. Scan their QR code or paste the code they sent you. You can also look for people nearby.

### Keep track of a conversation

Reply to a specific message, react or fix a typo. Search your device’s chat history by word or file name.

### Delete a message

Hide a message on your own device or delete one of yours for everyone. Other devices apply the deletion when they reconnect. Copies saved elsewhere remain.

### Message yourself

This feature is in development. **New chat → Message yourself** opens a private space for lists, links and files. Notes stay with your profile, even when you link another device.

## Group chats

Start a group for a trip, a project or your household. Open the chat details to see who’s in it and who can invite others.

::art group

### Manage the group

Admins can rename the chat, add people and remove members. Each device checks changes against the signed membership list.

### Keep earlier chats separate

Adding a third person to a one-to-one conversation starts a new group. The person joining won’t see your earlier messages.

### Remove a member

Mycel changes the encryption key. Once the remaining devices learn of the change, the former member can no longer read new messages. They keep their earlier copies.

### Leave a group

You keep the messages already on your device. A group with other members must have an admin after you leave.

## Voice notes and calls

Record a thought for later or start a live conversation from the chat. Calls need a working connection for as long as you’re talking.

::art call

### Send a voice note

Record from the message field. A voice note can wait for delivery when the other person is away.

### Choose voice or video

Start a call with one person or a small group. You can answer a video call with your camera off.

### Join a group call

Missed the start? Join from the chat while the call is active. The person who started it can leave while the others keep talking.

### When the connection changes

Mycel looks for another route if Wi-Fi drops. Audio may pause during the switch. On Bluetooth, video pauses to keep voice going.

## Files and photos

Share a photo, a document or a larger file in a chat. Mycel encrypts the file in pieces and checks each piece as it arrives.

::art files

### Resume a download

If the connection drops, Mycel can pick up where it stopped when a device with the file becomes available again.

### Share large files

Files over 16 MiB download when you request them. Mycel can fetch different parts from several devices at once.

### When someone is offline

The message can arrive before the file. Other devices can hold encrypted pieces for the recipient to download later.

### Keep a file private

Files use fresh encryption keys by default. Where a **Public** option is available, choosing it lets others with an identical file recognise that you shared it.

## Nearby {#nearby-without-the-internet}

If your internet goes down but the local network still works, people on that network can keep chatting.

::art nearby

### Shared Wi-Fi

Open Mycel on both devices and allow local network access. Guest networks sometimes prevent devices from finding each other.

### Bluetooth

On supported devices, Bluetooth can carry a text message without a shared network. Photos take longer. Android requires compatible Bluetooth LE hardware and Android 10 or later.

### Several hops

A phone can pass an encrypted message to a laptop over Bluetooth. The laptop can pass it on over Wi-Fi without joining the chat.

### Stay local

Choose **Local only** in network settings and restart Mycel. The app will use local connections for messaging, even when the internet is available.

## Over the internet {#reaching-people-far-away}

When you’re on different networks, Mycel first tries to connect your devices directly over the internet.

::art network

### Finding a contact

Mycel uses a device’s public key to look up where to reach it. By default, devices can publish connection details to a distributed directory and a lookup service run by n0.

### Going through a relay

If a direct connection fails, a public relay or another Mycel device can pass the encrypted traffic between you.

### What relays can see

A relay can see which devices communicate, when and how much data moves. The contents stay encrypted between the participants.

### Combining connections

A nearby device with internet access can help one that has only Bluetooth reach a contact farther away. [How messages travel](../papers/how-a-message-finds-its-way/)

## Offline delivery {#delivery-while-you-re-away}

You can send a message when the other person is offline. Mycel saves it on your device first. Delivery depends on a route opening up.

::art delivery

### Check delivery

**Delivered** means Mycel received confirmation from the recipient’s device. Handing a message to an intermediary doesn’t count. **Read** depends on the recipient’s settings.

### Let another device hold messages

A spare computer configured as a delivery device can hold encrypted chat history for members who are away. An admin chooses the delivery device for a group.

### Help deliver messages for others

In the December beta, you can turn this on under **Settings → Delivery**. In development builds, it’s on by default unless you’ve already opted out. Switching it off clears the messages you’re holding for others.

### When the app is closed

You may need to reopen Mycel to receive messages. Background delivery depends on the build, the phone’s settings and whether a wake service is available.

## Privacy controls

Messages, files and calls are encrypted end to end. For details about what travels with them, read [App privacy](../app-privacy/).

::art privacy

### Choose a display name

The December beta can show your name to nearby devices automatically. Choose a nickname you’re comfortable sharing. In versions with **Show my name to people nearby**, sharing is off by default.

### Review requests

Decide whether to accept a message from someone new. You can decline the request or block the sender. [Blocking and reporting](../support/#safety)

### Check a contact’s identity

Compare the safety code in a one-to-one chat with the other person’s code, in person or over a channel you already trust.

### Control what others see

Turn off read receipts or typing indicators in Settings. You can also choose how much of each message appears in notifications.

## Supported devices {#your-devices-on-every-platform}

Each installation has its own identity and chat history. [Check the downloads](../#download) for supported versions and installation options.

::art devices

### Computers and phones

The native beta is available for Mac, Linux and Android. The iPhone and iPad apps currently require a build from source. Windows users can try the earlier desktop preview.

### Apple Watch

The companion app shows recent chats and sends replies through a paired iPhone. Testing so far has been on the simulator.

### Link existing profiles

Share selected groups and their available history. One-to-one chats stay separate unless both people approve a new shared chat for future messages. [How to link devices](../support/#link-devices)

### Replace a device

Make an encrypted backup and save the recovery key separately. You need both to restore your identity, chat history and included files. [Backup and recovery](../support/#recovery)

## Beta limitations {#not-there-yet}

### Independent security review

Mycel’s cryptography and trust model haven’t had an independent audit. Use the beta for non-sensitive conversations. [Read the security model](../papers/security-model/)

### Reliable delivery on every device

Background delivery and nearby connections vary across platforms. Some radio combinations have only been tested in simulation. Keep both apps open for your first chat.

### Protection on a shared device

There’s no separate Mycel app lock. Downloaded files can remain readable on your device. Use your device’s screen lock and protect your backups.

### Disappearing messages

Messages don’t expire automatically in your chats. Someone else can keep a copy even if you delete the original.
