# Mycel screens: one structure, one set of words

`DESIGN.md` defines the elements. This file defines the screens and flows
built from them, so the iPhone, iPad, Mac, Android and Linux apps say the
same things in the same order. Where a platform lacks a feature, it leaves
the row out; it never renames it. Platform chrome may differ as
`DESIGN.md` §8 allows (sheet or inspector, back or Done).

Revised 14 December 2026. Precedence: `tokens.json`, then `DESIGN.md`,
then this file, then Paper. If this file and Paper disagree, Paper gets
fixed.

**Strings are exact.** They are written here in sentence case. On Apple,
menu items, alert titles and buttons take title case ("Turn On", "Open
Settings", "Delete Chat…"); content (row labels, body text, footnotes,
notices) stays as written. Android and Linux use the strings as written.
Apostrophes are typographic (’). British spelling, no exclamation marks.
Never "conversation", "friends" or "account" in user-visible text: people
are "people" or "contacts", and what lives on a device is your "profile".
Possessives say "your"; toggles about what others see of you speak as you
("Show when I’m typing", "Show my name to people nearby").

**The system settings app** is "Settings" on iPhone and iPad, "System
Settings" on Mac, "settings" on Android (button: "Open settings") and
"Settings" on GNOME.

## 0. Grounds in the light theme (decided 2026-12-11)

Every screen's ground is white in the light theme, on every platform and on
the website. Grey is only for things on the ground. Values and contrast:
`DESIGN.md` §2, "Light grounds". The dark theme and the black screens are
unchanged.

| Screen | Ground | What is grey |
| --- | --- | --- |
| Launch screen | white `surface` (dark: `bg`), no mark | nothing |
| Chats (phone), sidebar (wider windows) | white `surface` | search field (grey 2); pressed row (grey 1) |
| Desktop and iPad window | sidebar, chat and inspector all white, 1 px `line-soft` between them | nothing by default |
| Chat | white `bg` | others' bubbles in one-to-one chats (grey 2); composer field and request banner (grey 1); others' reaction chips (grey 1 with a `line-soft` ring). Group chats keep the sender tints |
| Settings, chat info, sub-pages | white `bg` | list groups (`fill`, grey 1); pressed row in a group (grey 2) |
| Sheets (New chat, edit name, You menu on phones) | white `raised` over the scrim | search field, groups as above |
| Desktop popovers and menus Mycel draws | white `raised`, `shadow-pop` with its 1 px ring | none |
| Onboarding, calls, photo viewer, photo crop | black `#000` in both themes | none |

Apple does not use `insetGrouped` lists on `systemGroupedBackground`, nor
the Mac sidebar material. Android does not use a Material surface tint.
Linux replaces libadwaita's window and sidebar grey with white. The
website uses the same tokens from `design/tokens.css`.

## 1. Launch and onboarding

### 1.1 Launch

The launch screen matches the first screen: white in light, `bg` in dark,
with no mark, on iPhone, iPad and Android (decided 14 December 2026). On
Android the splash icon is transparent and the window background is the
same ground. Mac and Linux open the window directly. If Chats isn't ready
400 ms after launch, the 40 loader shows centred on the ground.

### 1.2 Onboarding (black, `#000`)

First run only. Four steps, each centred on black, one primary button at
the foot of the column. Black screens look the same in light and dark
themes, so they always use the light theme's `accent` (and
`on-black-accept` / `on-black-danger`), never the dark ones. The one
exception is error text, which uses the dark theme's `danger` in both
themes, because the light one is too dark to read on black (3.2 : 1).

Nothing is advertised to anyone nearby until step 1 is saved.

**Step 1: your name.**

- Lockup on black, mark height 96 (bare mark + white "Mycel").
- Headline (display role): **Messages that go from device to device**
- Body (body role, `on-black-2`): **No accounts. Your chats live on your
  devices and travel nearby or over the internet.**
- Name field, empty (no prefilled name, never a device name), placeholder
  **Your name**, accessibility label **Your name**. Name content type,
  words capitalised, at most 64 characters.
- Helper under the field (meta, `on-black-2`): **Only people you add see
  this name. You can change it later.**
- Button **Continue** (accent, full width of the column). It stays
  enabled; an empty name shows the error **Enter your name**.
- Under it, a quiet button with a white label: **Restore from a backup**.
  It opens the restore flow (§13) before any profile exists. After a
  restore, steps 1 and 2 are skipped, because the backup carries your name
  and photo.
- Phones: the field does not take focus on arrival; the keyboard opens
  when the person taps it.

**Step 2: a photo (optional).**

- Your avatar at 96: your initials on your tint, from the name you typed.
- Headline: **Add a photo**
- Body (`on-black-2`): **Your photo is shared with your chats, encrypted.
  People nearby never see it.**
