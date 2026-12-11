---
title: How Mycel works
description: Device keys, chats as signed member lists, envelopes and sync, and how the apps reach one shared runtime.
lede: Device keys, chats as signed member lists, envelopes and sync, and how the apps reach one shared runtime.
summary: Mycel is a messenger built on a small platform for apps that run with no trusted server. Each device holds its own keys, keeps its own copy of every chat it belongs to, and checks everything it receives. Underneath the app sits one runtime, written in Rust, that handles identity, membership, encryption, storage, sync, networking and calls. The chat app is a data model and a set of rules on top of it. This paper walks through that stack from the bottom up: how a device gets an identity, how a chat decides who belongs to it, how messages are stored and synced, where the rules live, and how the apps on each platform reach the runtime. It ends with the design choices that shaped it and what is still unproven.
updated: 2026-12-11
based: ARCHITECTURE.md, TRUST.md and NATIVE_PRODUCTION_ROADMAP.md
order: 1
---
<!-- summary moved to front matter -->
<!-- ARCHITECTURE.md intro, §Goals and non-goals, §Layer model -->

Mycel is experimental and has had no external security review.
<!-- ARCHITECTURE.md intro -->

## What Mycel is for

Mycel takes its name from mycelium, the underground network of a fungus, which has no centre. The project sets itself five goals.
<!-- ARCHITECTURE.md intro, §Goals and non-goals -->

1. **No trusted server.** Any machine that is always on is treated as untrusted and replaceable, and anyone can run one. Such a machine stores and forwards encrypted data only.
2. **Real authorisation.** People read only what they are allowed to read, which encryption enforces. They do only what they are allowed to do, which signatures and the same checks on every honest device enforce.
3. **Offline first.** Everything works on the device and syncs later, over whatever path exists: the same network, peer-to-peer Wi‑Fi, Bluetooth, the internet or other devices.
4. **Apps on a shared runtime.** Identity, contacts, sync, encryption, networking and calls belong to the platform. An app is its data model, its rules and its interface.
5. **Native.** A Rust core on macOS, iPhone and iPad, Android, Windows and Linux.
<!-- ARCHITECTURE.md §Goals and non-goals -->

It also states what it does not try to do. Names are not globally unique: a contact is a key with a name the person chose. Removing someone is not instant everywhere: the removal spreads as devices sync, and the removed person keeps what they had already decrypted. Events have a causal order, not one global order. Payments and marketplaces are out of scope.
<!-- ARCHITECTURE.md §Goals and non-goals -->

## The stack

The runtime is built in layers, numbered from the network up. The project’s own comparison: the bottom four layers are like TCP/IP, TLS and a database; the rules and the SDK are the framework; the host is the browser; and the apps are the sites.
<!-- ARCHITECTURE.md §Layer model -->

::figure stack "Figure 1. The layers of Mycel. Every app host runs on the same core, from the network up to the SDK."
<!-- ARCHITECTURE.md §Layer model; NATIVE_PRODUCTION_ROADMAP.md §What to keep (native bridge) -->

## Identity: a device is a pair of keys

A device’s identity is a 32-byte secret seed, made on the device and never sent anywhere. Two key pairs come from it. One is an Ed25519 signing key, which also serves as the device’s network address: the transport dials devices by this public key, so every connection is authenticated to a device. The other is an X-Wing key, a hybrid of X25519 and the post-quantum ML-KEM-768, used to seal secrets to that device.
<!-- ARCHITECTURE.md §L1 Identity; TRUST.md §3 Device keys -->

There is no account behind the keys. The identity key is the account, and in the earlier app there is no way to recover it if it is lost. The native apps add an encrypted backup, locked with a recovery key made for each backup, and linked devices that each have their own key.
<!-- ARCHITECTURE.md §L1 Identity; USER_GUIDE.md §The identity key; RUNTIME_API.md §Native profile, carrier and keeper commands; NATIVE_PRODUCTION_ROADMAP.md §Implementation update -->

To add someone, you need their **contact code**. The short form, shown as text and as a QR code, holds the device’s signing key and the name it signed. It leaves out the sealing key because that key alone is 1,216 bytes, too long to scan. Your device fetches the full signed card the first time the two devices connect, checks it against the key in the code, and only then can put that person in a chat. The full form holds the whole card in under 2 kB of text and needs no connection first. Both forms can carry the device’s current network addresses as unsigned hints, which is why a code still works on a network that blocks discovery.
<!-- ARCHITECTURE.md §L1 Identity; TRUST.md §3 Contact codes; USER_GUIDE.md §Add someone with a contact code -->

## Chats as signed member lists

