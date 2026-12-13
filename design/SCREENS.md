# Mycel screens: one structure, one set of words

Paper (Mycel · Moodboard, boards 00/08/09) defines the elements. This file
defines the screens built from them, so the Mac, iPhone, Android and Linux
apps say the same things in the same order. Where a platform lacks a
feature, it leaves the row out; it never renames it. Platform chrome may
differ as `DESIGN.md` §8 allows (sheet vs side pane, back vs Done/Close).

Strings are exact. Apostrophes are typographic (’). British spelling,
sentence case, no exclamation marks. Never "conversation" or "friends" in
user-visible text; people are "people" or "contacts".

## 0. Grounds in the light theme (decided 2026-12-11)

Every screen's ground is white in the light theme, on every platform and
on the website. Grey is only for things on the ground. Values and contrast:
`DESIGN.md` §2, "Light grounds". The dark theme and the black screens are
unchanged.

| Screen | Ground | What is grey |
| --- | --- | --- |
| Chats (phone), sidebar (desktop) | white `surface` | search field (grey 2); pressed row (grey 1) |
| Desktop window | sidebar and chat both white, 1 px `line-soft` between them | nothing by default |
| Chat | white `bg` | others' bubbles in one-to-one chats (grey 2); composer field and request banner (grey 1); others' reaction chips (grey 1 with a `line-soft` ring). Group chats keep the sender tints |
| Settings, chat info, sub-pages | white `bg` | list groups (`fill`, grey 1); pressed row in a group (grey 2) |
| Sheets (New chat, edit name, You menu on phones) | white `raised` over the scrim | search field, groups as above |
| Desktop popovers and menus Mycel draws (You menu) | white `raised`, `shadow-pop` with its 1 px ring | none |
| Chat info pane (desktop) | white, 1 px `line-soft` on its leading edge | groups as above |

Per platform: Apple does not use `insetGrouped` lists on
`systemGroupedBackground`, nor the Mac sidebar material. Android does not
use a Material surface tint. Linux replaces libadwaita's window and sidebar
grey with white. The website uses the same tokens from `design/tokens.css`.

## 1. Launch and onboarding (black, `#000`)

- Launch: the bare mark on black, then the loader if start-up is slow.
- Onboarding, top to bottom, centred:
  - Lockup on black, mark height 96 (bare mark + white "Mycel").
  - Headline (display role): **Messages that go from device to device**
  - Body (body role, `on-black-2`): **No accounts and no servers. Your
    chats live on your devices and travel nearby or over the internet.**
  - Name field, empty (no prefilled name), placeholder **Your name**,
    accessibility label **Your name**.
  - Helper under the field (meta, `on-black-2`): **Only people you add
    see this name. You can change it later.**
  - Button **Continue** (accent, full width of the column). Black screens
    look the same in light and dark themes, so they always use the light
    theme's `accent` (and `call-accept` / `danger`), never the dark ones.
    The button stays enabled; an empty name shows the error instead.
    Exception: error text on black uses the dark theme's `danger`, in both
    themes, because the light one is too dark to read on black (3.2 : 1). Empty name
    error: **Enter your name**.
  - Phones: the field does not take focus on arrival; the keyboard opens
    when the person taps it.

## 2. Chats header

Title **Chats**. Trailing: the new-chat ring button (accessibility **New
chat**), then your avatar (accessibility **You: settings, devices and
requests**). Desktop shows the small lockup above the title.

### 2.1 You menu (sheet on phones, popover/menu on desktop)

Header: your avatar, your name, **This device**. Then, in this order:

1. **Message requests** (trailing value: count, or **None**)
2. **Archived chats** (trailing value: count, or **None**)
3. **Linked devices**
4. **Your code**
5. divider
6. **Settings**

Nothing else lives here: contacts and nearby are reached from New chat,
network from Settings. Requests also appear in the Chats list as rows with
a **Request** pill. Archived chats are not a row at the end of the list.

## 3. New chat

Title **New chat**, leading **Cancel**. Search field **Find a person**.
Rows:

1. **New group chat**
2. **Add someone by code**
3. **Find people nearby**, subtitle **On the same Wi‑Fi or close by**

Section **Contacts**: contact rows; one not yet connected shows the
subtitle **Waiting to connect**. Empty section text: **Add someone with
their code, or find them nearby, to start a chat.**

## 4. Empty states and notices

- No chats (phone list / desktop detail pane): the lockup (bare mark, black or
  white wordmark by theme), title
  **No chats yet**, body **Add someone by their code, or meet nearby and
  swap codes in person.**, button **Start a chat** → opens New chat.
- Desktop, nothing selected: **No chat open** / **Choose a chat from the
  list, or start a new one.**
- Encryption notice at the top of a chat:
  - one-to-one: **End-to-end encrypted. Messages go from device to
    device.**
  - group chat: **End-to-end encrypted. Messages go between the members’
    devices.**
- Empty chat: **No messages yet** / **Say hello. Your first message starts
  the chat.**
- One-to-one, the other person unreachable: header subtitle **Not
  reachable right now**; notice above the composer: **{First name} isn’t
  reachable right now. Messages will send when one of you is nearby or
  online.**
- No message requests: **No message requests**. No archived chats:
  **Nothing archived**. Search with no results: **No matches**.

## 5. Chat info

Title **Chat info** for one-to-one and group chats alike (desktop: side
pane or inspector with a close button; phone: pushed page or sheet).

