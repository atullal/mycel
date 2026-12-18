# Using Mycel

Mycel lets you message people without a central account or phone number.
Each profile has its own keys. Devices can communicate directly on a local
network or a radio link such as Bluetooth, over the internet, or through
other Mycel devices.

> **Use non-sensitive conversations for the beta.** Mycel's cryptography
> and trust layer have not had an independent audit.

This guide covers the **0.1.0** and **0.1.1** downloads, newer native
builds and the original Tauri client. Menu names vary by client. The
detailed *Network* panel and *Profile* controls refer to the original
client. For the public beta, see also [Support](https://mycel-chat.com/support/).

## Contents

- [Before you start](#before-you-start)
- [Install](#install)
- [Name your device](#name-your-device)
- [Add a contact](#add-a-contact)
- [Link devices or move a profile](#link-devices-or-move-a-profile)
- [Send messages](#send-messages)
- [Send files](#send-files)
- [Make calls](#make-calls)
- [How devices reach each other](#how-devices-reach-each-other)
- [Reach people through other devices](#reach-people-through-other-devices)
- [Deliver messages to someone who is offline](#deliver-messages-to-someone-who-is-offline)
- [Where data and logs live](#where-data-and-logs-live)
- [Network settings](#network-settings)
- [Troubleshooting](#troubleshooting)
- [For developers](#for-developers)

## Before you start

Use the same release on each device when possible. Support for new message
types and group invitations can vary between releases. Check the release
notes and make an encrypted backup before switching apps. Keep your original
profile until you have verified your contacts and chats in the new app.

In 0.1.0, nearby devices may see your display name. Use a
nickname you are comfortable sharing. Check [app privacy](https://mycel-chat.com/app-privacy/)
before sharing a contact code.

## Install

[Download Mycel](https://mycel-chat.com/#download) and compare your file
with the **SHA-256 checksums** linked below the installers.

| Native beta | Requires | File |
|---|---|---|
| macOS | macOS 14 or later, Apple silicon or Intel | `.dmg` |
| Android | Android 8 or later, arm64 | `.apk` |
| Linux | Ubuntu 24.04, x86-64 | `.deb` |

[Earlier releases](https://github.com/mycel-org/mycel/releases) include
the original Tauri client for Windows and other systems. For releases
with provenance attestations, see [verification instructions](PLATFORMS.md#builds-from-github-actions).
The [native guide](../apps/README.md) covers building from source and
moving an existing profile.

### macOS

Open the disk image, drag Mycel to Applications and open it there.
Some older releases were unsigned. If macOS blocks the app or says the
download is damaged, keep Gatekeeper enabled. Download a fresh copy from
the official site and [report the problem](#report-a-problem) if it persists.

macOS then asks for the following. The settings named here are all in
*System Settings*.

- "Allow Mycel to find devices on local networks?" Choose *Allow*. If you
  missed it, turn Mycel on in *Privacy & Security > Local Network*, then quit
  and reopen Mycel.
- "Do you want the application Mycel to accept incoming network
  connections?" This appears only with the macOS firewall on. Choose
  *Allow*. If you missed it, open *Network > Firewall > Options…* and set
  Mycel to *Allow incoming connections*.
- "Mycel would like to use Bluetooth". Choose *Allow*. The setting is in
  *Privacy & Security > Bluetooth*.
- The microphone and the camera, on your first call. The settings are in
  *Privacy & Security > Microphone* and *Camera*.
- A folder, the first time you attach a file from Desktop, Documents or
  Downloads. Choose *Allow*.

### Windows

Check the release checksums and any available provenance before installing.
If SmartScreen blocks it, [report the warning](#report-a-problem).

Windows Firewall asks the first time Mycel listens for connections. Allow
private networks, which discovery on the local network needs. Video calls
need the camera allowed for desktop apps, in
*Settings > Privacy & security > Camera*.

### Linux

Install the downloaded `.deb` with your package manager. The native GTK
client uses GStreamer for media and zbar for QR codes. Earlier Tauri
releases also offered RPM and AppImage packages.

Bluetooth and Wi-Fi Direct need some set-up first: see
[Bluetooth and Wi-Fi Direct on Linux](#bluetooth-and-wi-fi-direct-on-linux).

### Android

Copy the APK to the phone and open it. Android asks you to allow "Install
unknown apps" for the app you open it from. With a computer attached,
`adb install -r <apk>` does the same.

Grant permissions for features you use, such as notifications, the
microphone for voice messages and the camera for scanning codes. Supported
builds also use Nearby devices permission for Bluetooth. Android may pause
the app in the background.

### iPhone and iPad

There is no public iPhone, iPad or Watch install link yet. The signed
0.1.1 package is for private release checks. Developers building the native
app from source can follow the [Apple instructions](../apps/README.md).

### Notifications

Enable notifications in system settings if you want alerts. Check your
device's lock-screen preview settings. You may need to open Mycel to
receive a message or call.

## Name your device

Choose a nickname. You can change it in Settings. The **0.1.0 beta** can
share your name automatically with people nearby, even before you add them.

In **0.1.1**, nearby name sharing starts off. Sharing an invitation or
starting a chat can still reveal your name. When creating a profile, choose
**Local only** for local connections or **Any network** to allow internet
discovery and relays too. Change the choice in Settings and restart Mycel
when prompted.

## Add a contact

On one device, open **Your code**. On the other, choose **New chat →
Add someone by code**. Scan the QR code or paste the invitation. If an
invitation opens in your browser, copy the code from that page. Confirm
who you are adding and compare safety codes in person or over another
channel you trust. A first message may appear as a [request](#answer-a-message-request).

### Add someone nearby

Nearby discovery depends on the network, available radios and permissions.
A device may appear without a name. If you are unsure which device belongs
to your contact, exchange a code instead.

### Add someone with a contact code

The native app can save a compact code while offline. It needs to connect
once to fetch and verify the contact's encryption key. Keep invitations
private. They can contain a name, public keys and connection addresses.

The original Tauri client's *Profile* panel offers two forms of `mycel:` code.

| | Short code and QR code | Full code |
|---|---|---|
| Where to get it | *Copy*, or show the QR code | *Copy full code* |
| Length | about 150 characters, plus addresses | under 2,000 characters |
| What it holds | the device's key and its signed name | the same, plus the device's encryption key |
| Needed before a conversation can start | the two devices must connect once | nothing |

In the original client, open *Contacts*, paste the code under *Add by
contact code* and choose *Add*.

The short code leaves out the device's encryption key, which is too long to
scan. Your device fetches that key from theirs the first time the two
connect, and keeps trying in the background until it does. Until then the
contact is listed with the note *Waiting to connect once before you can
start a conversation*.

Use the full code when the two devices cannot connect first, for example
when you send your code to someone who will add you while you are offline.

Both forms end with the device's current network addresses, the part after
`@`. So a contact code works on a network that blocks discovery, as long as
the two devices can reach each other's address. If the address changes (a
new network, a new DHCP lease), discovery or a fresh code fixes it.

### Answer a message request

Review the sender before you allow replies. Decline an unwanted request
or block the sender. Check the sender's identity independently before
opening any attachment or link.

## Link devices or move a profile

Keep both profiles, even if you've started conversations on each device.
Open **Settings → Linked devices** on both. Only pair devices you control.
Keep the codes private and check the other device before each approval.

Check the controls on both devices. The version number alone can be
misleading because the public beta and newer test builds both say 0.1.1.

| What you see | What you can share |
| --- | --- |
| Only group selection in the public beta | The groups you select and their available history. Private chats and notes stay separate. |
| **Read and send as me** when creating a link | Past and future chat text and notes, plus permission to send text through the original device. |
| **Share chat history** beside an existing group-only link | The same text access after a new approval on both devices. Keep the existing link and groups. |

**To create a new link**

1. Start on either device. In builds that offer **Read and send as me**,
   turn it on to combine chat text and personal notes on both devices.
   This gives each device permission to send text as you. You can leave
   the groups list empty. Selecting a group adds a separate member.
2. Enter the invitation on the second device and review the access.
3. Enter its response on the first device and approve the same access.
4. Enter the final code on the second device. Codes expire in ten minutes.
   Keep both apps open and connected while they catch up.

**How messages arrive.** A contact who already has one device can keep
using that same chat. The original device passes the text to your other
device and sends its replies. If it's offline, replies wait for it to
reconnect. File names appear with the text. Open the original device for
the files, photos and voice recordings. Copied chats support plain text
up to 4,096 bytes. Calls and reactions require the original chat.

Chats with the same contact key appear together on your devices. If the
contact had separate chats with each profile, those chats remain separate
on their side. Each pair shares its own history. To share another device's
original conversations, link it directly. Unlinking stops future transfers
through the link. It cannot erase copies on another device.

**When the original device needs to stay offline.** Open the one-to-one
chat, then choose **Chat info → Share with my other devices**. Both people
review and approve the devices for a new shared chat. Those devices can
exchange future messages directly, even with both original devices offline.
The old conversation stays separate. The ordinary group controls cannot
add members to this chat. A device you authorize to read your history
can still read your copy of the conversation.

On builds with the device picker, each person can choose up to six of
their linked devices. None start selected. You can send a request without
choosing any if the other person will add a device. At least one of you
must add a device for the new chat.

Check both lists before approving. If two names match, compare the full
device IDs, including the last digits. If your app only shows part of an
ID and you can't tell the devices apart, wait for an update. Sending the
same response again keeps the original choices. To change them, cancel
the pending request and start again.

**To add history sharing to an existing link**, choose **Share chat
history** beside the correct device, then **Create code**. Follow steps
2–4 above. Check that both devices show **Read and send texts**. Keep
both apps open while the messages arrive. If the option is missing,
leave the link in place until both devices have a build that supports it.
Installing updates alone preserves your existing permissions.

If 0.1.0 on Mac
hides a code field, keep your data in place and see
[linking help](https://mycel-chat.com/support/#link-devices).

**To replace a device**, open **Settings → Backup and recovery** and save
an encrypted backup. Store its recovery key separately. Restore with both
on the replacement device. Check your identity, conversations and included
files before retiring the original. If an update unexpectedly asks you to
start over, stop and preserve the existing installation.

**To erase a device you are giving away**, back up first if you may want
the profile again. Then choose **Settings → Erase this profile** on iPhone,
iPad and Mac, or **Settings → Erase this device** on Android, and type the
word it asks for. This removes every Mycel profile on that device,
including earlier restores, with their keys, chats and files. Your
contacts, your other devices and any backups you exported keep their
copies. Revoke the device from your other devices separately. On Linux,
**Move this profile to Trash** keeps the profile in Trash until you empty
it.

## Send messages

Open a chat or choose **New chat**, select a contact and send a message.
On Mac, Return sends and Shift-Return inserts a new line.

In **0.1.1**, choose **New chat → Message yourself** to save notes and
files in this profile. A group-only link keeps your notes private to this
profile. If you approve [history sharing](#link-devices-or-move-a-profile),
both devices show your notes and file names. Open the original device
for the files. An encrypted backup can include them, and a paired Watch
can show recent messages.

To change how your messages look in **0.1.1**, open **Chat info → Chat color**.
Try Petrol, Cranberry, Pine or Periwinkle. **Use default** follows the app
color, currently Petrol. Only your outgoing messages in this chat on this
device change. You can also set a color for **Message yourself**. The Watch
companion uses the default.

**Delivered** means the recipient's device confirmed receipt. A message
may have arrived while confirmation is still on its way back. The original
client uses these marks.

| Mark | Label | Meaning |
|---|---|---|
| Clock | *Saved on this device* | No eligible peer has confirmed a copy yet. |
| One tick | *Sent* | A member or keeper has confirmed a copy. |
| Two ticks | *Delivered to everyone* | All recipients have confirmed delivery. |
| Two ticks, coloured | *Read by everyone* | All recipients have shared a read receipt at least this far. |

Message actions vary by platform. In the original client, try these shortcuts.

- On a computer, hover over a message for its actions or right-click it.
  Pressing ↑ in an empty composer edits your last message.
- On a phone, long-press a message for its actions and swipe it to reply.

The microphone button, shown while the composer is empty, records a voice
note. You can play it back before choosing *Use recording* to attach it. A
voice note can be up to 5 minutes long.

*Search messages*, the magnifier in a conversation's header, searches that
conversation. The search field above the conversation list finds
conversations by the names of the people or the group.

### Manage a group

Open the conversation's details with the people button in its header. An
admin can rename the group, add people and remove them. Anyone can choose
*Leave group*: the history stays on the device, and no new messages arrive.

#### Invite people with a group code

The admin and guest both need **0.1.1**. An existing 0.1.0 member can
stay in the group. As admin, create an invitation in group details and
show it to the people you want to add. The code includes the group title
and your name. Keep Mycel running.

1. The guest opens **New chat**, scans or pastes the group code and checks
   the name, group and reference with the admin.
2. The guest chooses to add the admin and shows the response only to the
   admin. It contains their name, public keys and possibly a connection address.
3. The admin scans or pastes the response, compares the new reference with
   the guest and approves them. Approval includes the group's older messages.
   Messages sync when a route is available.

The invitation ends after ten minutes, twelve approvals, replacement,
revocation or an admin app restart. Revocation stops further approvals.
Remove an approved member separately to end their future access.

### Delete a message

Open a message's actions and choose *Delete*:

- *Delete for me* removes the message from this device's history only. It
  works on any message, and an *Undo* button appears for a few seconds.
- *Delete for everyone* is offered on your own messages. It removes the
  message from the conversation as other devices sync. Copies that people
  saved elsewhere remain.

## Send files

Choose the attachment button, select a file and send. Attachments travel
separately. A message may arrive before the file, which needs a reachable
device holding a copy. The following transfer behaviour and controls
describe the original client.

- A file of up to 16 MiB is sent to every member who can be reached, as soon
  as you send the message.
- A larger file is downloaded when the recipient chooses to download it,
  with a progress bar, from every device in the conversation that has it. An
  interrupted download resumes where it stopped.
- A transfer is refused if it would leave less than 1 GiB of free disk
  space.

A downloaded photo shows in the conversation, and audio and video play in
place. Other files have an *Open* button: it opens the file in its default
app on a computer, in the share sheet on an iPhone or iPad, and in an
"Open with" chooser on Android.

### Choose private or public for each file

Each file you attach shows a *Private* label before you send it. Click the
label to send that file as *Public* instead; click again to switch back. The
choice is made per file.

A **private** file is the default. It is encrypted with keys made fresh
each time, so nobody outside the conversation can tell what it is. Attach
the same file twice and the devices that store it see two unrelated files.

A **public** file is encrypted with keys worked out from the file's own
content, so the same file is the same encrypted data wherever it is sent.
That has two effects:

- It is stored once on each device however many people send it, and is sent
  only to devices that do not have it yet. Other devices keep it for as long
  as it is being asked for, so a file many people share is likely to stay
  available. Nothing guarantees that.
- Anyone who already has the same file can tell that you sent it. They can
  check whether a device holds it and find devices that announced it, and
  someone who knows most of a file can test guesses at the rest.

Send as public only what you would not mind having confirmed as yours.
Leave anything personal private. Section 7c of [TRUST.md](TRUST.md) has the
detail.

### Files for people who are away

When a member cannot be given a file, the sender also hands it to a few
devices willing to hold it: its contacts first, then devices nearby on a
fast link. They hold encrypted data they cannot read, and the member
fetches the file from them later.

Your device does the same for others. By default it sets aside up to 1 GiB
of disk space for other people's files, and lets go of the least requested
when it needs room. Files in your own conversations do not count against
that space. [Network settings](#network-settings) says how to change the
amount or turn it off.

## Make calls

### Start or answer a call

In a conversation's header, the phone button starts a voice call and the
camera button a video call. The other side sees three buttons: *Decline*,
*Accept with video* and *Accept*, which answers with voice only. Either side
can turn its camera on or off during the call. You can be in one call at a
time.

On newer Linux builds, **Message** on an incoming one-to-one call opens
a reply preview. **Send** declines the call and sends the displayed text.
**Cancel** leaves the call ringing. On earlier Linux builds, including the
public beta, **Message** can send a reply immediately.

While a call is on, the call bar shows its duration, the path in use, the
voice bitrate, a level meter for each side, and buttons for the camera,
*Mute* and *Hang up*.

Mycel can switch paths during a call. A network change can interrupt or
end the call if no usable path remains.

### Call quality on each path

The path sets the best quality a call can have. Mycel lowers the quality
further when a path loses packets or slows down.

| Path | Voice, up to | Video, up to |
|---|---|---|
| Same network, or a cable | 32 kbps | 720p |
| Peer-to-peer Wi-Fi | 32 kbps | 480p |
| Internet relay | 24 kbps | 720p |
| Mesh | 24 kbps | none |
| Bluetooth | 12 kbps | none |

Video starts small and sharpens within seconds. Over Bluetooth or the mesh,
video pauses on both sides ("Video paused: slow connection") while the voice
carries on, and comes back by itself on a faster path.

### Group calls

In a group, the phone button rings everyone. Up to 8 people can be in a
call. Each device connects to every other one directly, so whoever started
the call can leave without ending it. Someone who declined or missed the
call can choose *Join call* for as long as it lasts.

### When a call does not connect

- If both sides call at the same moment, the two calls become one.
- A device that cannot be reached gives "can't be reached right now" after a
  few seconds.
- An unanswered call ends with *No answer* on the caller's side after 45
  seconds, and shows *Missed call* on the other side.

### Echo

macOS, iPhone and iPad use Apple's voice processing, and Android uses its
echo canceller, so speakers are fine on those. Windows and Linux have no
echo cancellation: use headphones, or the other side hears itself.

The call bar shows *Use headphones to avoid echo* whenever the device in use
has no echo cancellation. On an Apple device, that means voice processing
could not start.

## How devices reach each other

A **path** is one way for two devices to exchange data: the network they
share, a direct radio link, the internet, or other Mycel devices in between.
Mycel can switch paths as conditions change. If no live route exists,
a message can [wait for a later encounter](#carried-messages). Calls need
a live route.

### See which paths are in use

Open *Network* in the original client to inspect these details.

- a map of the people you know, and counts of those *Connected* and
  *Nearby*;
- *Connections*, where you choose between *All paths* and *Local only*;
- *Paths*, one row per path, saying whether it works and how many devices it
  reaches, or why it does not work (for example "Bluetooth is off");
- *Relaying*, what this device does for others over the internet and which
  devices do the same for it;
- *Talking to*, each person and the path that reaches them now;
- *Listening on*, this device's own addresses.

The paths are named as follows.

| Path | What it is |
|---|---|
| *Same network* | Wi-Fi, Ethernet or a cable between the devices |
| *Peer-to-peer Wi-Fi* | Device to device, as AirDrop does it: Wi-Fi on, but no network |
| *Bluetooth* | Slow, but works with Wi-Fi off |
| *Internet relay* | Through an encrypted relay, for devices on different networks |
| *Cable*, *Wi-Fi Direct*, *UWB*, *Thread / 802.15.4*, *Other link* | Another network interface on the device |
| *Mesh* | Through other nearby Mycel devices, hop by hop |

### On the same network

Devices on one network announce themselves to each other and show up in
*Nearby* within seconds. This needs no internet, only a network that lets
its devices talk to each other; guest and office networks often do not.

### Over the internet

In *All paths* mode, the default, a device also uses the internet.

To be found, each device publishes a signed record saying where it can be
reached. The record goes into the BitTorrent DHT, a public directory that
nobody owns, and onto a DNS server run by n0, the developers of the Iroh
networking library that Mycel is built on. A device that has your contact
code looks the record up by your device's key.

To connect, two devices first try to reach each other directly through
their routers. When the routers do not allow that, the connection goes
through a relay. By default the relay is one of n0's public relay servers.
Devices also relay for each other: one that the internet can reach directly
relays for devices that cannot be reached, when they ask it to, and devices
turn to such a relay when no relay server is connected.

A relay passes on encrypted traffic and cannot read it. What it can still
observe is set out in sections 8b and 8c of [TRUST.md](TRUST.md). n0's relay
servers, n0's DNS server, the DHT and relaying for others can each be
switched off: see [Network settings](#network-settings).

The *Relaying* card in the Network panel says which of these applies to your
device:

- It relays for others: "This device can be reached from the internet, so it
  relays for devices that can't", or the number of devices it is relaying
  for. While it relays, its internet address is public to anyone who has its
  contact code.
- Others relay for it: "The internet can't reach this device directly",
  followed by the devices that pass connections on to it.
- It is on mobile data: "not carrying anyone else's traffic". Such a device
  is neither a relay nor a gateway.

Relaying among devices, and running without n0's servers, have been tested
between processes on one computer, not across real routers.

### Use Mycel without the internet

Local routes work on a network whose uplink is down if devices can reach
each other. Choose **Local only** in native Settings or under *Connections*
in the original client's *Network* panel. Restart Mycel when prompted.

To check that it works with no internet, keep the devices on one local
network and cut the uplink. Unplug the router's internet cable, use a phone
hotspot with mobile data off, or connect two computers with a cable: they
get link-local addresses, and discovery works across the cable. A website
should then fail to load on both devices.

### Connect with no shared network

Macs, iPhones and iPads support peer-to-peer Wi-Fi and Bluetooth. Linux
and supported Android builds also have Bluetooth links. Availability
depends on the hardware, permissions and whether the app can keep running.

Bluetooth has run between a real iPhone and Macs, for far less time than on
emulated links. **Peer-to-peer Wi-Fi, and Bluetooth and Wi-Fi Direct on
Linux, have been tested only on emulated links, not between real devices.**
Trying them on real devices is the most useful testing there is.

To try it, watch the *Talking to* list in the Network panel while you change
the radios:

1. Leave the Wi-Fi network but keep Wi-Fi on: disconnect from or forget the
   network, and unplug Ethernet. Within a few seconds Mycel should switch to
   *Peer-to-peer Wi-Fi*, the Apple radio link that AirDrop uses, at Wi-Fi
   speed. Its range is roughly a room or two.
2. Turn Wi-Fi off and keep Bluetooth on. Mycel falls back to *Bluetooth*. It
   carries tens of kilobytes a second: fine for text, slow for photos and
   impractical for large files. It reaches across a room.
3. Turn Wi-Fi back on or rejoin the network. Mycel moves back to the faster
   path by itself.

A transfer or call can move to another usable path. Switching may take
several seconds.

If a path does not come up, its row in the *Paths* list says why: for
example "Bluetooth is off", or a permission to allow.

### Cables and other network interfaces

On macOS, iPhone, iPad, Android and Linux, Mycel uses every network
interface the device has. Each becomes its own path, named in the *Paths*
list by what it is, such as "Cable bridge0" or "Wi-Fi Direct p2p-wlan0-0".
A faster path wins and slower ones stay as backups.

A Thunderbolt or USB-C cable between two Macs is one example. The bridge
interface gets a link-local address and becomes a *Cable* path, with no
network at all.

Interfaces need no special permission. An interface with IPv6 switched off
cannot be used.

Macs have no UWB radio. On Linux, a UWB radio carries data only if its
driver presents it through the kernel's IEEE 802.15.4 stack as a 6LoWPAN
interface (`ip link add link wpan0 name lowpan0 type lowpan`). Most UWB
chips only measure distance.

### Bluetooth and Wi-Fi Direct on Linux

Bluetooth on Linux goes through BlueZ, and links with Macs too.
`bluetoothd` must be running and your user must be allowed to advertise. On
distributions whose BlueZ D-Bus policy uses the `bluetooth` group, add
yourself to it and log in again:

```sh
sudo usermod -aG bluetooth $USER
```

No pairing is needed.

Wi-Fi Direct is off by default, because it takes over the peer-to-peer side
of the Wi-Fi radio. Start Mycel with `MYCEL_WIFI_DIRECT=1` to turn it on. It
needs:

- wpa_supplicant running with its D-Bus interface (`-u`);
- a Wi-Fi driver that supports P2P;
- permission to use wpa_supplicant's D-Bus interface: root, or the `netdev`
  group on Debian and Ubuntu.

Mycel devices then find each other and form a group with no prompt, and the
group's `p2p-*` interface shows up as a path. NetworkManager may also try to
manage that interface.

## Reach people through other devices

Participating devices can forward encrypted traffic without reading your
messages. They can see identifiers, approximate sizes and timing.
[Routing](ROUTING.md) explains how devices choose routes. Sections 8b
and 8c of [TRUST.md](TRUST.md) cover metadata exposure.

### The mesh

Two devices out of each other's range can reach each other through a third
Mycel device between them, even one that is in none of their conversations.
This is the **mesh**.

A direct path always wins, so with two devices the mesh never shows. With
three devices, where A and C are out of range of each other and B is in
range of both, the Network panel on A shows C as "via Mesh (via B, 2 hops)".

### Gateways

A nearby device that relays traffic over the internet can act as a
**gateway**. A device with only a local link may reach a distant contact
through that gateway while it remains connected.

### Carried messages

**No live connection** means Mycel currently has no live route to that
person. You can still send. Participating devices can carry an encrypted
message across several hops, even if each hop becomes available at a
different time. Delivery requires confirmation from the recipient's device.
That confirmation may take a separate route back.

In **0.1.0**, carrying messages is opt-in under **Settings → Delivery**.
In **0.1.1**, **Help deliver messages for others** starts on when storage
is available. Mycel respects saved choices. Switch it off to clear
held messages. **Forward live traffic** and the cache for other people's
encrypted files are separate. Set the cache limit to zero to clear it.
These choices do not change nearby name sharing or delete your chats.

On Android **0.1.1**, start a 15-minute nearby session while Mycel
is open to keep Bluetooth available after leaving the app. Use **Stop** on
the notification to end it early. This is optional and can use extra power.
System restrictions, permissions and distance affect whether peers connect.

A device that carries bundles holds at most 64 MiB for others and 4 MiB for
any one sender, for up to 7 days. On current builds it learns who a bundle is
from and for, when it moves, and its size bucket, never which conversation it
belongs to or what is in it.

## Deliver messages to someone who is offline

With just two devices, a message waits on the sender until they can
connect. A carrier can bridge separate encounters. A **keeper** can also
store encrypted conversation data for members to retrieve while the
sender is offline. Delivery depends on copies remaining available until
the recipient can reach one.

### Run a keeper

A **keeper** is an always-on device that stores encrypted copies of a
conversation and passes them to its members. It cannot read them.

A keeper runs from the command line, on any computer with Rust and this
repository:

```sh
cargo build --release -p mycel-cli
./target/release/mycel keeper --data ~/.mycel-keeper --name "Keeper" --net lan
```

`--net lan` keeps the keeper on local paths. Leave it out for a keeper that
people reach over the internet too.

The keeper prints its short contact code. To use it:

1. Add the keeper as a contact, from a device that can reach it.
2. Open the conversation's details and find *Keepers*.
3. Choose *Add a keeper*, pick the keeper and choose *Add keeper*.

Only an admin can add a keeper. Once the keeper has a copy, the recipient
can fetch messages from it while the sender is offline.

### Phones in the background

Phone operating systems can suspend Mycel. Open the app on both devices
to resume syncing. Some builds can use a configured [wake service](../services/wake/README.md)
to request a background sync. The standard Android build omits Firebase.
A wake request does not guarantee delivery.

## Where data and logs live

Use **Backup and recovery** to move a native profile. These data paths and
debug instructions refer to the original Tauri client.

| Platform | Data folder |
|---|---|
| macOS | `~/Library/Application Support/dev.mycel.host/` |
| Windows | `%APPDATA%\dev.mycel.host\` |
| Linux | `~/.local/share/dev.mycel.host/` |
| iPhone, iPad | inside the app's container |
| Android | the app's private data folder |

On a phone, a development build lets you read the folder: through Xcode's
*Devices and Simulators* window on an iPhone or iPad, and with
`adb shell run-as dev.mycel.host ls` on an Android debug build.

The folder holds:

| Name | Contents |
|---|---|
| `identity.key` | The device's identity key |
| `mycel.redb` | Messages, contacts and settings |
| `files/` | Attachments you have downloaded, decrypted |
| `blobs/` | Encrypted file data, yours and what the device holds for others |
| `mycel.log`, `mycel.log.1` | The log of this run and of the one before |

### The identity key

The device key identifies this installation. Some desktop profiles keep
it in `identity.key`. Native mobile apps use platform key storage. Anyone
with the seed can act as that device. Keep your encrypted backup separate
from its recovery key. Mycel cannot replace a lost key.

See [Link devices or move a profile](#link-devices-or-move-a-profile) before
changing phones or computers.

### Logs

The original client can write `mycel.log` and `mycel.log.1` in the data
folder or log to the terminal. Logs can contain device names, keys and
network addresses. Keep them private.

### Reset to a new profile

Starting a new profile creates a different identity. Deleting an app or
data folder can destroy the only copy of your chats. Preserve a verified
backup and its recovery key first. Never remove individual key files or
reset a profile to fix an update or linking problem.

## Network settings

A few settings change which outside services a device uses and what it does
for others. They are environment variables, read when Mycel starts, so they
apply to the desktop apps started from a terminal and to the `mycel` command.
The phone apps have no way to set them.

| Variable | Effect |
|---|---|
| `MYCEL_RELAYS=none` | Use no relay server. The default is `n0`; a comma-separated list of URLs names your own servers. |
| `MYCEL_N0_DNS=0` | Do not publish or look up records on n0's DNS server. |
| `MYCEL_DHT=0` | Do not use the BitTorrent DHT. |
| `MYCEL_INTERNET_RELAY=0` | Do not relay over the internet for other devices. |
| `MYCEL_MESH_RELAY=0` | Use the mesh, but forward no live traffic for other devices. Messages waiting for someone who is offline are still carried. |
| `MYCEL_FILE_CACHE_MB=<n>` | Disk space, in MiB, for holding other people's files. The default is 1024; `0` holds none. |

To run the original desktop client without n0's relays or DNS, build
`mycel-host` and start it from the repository root.

```sh
MYCEL_RELAYS=none MYCEL_N0_DNS=0 ./target/debug/mycel-host
```

Without a relay server, a device is reached directly if the internet can
dial in to it, and otherwise through devices that relay for it. With both
`MYCEL_N0_DNS=0` and `MYCEL_DHT=0`, devices find each other only nearby and
through contact codes.

[CONFIGURATION.md](CONFIGURATION.md) lists every setting.

## Troubleshooting

### A device does not appear in Nearby

- For local Wi-Fi discovery, check that the devices are on the same
  network and can communicate with each other.
- Guest, hotel, office and campus networks often isolate devices from each
  other and block discovery. Use a home network, a phone hotspot or a direct
  cable.
- Check the Local Network permission (macOS, iPhone, iPad) and the firewall
  (macOS, Windows, third-party firewalls). "Block all incoming connections"
  can interfere with discovery.
- Check whether a VPN is restricting access to the local network.
- Wait 10 to 20 seconds: announcements are periodic. Reopening Mycel on both
  sides sends fresh ones.
- Check the release notes for compatibility. Try exchanging contact
  codes if discovery is blocked. A code can help find a device but cannot
  bypass a network that prevents the devices from communicating.

### A contact stays on "Waiting to connect once"

The contact was added from a short code or QR code, and your device has not
reached theirs yet to fetch its encryption key. Starting a conversation with
them fails until it has.

Mycel retries when a route becomes available. If the two devices cannot be online together, ask for the full code
(*Copy full code*) and add that.

### A contact code is not accepted

Copy the whole invitation again. Check that you used the right kind of
code for adding a contact, joining a group or linking devices. Older
versions may not recognise newer code formats.

### Messages stay on the clock or on one tick

Open Mycel on both devices. Check local network permissions and, if you
are apart, whether either device is set to **Local only**. The message or
its confirmation may still be travelling through another device. See
[Carried messages](#carried-messages).

### Peer-to-peer Wi-Fi or Bluetooth does not connect

Look at the path's row in the *Paths* list of the Network panel first: it
names a radio that is off or a permission that is missing.

If the row looks right and two devices still do not link, collect the link
logs described under [Turn on link logs](#turn-on-link-logs) and
[report the problem](#report-a-problem).

### macOS says Mycel is damaged and can't be opened

Discard the download and check the [macOS installation steps](#macos).
If the warning returns, [report it](#report-a-problem) with the release
version and the macOS version. Leave the quarantine protections in place.

### Mycel says another copy is using the data folder

Only one copy of Mycel can use a data folder at a time. Quit the other copy.
To run two on purpose, see
[Run several copies on one computer](#run-several-copies-on-one-computer).

### Report a problem

Include the platform, version, installation method, steps and expected
result. Leave out private chats, codes, keys, addresses and raw logs.
Use [support](https://mycel-chat.com/support/) for help. Report security
issues privately following [SECURITY.md](../SECURITY.md).

## For developers

This section is for people working on Mycel or testing it from a terminal.
[CONFIGURATION.md](CONFIGURATION.md) lists every environment variable.

### Run several copies on one computer

For the original Tauri host, build `mycel-host` from the repository root
and give each copy its own empty data folder.

```sh
cargo build -p mycel-host
APP=./target/debug/mycel-host
DATA=$(mktemp -d) || exit 1
MYCEL_DATA_DIR="$DATA/a" MYCEL_NAME="Laptop A" MYCEL_NET=lan "$APP" &
MYCEL_DATA_DIR="$DATA/b" MYCEL_NAME="Laptop B" MYCEL_NET=lan "$APP" &
```

`MYCEL_DATA_DIR` sets the data folder. `MYCEL_NAME` sets the display name,
replacing the saved one on every launch. `MYCEL_NET` is `internet` (every
path, the default), `lan` (local paths only) or `local` (this computer
only), and overrides the choice made in the Network panel.

### Turn on link logs

`MYCEL_BLE_LOG=1` logs what the Bluetooth link does, and `2` logs every
state change. `MYCEL_AWDL_DEBUG=1` logs the peer-to-peer Wi-Fi link. On a
Mac:

```sh
MYCEL_AWDL_DEBUG=1 MYCEL_BLE_LOG=2 ./target/debug/mycel-host
```

On the original iPhone and iPad client, a `link-diagnostics` file containing
`1` or `2` in the data folder enables the Bluetooth log.

### Run a device from the terminal

The `mycel` command, built with `cargo build -p mycel-cli`, can be a full
device without the app:

```sh
./target/debug/mycel serve --data ~/.mycel-cli --name "Terminal" --net lan
```

Open <http://127.0.0.1:7777> for the original web interface (build it first
with `npm ci && npm run build`), or script the device with
`mycel call <command> '<json>'` ([RUNTIME_API.md](RUNTIME_API.md)).
`mycel id` prints a device's short and full contact codes.