Mycel’s word for a chat at this level is a **space**: a set of member devices and the content they share. A space is defined by a graph of signed membership operations, each naming the operations its author had seen. There are seven kinds: create the space, add a member, change a role, remove a member, rotate the key, leave, and publish a new reader key. Every device replays the graph with the same deterministic algorithm, so devices that hold the same operations agree on who the members are.
<!-- ARCHITECTURE.md §L2 Trust; TRUST.md §4, §5 -->

Members have one of four roles, in order. A *Relay* stores and forwards encrypted data and holds no keys; this is the role of a keeper. A *Reader* also holds the keys to decrypt. A *Writer* can also post. An *Admin* can also change who is in the space.
<!-- ARCHITECTURE.md §L2 Trust; TRUST.md §4 Roles -->

The rule that holds this together is **causal authorisation**. A change is judged against the membership its author could see when making it, not against whatever the receiving device believes now. So every honest device reaches the same verdict, whatever order changes arrive in. When a removal and the removed person’s own edits happen at the same time, the removal wins. When two admins act against each other at the same time, the one added earlier wins.
<!-- ARCHITECTURE.md §L2 Trust; TRUST.md §5 Algorithm -->

Each space has a current content key, the **epoch key**, sealed separately to every reader. Removing someone always starts a new epoch, so the removed device can’t read what comes after. Keys also change once a day on an active chat, and each device replaces the key others seal to every week. The security paper covers this in detail.
<!-- ARCHITECTURE.md §L2 Trust; TRUST.md §6 Forward secrecy -->

## Messages, documents and files

Everything a member writes travels in an **envelope**: one change, encrypted under the epoch key and signed by the author’s device. Whether an envelope is valid can be decided from its header alone: the signature, the author’s role, the epoch and the author’s own numbered chain of envelopes. That matters because keepers, which can’t decrypt anything, can still refuse envelopes from people who weren’t allowed to write.
<!-- ARCHITECTURE.md §Envelopes and validation; TRUST.md §7 -->

Every device puts every incoming change through the same steps: check the signature, resolve the author, decrypt, run the rules against the causal state, then apply the change or set it aside. A rejected change is never applied, so nothing honest is built on it.
<!-- ARCHITECTURE.md §Envelopes and validation -->

There are four kinds of data.

- A **feed** holds signed, encrypted entries in causal order. Chat messages are a feed.
- A **document** is an Automerge document for state that people edit together, such as a space’s settings.
- A **file** is a tree of separately sealed pieces, each named by the hash of its encrypted bytes, so any device can hold and serve a piece it can’t read, and a receiver checks every piece as it arrives.
- An **ephemeral message**, such as “typing”, goes only to members who are online and is never stored.
<!-- ARCHITECTURE.md §L3 Data and sync, §Core vocabulary -->

A new change is pushed to the members who are online after 5 milliseconds of batching, and members pass on what they receive to members the author can’t reach. Every space is also synced with each peer every 15 seconds. A sync sends membership first, then envelopes, by comparing lists of IDs.
<!-- ARCHITECTURE.md §Live sync -->

Each device stores membership, envelopes and small records in a local database, and files on disk. The keys a device has opened are kept in that database, sealed under a key derived from its seed. For chats, the runtime keeps a ready-made view of recent messages, tracks delivery, and searches local history without touching the network.
<!-- ARCHITECTURE.md §Storage and views -->

## Rules that every device runs

Some checks depend on the app, not the platform: how long a chat message may be, or which roles may post. Those are **rules**, written in Rust, compiled to WebAssembly and run by every device in a small interpreter. Every honest device has to reach the same verdict on the same input, so a rule may import nothing and may not use floating-point numbers. Each call runs with a fixed budget of steps and a memory cap, and the interpreter’s version is pinned because its cost model is part of what devices must agree on.
<!-- ARCHITECTURE.md §L4 Rules -->

One set of rules is in use today: the chat rules, which check every decrypted chat entry for roles and size limits. The rule that only an author may edit or delete their own message lives in the chat’s data model, so a check never needs facts from other entries.
<!-- ARCHITECTURE.md §L4 Rules -->

## The chat app on top

The chat data model defines a small set of operations: text, edit, delete, react, receipt, profile and metadata. A deterministic reducer turns the ordered feed into what you see. Two other parts of it matter to people using the app.
<!-- ARCHITECTURE.md §L5 SDK and kits -->

- **One chat per person.** Two people can each start a one-to-one chat before their devices have met. The two spaces then show as one chat, and a message that turns up late can’t be placed before history the device had already seen.
- **Quiet alerts.** The chat layer decides what deserves an alert and hands the operating system an opaque alert with no names, text or IDs, which the app shows as one fixed sentence such as “New message”.
<!-- ARCHITECTURE.md §L5 SDK and kits, §L6 Host; RUNTIME_API.md §Direct conversations, §Shell alerts -->