1. Header: avatar 96, name (emptyTitle role), subtitle: presence
   (**Nearby** / **Online** / **Not reachable right now**) or **{n}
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
   checked**), **Share with my other devices**.
6. Destructive, last, in `danger`: one-to-one **Block {first name}** (and
   **Remove from contacts** where supported); group **Leave group chat**.

## 6. Settings

One scrolling page of list sections (DESIGN.md §7.11): in the light theme,
grey `fill` groups on a white page (2026-12-11). Every row has its
28 icon tile, on every platform, the same glyph for the same row.
Glyphs, by meaning (Apple SF Symbol in brackets; Android and Linux use the
nearest stroke icon with the same meaning): Your code, QR grid
(`qrcode`); Read receipts, double tick (`checkmark.circle`); Show when I’m
typing, bubble with dots (`ellipsis.bubble`); Blocked people, person with
slash (`person.slash`); Reach people over, globe (`globe`); Restart Mycel,
rotate clockwise (`arrow.clockwise`); Nearby Bluetooth, Bluetooth rune;
Network details, info (`info.circle`); Help deliver messages for others,
two opposed arrows (`arrow.left.arrow.right`); Delivery device, server
(`server.rack`); Deliver while Mycel is closed, moon (`moon.zzz`); Message
alerts, bell (`bell`); Ring for calls in the background, phone (`phone`);
Theme, half-filled circle (`circle.lefthalf.filled`); Linked devices, laptop
and phone (`laptopcomputer.and.iphone`); Backup and recovery, key (`key`);
Protect identity in desktop keyring, lock; Diagnostics, stethoscope
(`stethoscope`). Rows open a sub-page
only where the content needs it. Desktop may present it as a window or a
sheet; the order and words are the same. A row’s detail line is the one
in DESIGN.md §7.11 (meta, `ink-2`, under the label). Only the rows below
that name one have it; no row shows a bare **On** or **Off** under a
toggle, because the toggle already shows and announces its state.

1. Profile card: avatar, your name, subtitle **Your name, as your contacts
   see it** → edit sheet titled **Your name**, button **Save**.
2. **Your code**
3. Section **Privacy**
   - **Read receipts** (toggle)
   - **Show when I’m typing** (toggle)
   - **Blocked people** → list; empty **No blocked people**; action
     **Unblock {name}**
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
     quit and reopen the app. iPhone and Android restart Mycel inside the
     running app and never quit it, because phone apps must not close
     themselves. During a call it asks first: title **Restart Mycel?**,
     body **This ends your call.**, buttons **Cancel** and **Restart**.
   - Footnote: **Local only never uses the internet: the same network,
     peer‑to‑peer Wi‑Fi and Bluetooth. Changes apply the next time Mycel
     starts.**
   - **Nearby Bluetooth** (toggle) where the platform has a Bluetooth
     transport.
   - **Network details** where the platform shows peers and paths.
5. Section **Delivery**
   - **Help deliver messages for others** (toggle). Where known, a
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
     a device that can be woken (iPhone, Android with Google push): **The
     wake service at {host} can then wake this phone when a contact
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
   - **Message alerts** (toggle, every platform). The toggle is Mycel’s
     own setting and shows on only when that setting is on and the system
     lets Mycel notify. Turning it on when the system has not asked yet
     shows the system’s permission prompt.
   - When the system blocks Mycel’s notifications (Apple and Android), the
     toggle shows off and the row gains the detail line
     **Turned off in system settings**. Turning the toggle on then opens
     the system’s notification settings for Mycel instead of the prompt.
     The row reads the system state again when Mycel comes back to the
     front. Linux cannot read the desktop’s per-app setting, so it never
     shows this line.
   - **Ring for calls in the background** (toggle) where supported.
   - Footnote: **Alerts never include names or message text.**
7. Section **Appearance**
   - **Theme**: segmented **System** | **Light** | **Dark**. All
     platforms.
8. Section **Devices and backup**
   - **Linked devices**
   - **Backup and recovery** → **Create encrypted backup**, **Restore a
     backup**, **Import older Mycel profile**.
   - Linux only: **Protect identity in desktop keyring**.
9. Section **About**
   - **Diagnostics**
   - Footer: lockup (bare mark + "Mycel" in black, or white in the dark
     theme, 24) and **Version {x}**.

## 7. Calls (black)

Incoming: avatar 96, name (callName role), subtitle **Audio call** or
**Video call**, plus **· Nearby** when nearby. Buttons: **Decline**
(`danger`) and **Accept** (`call-accept`, white glyph); a video call adds
**Accept with video**. Above them a quiet **Message** ring button. Active:
name, timer, **Mute**, **Video**, **End**. Outgoing: **Ringing…**, then the
timer. Call ended toast: **Call ended** / **No answer** / **Declined** /
**Missed call**.

## 8. Words to use for features

| Feature | Use |
|---|---|
| Read receipts | Read receipts |
| Typing indicator | Show when I’m typing |
| Blocking | Blocked people |
| Network mode | Any network / Local only |
| Applying a network mode | Restart Mycel |
| Carrying others' messages | Help deliver messages for others |
| Default keeper | Delivery device |
| Wake service | Deliver while Mycel is closed |
| Your invite code | Your code |
| Linked devices | Linked devices |
| Chat details | Chat info |