- Phones: **Choose photo** (primary) and **Take photo** (secondary).
  Mac and Linux: **Choose file** (primary); an image can also be dropped
  onto the avatar.
- **Skip** (quiet, white label). Once a photo is chosen and cropped (§9),
  the primary button becomes **Continue** and Skip goes away.

**Step 3: find people near you.**

- Headline: **Find people near you**
- Body (`on-black-2`): **Mycel looks for your contacts on the same Wi‑Fi
  and over Bluetooth, so messages can reach them without the internet.
  People nearby don’t see your name unless you choose to show it.**
- One button, **Continue**. It starts Mycel's nearby links, which brings up
  the system prompts for Local Network and Bluetooth (Apple) or Nearby
  devices (Android). No prompt appears before this point.
- Linux has no prompts and skips this step.

**Step 4: alerts.**

- Headline: **Know when a message arrives**
- Body (`on-black-2`): **Alerts show who messaged you, not what they said.
  You can change this in Settings.**
- One button, **Continue**, which opens the system notification prompt
  (alerts, sounds and badges on Apple; the notification permission on
  Android 13 and later). There is no second button: the system prompt
  carries the choice.
- Skipped on Linux and on Android 12 and earlier, where alerts need no
  permission. **Message alerts** is on by default on every platform.

Then Chats.

## 2. Chats header

On phones, the title is **Chats**. Trailing: the new-chat ring button (accessibility **New
chat**), then your avatar, with your photo if you set one (accessibility
**You: settings, devices and requests**). No lockup in the header or the
sidebar on any platform.

On Mac, group the sidebar toggle and New Chat in the unified toolbar.
On Linux, center **Chats** between **New chat** and **Main menu**.
The menu shows your profile and gives access to settings, devices and
requests. On iPad, the sidebar toggle is available at regular width.

When the device has neither internet nor a local network, the title gains
the subtitle **No network** (meta, `ink-2`). Messages to someone in
Bluetooth range still go; everything else waits, as each chat's notice
says (§4).

### 2.1 You menu (sheet on phones, popover on desktop and iPad)

Header: your avatar, your name, **This device**. Tapping your avatar opens
the photo options (§9). Then, in this order:

1. **Message requests** (trailing value: count, or **None**)
2. **Archived chats** (trailing value: count, or **None**)
3. **Linked devices**
4. **Your code**
5. divider
6. **Settings**

Nothing else lives here: contacts and nearby are reached from New chat,
network from Settings. Requests also appear in the Chats list as rows with
a **Request** pill. Archived chats are not a row at the end of the list.
Counts are the rows' accessibility values, not part of their labels.

## 3. New chat

Title **New chat**, leading **Cancel**. Search field **Find a person**.
Rows:

1. **New group chat**
2. **Add someone by code**
3. **Find people nearby**, subtitle **On the same Wi‑Fi or close by**
4. **Message yourself**

Group these actions above Contacts. The exact order and the optional
**Private notes** subtitle vary by platform.

Message yourself reopens the same private chat in this profile. Use a bookmark
instead of a presence badge. Hide calls, peer controls and delivery ticks.
Linking another profile keeps each device’s private notes separate.

Section **Contacts**: contact rows; one not yet connected shows the
subtitle **Waiting to connect**. Empty section text: **Add someone with
their code, or find them nearby, to start a chat.**

In Find people nearby, someone who hasn't chosen to show their name reads
**Someone nearby**. Their name appears once you've exchanged codes.

## 4. Empty states and notices

- No chats (phone list / desktop detail pane): the lockup (bare mark, black
  or white wordmark by theme), title **No chats yet**, body **Add someone by
  their code, or meet nearby and swap codes in person.**, button **Start a
  chat** → opens New chat.
- Desktop, nothing selected: **No chat open** / **Choose a chat from the
  list, or start a new one.**
- Encryption notice at the top of a chat:
  - one-to-one: **End-to-end encrypted. Messages go from device to
    device.**
  - group chat: **End-to-end encrypted. Messages go between the members’
    devices.**
- Empty chat: **No messages yet** / **Say hello. Your first message starts
  the chat.**
- In a one-to-one chat without live presence, show **No live connection**
  in the header without a dot. Above the composer show **You can still
  send messages. Other Mycel devices can pass them along to {First name}.**
  Presence alone cannot establish whether a device is carrying the message.
- No message requests: **No message requests**. No archived chats:
  **Nothing archived**. Search with no results: **No matches**.

## 5. Chat info

Title **Chat info** for one-to-one and group chats alike (desktop and iPad:
the inspector, with a close button; phone: a pushed page).