Everything else a messenger needs maps onto the layers below. A one-to-one chat is a space with two members; a group chat adds admin and member roles. Receipts are entries in the feed. Typing is an ephemeral message. Offline delivery uses other members, keepers and carriers. Calls run as connections between members.
<!-- ARCHITECTURE.md §Messaging on these primitives -->

## The apps and the runtime

The runtime is one Rust component that holds a device’s identity, chats and connections, and offers the same commands to every host.
<!-- RUNTIME_API.md §Overview -->

The **earlier Mycel app**, the one in the October 2026 preview builds, wraps the runtime in a Tauri shell with a web interface. It is built for macOS, iPhone and iPad, Android, Windows and Linux, and switches to a phone layout when the window is narrow.
<!-- PLATFORMS.md intro; ARCHITECTURE.md §L6 Host; site-copy.md §Download -->

The **native apps** have a native interface on each platform: SwiftUI on Mac, iPhone and iPad, with an Apple Watch companion; a native Android app; and a GTK app on Linux. They reach the same Rust runtime through a native bridge that passes most commands straight to it. The runtime stays in charge of identity, chat IDs, delivery and permissions. They aren’t in a release yet.
<!-- NATIVE_PRODUCTION_ROADMAP.md §Implementation update, §What to keep ("The native bridge already delegates most commands to the shared node ... Keep Rust authoritative") -->

Two hosts have no interface of their own. `mycel serve` runs the runtime from a terminal behind a local HTTP API protected by a per-run token, for scripts and tests. `mycel keeper` runs a **keeper**: an always-on member with the Relay role that stores a chat’s encrypted data, checks headers and serves the data to members. It holds no keys. A chat can have several keepers, and losing one loses nothing. In the native apps a keeper appears as the **delivery device**.
<!-- ARCHITECTURE.md §L6 Host, §Keepers; SCREENS.md §8 ("Default keeper" → "Delivery device") -->

## Calls

Calls are a platform service built on the same connections. A call is a full mesh: each pair of people in it has its own connection, dialled straight to the other device’s key, so it uses every path the device has and can move between them mid-call. No server is involved. Each device sends to every other, so the runtime limits a call to 8 people; that limit has been tested on one computer, not yet on phones.
<!-- ARCHITECTURE.md §Calls; NATIVE_PRODUCTION_ROADMAP.md §Milestones, row 7 ("Qualify size before advertising a maximum") -->

Audio is Opus at 48 kHz in 20 ms frames, with error correction, sent at the rate each path allows: 32 kbps on a fast path down to 12 kbps over Bluetooth. Video is H.264 on its own low-priority streams, so it can never push the voice aside; Bluetooth and the mesh carry none. Mac and iPhone encode video in hardware. In the earlier app, Android, Windows and Linux capture and encode in the web view.
<!-- ARCHITECTURE.md §Audio, §Video -->

## Choices that shaped it

- **Mycel syncs envelopes, not Automerge’s own messages.** Every change has to pass the signature and permission checks before it is applied, and keepers have to validate data they can’t read. Automerge is the merge engine only.
- **Keys are per epoch, not per message.** A shared document keeps its full history, which doesn’t fit with per-message forward secrecy as Signal does it. Mycel limits what a stolen key opens with weekly reader keys and daily rotation instead.
- **The trust layer is Mycel’s own and small,** built only from standard, widely reviewed primitives, in preference to a library that hasn’t reached version 1.0.
- **Networking reuses QUIC and Iroh** for connections, multiplexing, path aggregation and relays, and adds a byte that labels each stream and a path selector.
- **No push service in the core.** Waking a suspended phone needs the phone maker’s push service, which needs a server. The earlier app has none. The native apps add an opt-in wake service, run by whoever operates the address built into the app, which never sees messages or chat names.
<!-- ARCHITECTURE.md §Design decisions; SCREENS.md §6 item 5; TRUST.md §10 Keys at rest -->

## Where it stands

Everything described above is built. The trust layer and its cryptography have had internal adversarial reviews and regression tests, not an independent audit. Bluetooth has run between a real iPhone and Macs; peer-to-peer Wi‑Fi, and Bluetooth and Wi‑Fi Direct on Linux, have run on emulated links only. Relaying between devices, and running without n0’s servers, have been tested between processes on one computer, not across real routers.
<!-- ARCHITECTURE.md §Status and limitations -->

Some limits are structural. Sync compares full lists of IDs, so its cost grows with the size of a chat. History is never compacted, so storage grows with it too. Everyone in a chat needs the same version while Mycel is in preview, because the format on the wire still changes.
<!-- ARCHITECTURE.md §Status and limitations (Scaling; Platforms and the app) -->

For the native apps, the roadmap’s next steps are sign-off on real phones, a stable identity for a person across their linked devices, and an independent security review before any public release.
<!-- NATIVE_PRODUCTION_ROADMAP.md §Implementation update, §Go or no-go -->
