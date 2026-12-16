<p align="center">
  <a href="https://mycel-chat.com/">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="design/brand/lockup-black-96@3x.png">
      <img src="design/brand/lockup-light-40@3x.png" alt="Mycel" width="266" height="96">
    </picture>
  </a>
</p>
<p align="center">Private messaging with or without the internet.</p>
<p align="center">
  <a href="https://mycel-chat.com/#download">Download</a> ·
  <a href="docs/USER_GUIDE.md">User guide</a> ·
  <a href="docs/ARCHITECTURE.md">Architecture</a> ·
  <a href="https://github.com/mycel-org/mycel/discussions">Discussions</a> ·
  <a href="CONTRIBUTING.md">Contribute</a>
</p>
<p align="center">
  <a href="https://github.com/mycel-org/mycel/actions/workflows/ci.yml"><img src="https://github.com/mycel-org/mycel/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
  <a href="#licence"><img src="https://img.shields.io/badge/licence-MIT%20or%20Apache--2.0-2d5e4b" alt="Licence: MIT or Apache-2.0"></a>
</p>

Mycel is an end-to-end encrypted messenger that is not tied to one kind of
network. Two devices talk over whatever connects them, whether that is
Wi-Fi, a cable, Bluetooth or the internet, and a conversation moves between
those links as they come and go. When there is no direct link, other Mycel
devices can pass a message along over several hops or hold an encrypted
copy until a later encounter. Delivery depends on a route opening and
confirmation getting back from the recipient.

> [!WARNING]
> Mycel is in beta. Its cryptography and trust layer have not had an
> independent audit. Use it for non-sensitive conversations.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/mac-chat-info-dark.png">
    <img src="docs/screenshots/mac-chat-info-light.png" width="840" alt="Mycel on Mac with the chat list, a conversation with Sol and the Chat info panel open.">
  </picture>
  <br>
  <sub>Mycel 0.1.1 beta on Mac</sub>
</p>

## What it does

- Start a chat with a QR code or invitation. Review requests from new
  people. Send text, voice messages and files, or make a call.