**Appearance** includes **Chat color** for private notes, direct and group
chats. Offer **Use default**, **Petrol**, **Cranberry**, **Pine** and
**Periwinkle** with a preview of “Your messages look like this.” Explain
“This color applies only to this chat on this device.” The Watch companion
uses the app default.

1. Header: avatar 96, name (emptyTitle role), subtitle: presence
   (**Nearby** / **Online** / **No live connection**) or **{n}
   people** for a group.
2. Quick actions, ring buttons with labels: **Audio**, **Video**,
   **Search**.
3. Group only, section **{n} people**: **Add people** (admins), up to 5
   member rows (name; **You** for yourself; trailing **Admin** for admins;
   a row menu with **Remove from group chat** for admins), then **See all
   people** when there are more.
4. Section **This chat**: **Pin to top** (toggle), **Mute notifications**
   (toggle), **Shared media and files**, **Archive** / **Unarchive**.
   Admins of a group also get **Rename group chat** and **Delivery
   device**.
5. One-to-one only (a safety code belongs to one person), section
   **Security**: **Safety code** (trailing **Checked** / **Not
   checked**), **Share with your other devices**.
6. Destructive, last, in `danger`: one-to-one **Delete chat**, **Block
   {first name}** (and **Remove from contacts** where supported); group
   **Delete chat** and **Leave group chat**. Delete chat: §14.

## 6. Settings

One scrolling page of list sections (`DESIGN.md` §7.11) on iPhone, iPad,
Android and Linux: grey `fill` groups on a white page. The Mac shows the
same rows in panes (§6.1). Desktop may present Settings as a window or a
sheet; the order and words are the same.

Every row has its 28 icon tile, on every platform, with the same glyph for
the same row: an `ink-2` glyph on `fill`, no tint. A row opens a sub-page
only where the content needs it. A row's detail line is the one in
`DESIGN.md` §7.11 (meta, `ink-2`, under the label). Only the rows below
that name one have it; no row shows a bare **On** or **Off** under a
toggle, because the toggle already shows and announces its state.

| Row | SF Symbol (Apple) | Lucide (Android, Linux) |
| --- | --- | --- |
| Your code | `qrcode` | `qr-code` |
| Read receipts | `checkmark.circle` | `check-check` |
| Show when I’m typing | `ellipsis.bubble` | `message-circle-more` |
| Show my name to people nearby | `eye` | `eye` |
| Blocked people | `person.slash` | `user-x` |
| Reach people over | `globe` | `globe` |
| Restart Mycel | `arrow.clockwise` | `rotate-cw` |
| Nearby Bluetooth | (Bluetooth rune, custom) | `bluetooth` |
| Network details | `info.circle` | `info` |
| Help deliver messages for others | `arrow.left.arrow.right` | `arrow-left-right` |
| Delivery device | `server.rack` | `server` |
| Deliver while Mycel is closed | `moon.zzz` | `moon` |
| Message alerts | `bell` | `bell` |
| Show in alerts | `text.bubble` | `message-square-text` |
| Ring for calls in the background | `phone` | `phone` |
| Keep running when the window is closed | `macwindow` | `app-window` |
| Theme | — (not on Apple) | `sun-moon` |
| Linked devices | `laptopcomputer.and.iphone` | `monitor-smartphone` |
| Backup and recovery | `key` | `key-round` |
| Protect identity in desktop keyring | — | `lock` |
| Erase this profile | `trash` | `trash-2` |
| Diagnostics | `stethoscope` | `stethoscope` |

1. Profile card: your avatar (photo or initials), your name, subtitle
   **Your name and photo, as your contacts see them**. Tapping the name
   opens an edit sheet titled **Your name**, button **Save**. Tapping the
   avatar opens the photo options (§9).
2. **Your code**
3. Section **Privacy**
   - **Read receipts** (toggle)
   - **Show when I’m typing** (toggle)
   - **Show my name to people nearby** (toggle, off by default). While it
     is off, nearby beacons and the Bluetooth characteristic carry only an
     anonymous key, and people nearby see **Someone nearby** until you
     exchange codes. Mycel never falls back to the device or computer name.
   - **Blocked people** → list; empty **No blocked people**; action
     **Unblock {name}**
   - Footnote: **People nearby see your name while Mycel is open.**
