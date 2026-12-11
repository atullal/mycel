# Take Mycel from a working native messenger to a production release

Act as Mycel’s lead engineer and product designer. Produce an implementation-ready plan for an open-source messenger that someone accustomed to WhatsApp, Signal, or Telegram could use every day. Start in planning mode. Inspect the checkout, run relevant existing checks, and return the plan for review. Implementation and public release are separate decisions.

## Start with the actual product

Use the working tree at `/Users/atullal/Projects/ideation/mycel-main`, on `native/apple-chats` at handoff. It contains uncommitted and untracked native clients. A fresh clone of main misses this work. Read `AGENTS.md`, `apps/README.md`, the root README’s Status section, and the architecture, runtime API, trust, platform and testing docs. Trace representative actions from the native UI through `crates/mycel-native` and `crates/mycel-node` to a second peer. Compare the native clients with `apps/host` and `apps/messaging` to find capabilities worth bringing forward. When docs and behavior disagree, record both and identify the check that resolves it.

Mycel lets friends chat over local Wi-Fi, connect across the internet, or let nearby devices carry encrypted messages until delivery is possible. Someone sending “I’m outside” should only need to know whom they’re messaging, whether the message arrived, and what they can do if it hasn’t. Keep peer, relay, gateway, keeper, carrier, and file-holder terminology in optional diagnostics. Document which roles a device can actually perform given connectivity, OS limits, permissions, battery and storage.

## Preserve the decisions already made

- Use the approved **Recent Chats** design in Paper. Preserve the illustrated portraits, prominent search, clear conversation hierarchy, and mostly black-and-white controls. Use the running apps and paired screenshots to compare changes. The local screenshot folder is `/Users/atullal/.codex/visualizations/2026/12/03/01a23964-1015-7603-830d-f7c2c2a1e4c8/mycel-native`.
- Keep native SwiftUI/AppKit/UIKit on Apple, native Android, and GTK on Linux, with one Rust messaging core. Target iPhone, iPad, Mac, Android and Linux. Give the paired Apple Watch an intentional subset covering recents, reading and replies. Respect native navigation, keyboards, share sheets, camera permissions, accessibility, and window sizes.
- Make it easy to **share an invite link, scan a compact QR, or copy and paste a compact Mycel code**. Preserve older invites, confirm the friend before saving, and handle offline contacts. Verify the public HTTPS invite on an installed device and a device without Mycel. Its landing page was returning 404 at handoff. Mac has a visible **My QR code** action. Return sends, Shift-Return inserts a newline at the cursor, and Command-Return also sends.

## Define and prioritize feature completeness

Build a **feature-by-platform matrix**. For each meaningful user action, identify the current native entry point, shared-core or legacy support, evidence, gaps, and proposed release milestone. Distinguish a real-device demonstration from a simulator result, code inspection, or an untested claim. Use named test cases, paths and commands. Where competitor behavior matters, check official product documentation.

Cover the following workflows in the matrix.

1. **Joining and identity.** First launch, profile, invitations, message requests, verification, blocking, lost devices, secure device linking, revocation, backup, recovery and history transfer. Today each installation has its own identity. Specify what happens to contacts and history when a user replaces a phone or upgrades from the older client.
2. **Daily messaging.** Direct chats, groups and membership changes, replies, reactions, edits, deletion, forwarding, mentions, drafts, typing indicators, unread counts, receipts, full-history search, mute, pin, archive and disappearing messages. Define behavior when devices disagree, reconnect, or receive updates out of order.
3. **Media and calls.** Camera and photo library, files, captions, previews, voice notes and playback, transfer progress, cancellation and resume. Include one-to-one and group voice/video, incoming calls while locked, missed calls, audio routing, permission denial and Wi-Fi/cellular handoff.
4. **Reachability and privacy.** Local-only use, internet traversal and relays, mesh and store-and-forward delivery, offline queues, retries, duplicate suppression and device storage limits. Explain how delivery indicators are earned. Evaluate APNs, FCM and platform alternatives for suspended apps, including metadata exposure, user choice, operating costs and behavior without push.
5. **Broader feature parity.** Explicitly assess channels and broadcasts, stories or status, stickers, polls, bots, and large communities. Assign each a release milestone or identify the product decision it needs. Keep everyday chat simple as the feature set grows.

## Return a plan the next engineer can execute

- Lead with the **release verdict and the highest-impact gaps**, backed by evidence. Identify what can be reused, what needs native UI, and what requires protocol or product work.
- Sequence milestones around complete user journeys. For each, give dependencies, affected components, platform differences, acceptance tests, risks, and effort ranges with assumptions. Make the first implementation milestone small enough to ship and specify its first three engineering tasks. For example, two first-time users on an iPhone and Android phone should be able to scan an invite, confirm each other, exchange a message, and find it after restarting.
- Include a real-device test matrix and measurable release gates. Cover cross-platform messaging, actual camera scans, background and locked states, denied permissions, process death, airplane mode, different routers, interrupted transfers, cross-version upgrades, screen readers, large text, latency, battery and storage. Set proposed targets separately from measured results.
- Include threat-model review and independent review of the cryptography and trust layer, key storage, privacy-safe diagnostics, CI, migration and rollback, signing, distribution, updates, and release support. For dependencies on an operator, reviewer, credential, entitlement or service, identify the owner and evidence needed.
- Finish with a **go/no-go checklist** and the few decisions only the product owner needs to make. Give a recommendation and the tradeoff for each. Define “done” in terms a tester can demonstrate between real devices. A polished screen, a passing build, and a message appearing only on the sender’s device each prove different things.