- Use every link a device has: the local network, peer-to-peer Wi-Fi on
  Apple devices, Bluetooth, other network interfaces and the internet.
  [How devices reach each other](docs/USER_GUIDE.md#how-devices-reach-each-other)
  lists them and says which have run on real hardware.
- [Link devices you own](docs/USER_GUIDE.md#link-devices-or-move-a-profile).
  The 0.1.1 downloads support selected groups. In current source builds,
  both devices can also approve sharing chat text and personal notes.
  Replies in a copied chat go through its original device when it reconnects.
- Back up a profile locally and keep the recovery key separately. You
  need both to restore your identity and the history in the backup.
- Choose **Local only** to restrict Mycel to local routes. Internet mode
  can use public lookup and relay services. Devices helping with delivery
  may see identifiers, timing and traffic volume. See [app privacy](https://mycel-chat.com/app-privacy/).
- Verify signed chat membership on each device. Removing a member changes
  the chat key. The [security specification](docs/TRUST.md) describes the
  hybrid key exchange and its limits.

## Install

[Download the native beta](https://mycel-chat.com/#download) for macOS 14+
(Intel or Apple silicon), Android 8+ (arm64) or Ubuntu 24.04 (x86-64).
Compare your file with the **SHA-256 checksums** linked below the installers.

Version 0.1.0 may show your name to nearby devices. In 0.1.1, nearby name
sharing starts off. Start with the [user guide](docs/USER_GUIDE.md) or
[get help](https://mycel-chat.com/support/) with setup, linking and recovery.

There is no public iPhone, iPad or Apple Watch install link yet. Windows
uses the original Tauri client. Keep your existing profile when
[moving to a native app](apps/README.md).

## Build from source

Follow the [native build guide](apps/README.md) for the platform SDKs,
signing and packaging commands. The Apple Watch companion reads recent
chats and queues replies through a paired iPhone.

For the command-line node and browser interface, install Rust through
rustup, Node.js 22.18 or later and the [build dependencies](CONTRIBUTING.md).

```sh
npm ci && npm run build
cargo build -p mycel-cli
./target/debug/mycel serve --name Alice     # http://127.0.0.1:7777
```

Use `npm run dev` for a browser demo with simulated people. Run the
core and web tests from the repository root.

```sh
cargo test --workspace --exclude mycel-host
npm test
```

[Testing](docs/TESTING.md) explains how to run the checks locally.

## How it is put together

The clients share a Rust runtime. [Iroh](https://iroh.computer) connects
devices by public key over multipath QUIC.

| Layer | Crates | What it does |
|---|---|---|
| Native apps | `apps/apple`, `apps/android`, `apps/linux`, `mycel-native` | SwiftUI, Android Views and GTK 4 clients and the Rust bridge |
| Original client | `apps/messaging`, `apps/host` | React messaging interface and Tauri host |
| SDK | `packages/sdk`, `mycel-kit-chat` | the TypeScript client and the chat data model |
| Rules | `mycel-rules`, `rules/` | validation rules compiled to WebAssembly, run the same on every device |
| Data and sync | `mycel-sync` | signed, encrypted changes; documents and ordered feeds |
| Trust | `mycel-trust`, `mycel-crypto` | signed membership, keys and their rotation |
| Network | `mycel-net`, `mycel-link-*` | connections, discovery, the mesh, store-and-forward |
| Calls | `mycel-call`, `mycel-video` | voice and video over the same connections |
| Runtime | `mycel-node`, `mycel-cli` | storage, identity, the API that apps use |

`mycel-sim` runs real nodes over emulated radios and up to ten thousand
virtual devices in virtual time; `bench/` compares store-and-forward delivery
with the routers of The ONE simulator on real contact traces.
[Architecture](docs/ARCHITECTURE.md) explains each layer and the reasons
behind the design.

## Documentation

Start with the [documentation index](docs/README.md) or one of these guides.

| | |
|---|---|
| [User guide](docs/USER_GUIDE.md) | installing and using the app |
| [Architecture](docs/ARCHITECTURE.md) | how Mycel is built and why |
| [Security specification](docs/TRUST.md) | what is defended, how, and what is not |
| [Runtime API](docs/RUNTIME_API.md) | the API an app uses |
| [Configuration](docs/CONFIGURATION.md) | every setting |

## Status

[Mycel 0.1.1 beta](https://github.com/mycel-org/mycel/releases/tag/native-beta-2026-12-14.1)
is available for Mac, Ubuntu and Android. The Mac disk image is notarised.
The iOS package remains private.

- In 0.1.1, **Message yourself** saves notes and files in one profile.
  Nearby name sharing starts off. **Help deliver messages for others**
  starts on where supported and respects saved choices. In 0.1.0,
  carrying messages is opt-in.
- Mixed-version tests covered text and group membership. Creating and
  accepting a group invitation code both require 0.1.1. See the
  [roadmap](docs/NATIVE_PRODUCTION_ROADMAP.md) for test limits.
- Phone background delivery depends on the OS, permissions and the
  [optional wake service](services/wake/README.md). You may need to reopen
  Mycel. Physical device and network testing remains incomplete.

## Contributing

Contributions are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) explains how to
set up, which checks to run and how changes land. The
[Code of Conduct](CODE_OF_CONDUCT.md) applies to everyone taking part.

## Security

Report vulnerabilities privately, as [SECURITY.md](SECURITY.md) describes,
and not in public issues.

## Licence

Licensed under either the [Apache License, Version 2.0](LICENSE-APACHE) or
the [MIT licence](LICENSE-MIT), at your option. Vendored and bundled
third-party components keep their own licences, listed in
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

Unless you explicitly state otherwise, any contribution you intentionally
submit for inclusion in Mycel, as defined in the Apache-2.0 licence, is dual
licensed as above, without any additional terms or conditions.