4. Section **Network**
   - **Reach people over**: segmented **Any network** | **Local only**
     (in that order).
   - **Restart Mycel**, on every platform, directly under **Reach people
     over**, only while the chosen mode differs from the one Mycel is
     running. Detail line **To switch to Local only** or **To switch to
     Any network** (the chosen mode). Icon tile with the rotate-clockwise
     glyph, label in `accent`, no chevron and no trailing control: it is an
     action, not a page. Choosing the running mode again removes the row.
     Tapping it stops Mycel’s connections and starts them again in the
     chosen mode, then returns to Settings with the row gone. Mac and Linux
     quit and reopen the app. iPhone, iPad and Android restart Mycel inside
     the running app and never quit it, because phone apps must not close
     themselves. During a call it asks first: title **Restart Mycel?**,
     body **This ends your call.**, buttons **Cancel** and **Restart**.
   - Footnote: **Local only never uses the internet: the same network,
     peer‑to‑peer Wi‑Fi and Bluetooth. Changes apply the next time Mycel
     starts.**
   - **Nearby Bluetooth** (toggle) where the platform has a Bluetooth
     transport.
   - **Network details** where the platform shows peers and paths.
5. Section **Delivery**
   - **Help deliver messages for others** (toggle, on by default). Where known, a
     footnote: **Holding {n} messages for others, kept for up to {d}.**
   - **Delivery device** (trailing: the device’s name, or **None**)
   - **Deliver while Mycel is closed** (toggle) where the build has a wake
     service. The wake service is a push relay at an HTTPS address set
     when the app is built, run by whoever runs that address; it is not
     one of your devices. Detail line on every platform: **Uses a wake
     service at {host}. It never sees your messages or chat names.**
     ({host} is the host name of that address.)
   - Turning it on always asks first, on every platform. Title **Deliver
     while Mycel is closed?**, buttons **Cancel** and **Turn on**. Body on
     a device that can be woken (iPhone, iPad, Android with Google push):
     **The wake service at {host} can then wake this phone when a contact
     messages you, and wake your contacts’ phones when you message them.
     It sees this phone’s push token, device ID and IP address, which
     contacts may wake it, and when. Wakes reach this phone through
     Apple’s push service. Messages and chat names stay on your
     devices.** (Android: **Google’s push service**.) Body on a device
     that only wakes others (Mac, Linux, Android without Google push):
     **The wake service at {host} can then wake your contacts’ phones
     when you message them. It sees this device’s ID and IP address, the
     contacts you wake, and when. Messages and chat names stay on your
     devices.** Cancel leaves the toggle off. Turning it off needs no
     question and takes effect at once.
6. Section **Notifications**
   - **Message alerts** (toggle, every platform, on by default). The toggle
     is Mycel’s own setting and shows on only when that setting is on and
     the system lets Mycel notify. Turning it on when the system has not
     asked yet shows the system’s permission prompt.
   - When the system blocks Mycel’s notifications (Apple and Android), the
     toggle shows off and the row gains the detail line **Turned off in
     system settings**. Turning the toggle on then opens the system’s
     notification settings for Mycel instead of the prompt. The row reads
     the system state again when Mycel comes back to the front. Linux
     cannot read the desktop’s per-app setting, so it never shows this
     line.
   - **Show in alerts** → choices **Name and message**, **Name only**,
     **Nothing**; default **Name only**. Trailing value: the current
     choice. What each shows: §10.
   - **Ring for calls in the background** (toggle) where supported.
   - **Keep running when the window is closed** (toggle, Mac and Linux, on
     by default). Detail line: **Messages and calls still arrive. Quit
     Mycel to stop them.** When on, closing the window hides it and Mycel
     keeps running: in the Dock on Mac; on Linux through the Background
     portal, asked with the reason **Receive messages and calls when the
     window is closed**. If the desktop refuses, the toggle turns off and
     the row shows **Turned off in system settings**. When off, closing
     the last window quits Mycel.
   - Footnote: **Mycel builds alerts on this device. Names and messages
     never go to the wake service.**
7. Section **Appearance** (Android and Linux only)
   - **Theme**: segmented **System** | **Light** | **Dark**, default
     **System**. iPhone, iPad and Mac have no Theme setting and follow the
     system appearance.
8. Section **Devices and backup**
   - **Linked devices** (§12)
   - **Backup and recovery** (§13) → **Create encrypted backup**,
     **Restore a backup**, **Import older Mycel profile**.
   - Linux only: **Protect identity in desktop keyring**.
   - **Erase this profile** (action row, label in `danger`, last; §13.4).
9. Section **About**
   - **Diagnostics**
   - Footer: lockup (bare mark + "Mycel" in black, or white in the dark
     theme, 24) and **Version {x}**.

### 6.1 Mac Settings panes

A tabbed Settings window: General, Privacy, Network, Notifications,
Devices. The toolbar is fixed, the window title names the pane, and Mycel
reopens the last pane used.

| Pane | Holds |
| --- | --- |
| General | Item 1, the profile: your avatar (a drop target for an image), your name, and **Show your code…** |
| Privacy | Item 3 |
| Network | Item 4, then item 5 (Delivery) as its own section, then **Diagnostics** |
| Notifications | Item 6 |
| Devices | Item 8 |

Not in Mac Settings: item 2 moves to File › Show Your Code (⇧⌘I) and the
General pane; item 7 doesn't exist on Mac; item 9's version is in the
standard About panel (Mycel › About Mycel), and Diagnostics moves to the
Network pane.

## 7. Calls (black)

### 7.1 Incoming

Avatar 96 (their photo if they set one), name (callName role), subtitle
**Audio call** or **Video call**, plus **· Nearby** when nearby. Buttons:
**Decline** (`on-black-danger`) and **Accept** (`on-black-accept`, white
glyph); a video call adds **Accept with video**. Above them a quiet
**Message** ring button.

When Mycel isn't in front:

- iPhone and iPad: CallKit. The caller name is the contact's name, or
  **Incoming call** when Show in alerts is Nothing. Calls stay out of the
  Phone app's recents.
- Android: a CallStyle notification with a full-screen intent, so a locked
  phone shows the call. Actions **Decline** and **Answer** are the
  system's. The person shown is the contact, or **Incoming call** when Show
  in alerts is Nothing. If the system denies full-screen intents, the
  notification still rings, and Settings › Notifications shows the detail
  line **Calls can’t show on the lock screen** with **Open settings**.
- Mac and Linux: the call screen comes to the front if the window is open,
  and a notification with **Accept** and **Decline** appears either way.
  On Mac it is time-sensitive and the Dock icon bounces until answered;
  on Linux it is urgent.

### 7.2 Ringing and ringback

- **Incoming:** iPhone rings through CallKit, Android through the Calls
  channel's ringtone and vibration (and the ringtone in the app, following
  the ringer mode). Mac and Linux loop Mycel's ringtone until the call is
  answered, declined or ended. Every platform stays silent where the
  system's Do Not Disturb or Focus says so.
- **Outgoing:** the status reads **Ringing…** while their device rings,
  and a soft ringback tone plays at call volume on every platform. Once
  they answer: **Connecting…**, then the timer.
- **Audio route:** audio calls start on the earpiece on phones, with the
  proximity sensor on; video calls start on the speaker.

### 7.3 Active audio call

Name, the timer (timer role), and a row of 56 controls: **Mute**,
**Speaker** (phones; with headphones or Bluetooth connected it opens the
system's audio route picker), **Video**, **End** (`on-black-danger`).
Labels in meta, `on-black-3`. Minimised, the call becomes the in-call bar
at the top of the app; tapping it returns to the call.

### 7.4 Video call

- Their video fills the screen, cropped and never stretched. Your
  self-view keeps your camera's own aspect ratio (portrait on phones), 96
  wide on phones and 160 on desktop, radius 12, 16 from the edges. Drag it
  to any corner; it snaps there.
- Name and timer at the top on a `photo-meta-bg` pill. The controls at the
  bottom are 56 circles on `photo-meta-bg`, white glyphs, labels below:
  **Mute**, **Camera**, **Flip** (phones), **Speaker** (phones), **End**
  (`on-black-danger`).
- Tap the video to hide or show the name, timer and controls. They hide by
  themselves after 4 s without a touch, but never while VoiceOver or
  TalkBack is on. Reduce Motion: they fade.
- When the other person turns their camera off: their avatar 96 centred on
  black with **Camera off** under it.
- Leaving the app keeps the call in picture in picture (iPhone, iPad,
  Android). The screen stays awake during a video call.

### 7.5 Call ended

Toast: **Call ended** / **No answer** / **Declined** / **Missed call**. A
missed call also posts an alert (§10) with **Call back**.

Permission problems during a call: §11.

## 8. Words to use for features

| Feature | Use |
|---|---|
| Read receipts | Read receipts |
| Typing indicator | Show when I’m typing |
| Your name over nearby links | Show my name to people nearby |
| An unnamed person in range | Someone nearby |
| Blocking | Blocked people |
| Network mode | Any network / Local only |
| Applying a network mode | Restart Mycel |
| Carrying others' messages | Help deliver messages for others |
| Default keeper | Delivery device |
| Wake service | Deliver while Mycel is closed |
| What alerts show | Show in alerts: Name and message / Name only / Nothing |
| Desktop background running | Keep running when the window is closed |
| Your invite code | Your code |
| What you own on a device | Your profile (never "account") |
| Wiping a device | Erase this profile |
| Removing a chat | Delete chat |
| Linked devices | Linked devices |
| Chat details | Chat info |
| Audio recordings in chats | Voice message (never "voice note") |
| A message with no route yet | Waiting |
| A contact out of reach | No live connection |

## 9. Your profile photo

Design and image rules: `DESIGN.md` §7.21.

**Where.** The You menu header (iPhone, iPad), the General pane of Settings
(Mac), the profile card in Settings and the profile sheet (Android, Linux),
and onboarding step 2.

**Photo options.** Tapping your avatar opens a menu (phones: an action
sheet):

- **Choose photo** (the system photo picker; no library permission needed)
- **Take photo** (phones with a camera)
- **Choose file** (Mac, Linux)
- **Remove photo** (only when you have one; `danger`)

Under the options, where the platform allows a message: **Your photo is
shared with your chats, encrypted. People nearby never see it.**

On Mac and Linux, dropping an image onto your avatar does the same as
Choose file.

**Crop.** On black. Title **Move and scale**, leading **Cancel**, trailing
**Use photo**. Pinch and drag on touch; drag and scroll on desktop. Use
photo sets it: your avatar shows the new photo at once on this device, and
Mycel sends it to every chat you can write in.

**Remove.** No question first. Your avatar goes back to your initials, and
a toast says **Photo removed** with **Undo**.

**Failure.** If the photo can't be read: toast **Mycel can’t use this
image.** If sending fails, Mycel keeps trying in the background, as for
any message; nothing is shown.

## 10. Notifications

**Show in alerts** (§6 item 6) decides what an alert says. Default: Name
only. Mycel builds every alert on the device; nothing about it passes
through the wake service.

| Event | Name and message | Name only | Nothing |
| --- | --- | --- | --- |
| Message, one-to-one | Title: their name and photo. Body: the message | Title: their name and photo. Body: **New message** | Body: **New message** |
| Message, group | Title: the group. Body: **{Name}: {message}** | Title: the group. Body: **{Name}: New message** | Body: **New message** |
| Photo, voice message or file | Body: **Photo**, **Voice message** or **File: {file name}** | **New message** | **New message** |
| Several in one chat | One alert per chat, updated: **{n} new messages** under the chat's title | same | **{n} new messages** |
| Message request | **{Name} wants to message you** | same | **New message request** |
| Group invitation | **{Name} invited you to {group}** | same | **Group invitation** |
| Incoming call | Title: their name. Body: **Audio call** or **Video call** | same | **Incoming call** |
| Missed call | Title: their name. Body: **Missed call** | same | **Missed call** |

- The title is never "Mycel"; the system already shows the app's name.
- Name and message and Name only use the platforms' communication styles:
  `INSendMessageIntent` on Apple (sender avatar and name, and Focus
  allow-lists), the CallKit caller name, Android `MessagingStyle` and
  `CallStyle` with a Person, and quick replies on the Watch. Nothing uses
  none of them.
- **Grouping:** one thread per chat (Apple `threadIdentifier`, one
  notification per chat on Android and Linux, replaced as new messages
  arrive).
- **Actions:** messages get **Reply** (text input) and **Mark as read**;
  with Nothing, only **Mark as read**. Calls: **Accept** and **Decline**
  (Android: the system's **Answer** and **Decline**). Missed calls: **Call
  back**.
- **When previews are hidden** by the system (Apple's Show Previews): the
  body placeholder is **New message**.
- **Never alerted:** the chat you are looking at. Alerts are withdrawn
  once a message is read on any of your devices.
- **Badge:** the unread total, muted chats excluded, on the app icon
  (iPhone, iPad), the Dock (Mac) and the launcher where supported.
- **Urgency (Apple):** calls are time-sensitive; message requests and
  invitations are passive.

**Android channels**, in one group:

| Channel id | Name | Importance | Carries |
| --- | --- | --- | --- |
| `messages` | Messages | Default | messages |
| `calls` | Incoming calls | High, ringtone and vibration | incoming calls |
| `missed_calls` | Missed calls | Default | missed calls, with Call back |
| `requests` | Message requests and invitations | Low | message requests and group invitations |

No channel is created before something uses it: when the core gains a nearby
alert, it gets its own `nearby` channel then. The small icon is a flat
silhouette of the mark, tinted `accent`.

**Linux:** `Gio.Notification`, one per chat, category `im.received`;
priority normal for messages and missed calls, low for requests and
invitations, urgent with category `call.incoming` for calls.

## 11. Permissions

Ask only at the moment a feature needs it, never at launch. Each
permission has a purpose string, the moment it is asked, and a denied
state with a way to fix it. **Open settings** (Apple: **Open Settings**)
goes straight to Mycel's page in the system settings.

**Purpose strings (Apple Info.plist):**

| Key | String | Asked when |
| --- | --- | --- |
| `NSLocalNetworkUsageDescription` | Mycel finds people and your other devices on this network so messages can travel without the internet. | Onboarding step 3 |
| `NSBluetoothAlwaysUsageDescription` | Mycel uses Bluetooth to find people near you and to send messages without the internet. | Onboarding step 3 |
| `NSCameraUsageDescription` | Mycel uses the camera for video calls, photos you send and scanning a contact’s QR code. | First video call, photo taken or QR scan |
| `NSMicrophoneUsageDescription` | Mycel uses the microphone for voice and video calls and for voice messages. | First call or voice message |
| `NSPhotoLibraryAddUsageDescription` | Mycel saves the photos and videos you choose to your library. | First Save to Photos |

Choosing photos uses the system picker and needs no library permission.
The Apple apps do not request Contacts or location access.

**Android:** the system prompt carries Android's own text. Mycel shows its
reason in context first only when Android says a rationale is due, and asks
for the microphone and camera together for a video call. Android 12 and later use the Nearby devices prompt for Bluetooth, with
`neverForLocation`. Android 8 through 11 require location permission for
Bluetooth scanning. Mycel does not request GPS coordinates.

**Linux:** the camera goes through the camera portal; there are no other
prompts.

**Denied states.** Each shows where the feature would be, with **Open
settings**:

| Capability | Where it shows | Copy |
| --- | --- | --- |
| Local Network (Apple) | The Nearby row's place in Chats, and Find people nearby | **Nearby is off. Allow Local Network in Settings so Mycel can reach people on the same Wi‑Fi.** |
| Bluetooth permission | Find people nearby; the Nearby Bluetooth row | **Mycel can’t use Bluetooth. Allow it in Settings to reach people close by without a network.** |
| Bluetooth switched off | Find people nearby | **Bluetooth is off.** Android adds **Turn on Bluetooth**, which asks the system; Apple and Linux show the text only |
| Camera, QR scan | The scanner | **Mycel can’t use the camera. Allow it in Settings to scan codes, or choose a QR image instead.** Buttons **Open settings** and **Choose image** |
| Camera, video call | A toast as the call continues as audio | **Your camera is off for Mycel. The call continues without video.** with **Open settings** |
| Camera, Linux | The scanner or the call | **Mycel can’t reach a camera. Check it’s connected and allowed in Settings › Privacy › Camera.** |
| Microphone, voice message | The composer | **Mycel can’t use the microphone. Allow it in Settings to record voice messages.** |
| Microphone, call | The call screen, which ends the call | **Mycel needs the microphone for calls.** |
| Save to Photos | A toast | **Mycel can’t save to your photo library.** with **Open settings** |
| Notifications | Settings › Notifications | **Turned off in system settings** (§6 item 6) |

Swap "Settings" in the copy for the platform's name for its settings app
(see the top of this file). The denied state clears by itself when Mycel
comes back to the front with the permission granted.

## 12. Linked devices

From the You menu or Settings › Devices and backup.

Each device keeps its own identity. Intro text at the top: **Each device
keeps its own identity. A linked device joins the groups you choose and
can read their history. One-to-one chats stay on the device they started
on.**

- Section **Your devices**: this device first, labelled **This device**,
  then each linked device by name. With none: **This device only**.
- **Link a new device** (on the device you already use):
  1. Choose the groups the new device should join: **Choose the groups the
     new device should join. Then Mycel gives you a code that expires in
     ten minutes.** Only groups you manage are listed (**Only groups you
     manage can be shared with a new device.**); with none, **No groups to
     share**.
  2. The code, as text (code role) and a QR code, with **Copy code** and
     **Expires at {time}**: **On your new device, choose Link to existing,
     then enter this code.**
  3. Enter the code the new device shows: **Enter this code on your first
     device** appears there.
  4. Both devices show a check code: **Check that both devices show the
     same code, then you’re done.** Button **Finish linking**. Then a
     toast: **Device linked.**
- On the new device, Linked devices offers **This is the new device**,
  which runs the same steps from the other side (**Paste the code**,
  **Scan QR code**).
- **Failure:** an expired code reads **This code has expired. Start again
  on your first device.** A code that doesn't match reads **That isn’t a
  Mycel code.** A link that can't complete reads **Couldn’t link. Check
  both devices are online or nearby, then try again.**
- A linked device's row opens its page: its name, which groups it may
  join (each a toggle named by the group), and **Unlink**. Unlinking asks:
  title **Unlink this device?**, body **Mycel removes the shared group
  memberships as devices reconnect. Messages already received stay on the
  device.**, buttons **Cancel** and **Unlink**.

## 13. Backup and recovery, and erasing a profile

### 13.1 Backup and recovery

Rows: **Create encrypted backup**, **Restore a backup**, **Import older
Mycel profile**. Intro: **Your backup is an encrypted file. Keep it and
its recovery key in different places: anyone with both can restore your
profile.**

### 13.2 Create

The system save dialog, file name **Mycel backup.mycelbackup**. Then the
recovery key, in the code role, hidden until **Show recovery key** (then
**Hide**), with **Copy key**. Message: **Backup saved. Keep your recovery
key in a separate place.**

### 13.3 Restore

1. **Choose backup file** (the system file picker).
2. The recovery key field (a secure field with a show button).
3. With an existing profile, a question: title **Restore this backup on
   this device?**, body **Restoring replaces this profile with the one in
   the backup. Mycel then restarts.**, buttons **Cancel** and **Restore**.
   From onboarding there is nothing to replace, so there's no question.
4. The 40 loader with **Restoring your profile**, then Mycel restarts:
   Mac and Linux quit and reopen; iPhone, iPad and Android restart Mycel
   inside the app, as Restart Mycel does (§6 item 4). Then Chats.

Errors: **That recovery key doesn’t open this backup.** / **Mycel can’t
read this backup file.**

**Import older Mycel profile** (desktop): **Choose an older profile
folder**, with the note **Close the older app first. Choose its complete
data folder, including its original identity key.** Then the same restart.

### 13.4 Erase this profile

Settings › Devices and backup › **Erase this profile**. It asks: title
**Erase this profile?**, body **This removes your name, photo, contacts,
chats and keys from this device, including profiles you restored before.
Your contacts keep their copies of your chats, and your linked devices keep
their own profiles. Back up first if you want to restore it later. Type
ERASE to confirm.**, a field for the word, buttons **Cancel** and **Erase**
(destructive). Any other word erases nothing and says **Nothing was erased.
Type ERASE to confirm.**

Erasing withdraws wake-up registrations when the wake service is
reachable, stops Mycel, then removes every profile folder, their Keychain
identities, alerts, suggested conversations, the share extension's files,
preferences and Mycel's temporary files. The app then shows **This profile
was erased** until it restarts: the Mac offers **Reopen Mycel**, and an
iPhone or iPad is quit and reopened by hand. The next start is onboarding.
A paired Watch replaces its recent chats when the phone sets up a new
profile. Android names this **Erase this device** and clears the app's
data; Linux moves a single profile to Trash.

## 14. Deleting a chat

**Delete chat** is in the chat's context menu (Apple: **Delete Chat…**),
the Chat menu on Mac, and chat info (§5 item 6). It asks first:

- One-to-one: title **Delete this chat?**, body **Messages are removed from
  this device. {First name} keeps their copy.**
- Group chat you're in: title **Delete this chat?**, body **You leave the
  group chat, and its messages are removed from this device. The other
  members keep their copies.**
- Group chat you've left: body **Messages are removed from this device.
  The other members keep their copies.**
- Buttons **Cancel** and **Delete** (destructive).

## 15. Photo viewer

Tapping a photo opens it full screen on black, inside Mycel. The photo is
never handed to another app to view.

- Pinch or double-tap to zoom; swipe sideways through the chat's photos;
  swipe down or Escape to close. On desktop, the arrow keys move between
  photos.
- Top bar: **Close** (leading), **Share** and **Save** (trailing). Save
  goes to Photos on Apple (asks for add-only access the first time), the
  gallery on Android, and a save dialog on Mac and Linux (Linux: Ctrl+S).
- Bottom: the sender's name and the time, in meta on `photo-meta-bg`, and
  the caption if there is one.
- An overflow menu holds **Open in another app** (Android) or **Open
  with…** (Linux). The Mac uses Quick Look across the chat's photos.
- Long press on the photo in the chat keeps the message actions.
- Loading: the placeholder of `DESIGN.md` §7.19, then the photo. Failure:
  **Couldn’t load this photo.** with **Retry**.

## 16. Sharing into Mycel

**From other apps.** Mycel appears in the system share sheet: a share
extension on iPhone, iPad and Mac, a share target on Android. Recent
chats appear in the share sheet's people row (Apple, from
`INSendMessageIntent`) and as Direct Share targets (Android).

- Title **Send to**, leading **Cancel**. Search field **Find a chat**. The
  chat list, most recent first.
- Choosing a chat shows what is being shared (photos, files, a link or
  text), a field **Add a message**, and **Send**. Photos are sent without
  location data, as from the composer.
- Sent: the sheet closes. If Mycel can't reach the chat yet, the message
  waits as usual.

**Drag and drop** (Mac, Linux, iPad). Dragging files or images over a chat
shows the drop state: `accent-soft` over the chat column, a 2 px
`focus-ring` border inset 8, radius 18, and **Drop to send** in the
centre. Dropping stages the items in the composer. Mycel also accepts
several items at once and images pasted from the clipboard.
