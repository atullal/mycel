---
title: Security model
description: What Mycel protects against, how keys and membership work, post-quantum lockboxes, and what isn’t protected yet.
lede: What Mycel protects against, how keys and membership work, post-quantum lockboxes, and what isn’t protected yet.
summary: Mycel decides who may read and write a chat with no server to ask. Each device has its own keys. A chat’s membership is a graph of operations signed by its admins, which every device checks the same way. Content is encrypted under a key for the current period, an epoch, and that key is sealed to each member with a hybrid of X25519 and the post-quantum ML-KEM-768. Peer connections also prefer a hybrid post-quantum TLS handshake (`X25519MLKEM768`), falling back to X25519 for older builds. Removing someone always changes the key. Keys also change daily, and the keys others seal to are replaced weekly and deleted a month later, which limits what a stolen device key can open. Relays, carriers and delivery devices handle only ciphertext, but they can see which two devices are talking, when, and how much. Signatures are not yet post-quantum. **Mycel’s cryptography has not had an external review.** It uses only standard, widely reviewed primitives, and the design has been through internal adversarial reviews, but you should not rely on it for anything that must stay secret until an independent audit is done.
updated: 2026-12-11
based: TRUST.md, ARCHITECTURE.md and SCREENS.md
order: 3
---
<!-- summary moved to front matter -->
<!-- TRUST.md intro, §1, §2, §6, §8b, §10 -->

## What it protects against

The design names five kinds of adversary and what each must not be able to do.
<!-- TRUST.md §1 Adversaries defended against -->

- **Outsiders**, which includes everyone on the network, relays and keepers among them, must not read content, forge membership or forge content.
- **Keepers**, the storage devices that hold a chat’s data, may be curious or malicious. They can drop, delay or replay data, but can’t read it, forge it or make it valid.
- **Removed members** must not read what is written after the others learn of the removal, and must not get new writes accepted.
- **Members with fewer rights** stay within them: a reader can’t write, and a writer can’t change membership.
- **Malicious writers** can’t pose as other authors, rewrite others’ history or make devices disagree.
<!-- TRUST.md §1 Adversaries defended against -->

Some risks are left out by design. Admins are trusted with keys and could leak them. A removed member keeps what they already decrypted. A device that has been taken over can act as its member until someone removes it. Keepers can withhold data undetected; several keepers limit the damage. Metadata is visible, as set out below.
<!-- TRUST.md §1 Out of scope -->

## The building blocks

Mycel uses only standard primitives:

| Purpose | Primitive |
|---|---|
| Signatures and device identity | Ed25519, with strict verification |
| Sealing keys to a member | HPKE (RFC 9180) with the X-Wing hybrid KEM: X25519 and ML-KEM-768 |
| Encrypting content | XChaCha20-Poly1305 with a 192-bit random nonce |
| Hashing and IDs | BLAKE3 |
| Randomness | the operating system’s secure generator |
<!-- TRUST.md §2 -->

Every signature, key derivation and sealing operation carries a context string that no other use shares, so a signature made for one purpose can never be replayed as another. This also keeps Mycel’s signatures apart from the TLS signatures the network layer makes with the same key.
<!-- TRUST.md §2 Domain separation -->

## Device identity

A device’s identity is a 32-byte seed. Two key pairs are derived from it: an Ed25519 key for signing, whose public half is also the device’s network address, and an X-Wing key for receiving sealed secrets. The device signs its X-Wing public key with its Ed25519 key, so an attacker can’t swap in a different key while two people exchange codes, and nothing is ever sealed to a key without that signature.
<!-- TRUST.md §3 Device keys, Member keys -->

A contact code in its short form holds the signing key and the device’s signed name. The device that adds it fetches the full signed card on first contact and checks it against the key it was given; until then nothing is sealed to the new contact. Any network addresses in the code are unsigned hints, used only to find the device. In a one-to-one chat the native apps show a **safety code** that both people can compare, to check they have each other’s real keys.
<!-- TRUST.md §3 Contact codes; SCREENS.md §5 item 5; NATIVE_PRODUCTION_ROADMAP.md §Implementation update ("same verification fingerprint") -->

## Membership without a server

Each chat is a **space** whose membership is a graph of signed operations. Each operation names the operations its author had seen, and every device resolves the graph with the same algorithm. An operation is refused before it is stored if its signature fails, if it names more than 64 parents, or if no known operation ever added its author.
<!-- TRUST.md §4 Ops; ARCHITECTURE.md §L2 Trust -->

Members hold one of four roles in a fixed order: Relay, Reader, Writer, Admin. A keeper has the Relay role and holds no keys. Readers hold keys. Writers can also post and rotate keys. Admins can also change membership. No operation may leave a chat without an admin.
<!-- TRUST.md §4 Roles, Actions -->

Every operation is checked against the membership its author could see when making it. Every honest device therefore reaches the same verdict whatever order operations arrive in. Where revocations conflict, the rules are fixed: a removal wins over anything the removed member did at the same time, and when two admins remove each other at once, the one added earlier wins. A removed member can’t backdate new posts either. Each removal records the last post from that member the remover had seen, and anything later from that member is invalid.
<!-- TRUST.md §5 Algorithm, §7 Validity without decrypting (rule 5) -->

Nobody can block their own removal by flooding the graph: waiting operations are capped per author, and a ready removal skips the queue.
<!-- TRUST.md §5 Pending ops, §9b Hardening ("Revocation") -->

## Keys for each epoch

An **epoch** is one content key together with the members it was given to. A rotation creates a fresh random 256-bit key and seals it in a **lockbox** to each reader, and to nobody else: a rotation that leaves out a member, or includes a non-member, is invalid. Each recipient checks the key it unseals against a published commitment, so the person rotating can’t give some members a different key without being caught.
<!-- TRUST.md §4 Rotations and lockboxes, §6 -->

A writer always encrypts under the latest epoch whose readers are exactly the current members. If there is none, after people were added and removed at the same time, it rotates first. So no epoch shared with a removed member is used once the removal is known.
<!-- TRUST.md §6 Keyrings and the write epoch -->

::figure epochs "Figure 1. Removing someone always makes a new epoch key, sealed only to the people who remain."
<!-- TRUST.md §4 Rotations and lockboxes, §1 Out of scope -->

### Why the lockboxes are post-quantum

Keepers store lockboxes for years, which makes them the target for someone who records traffic now and hopes to decrypt it with a quantum computer later. So every lockbox uses X-Wing: the shared secret comes from both X25519 and ML-KEM-768, and a lockbox stays sealed unless both are broken. ML-KEM is the newer and less studied of the two, and its Rust implementation is young; the hybrid means a flaw in it costs nothing today.
<!-- TRUST.md §2 Hybrid post-quantum lockboxes, §10 Post-quantum only in part -->

The cost is size. A lockbox holding an epoch key is 1,168 bytes, against 80 with X25519 alone, so a rotation costs about 1.2 kB per reader. That is fine up to a few hundred members. A rotation can carry at most 1,024 lockboxes, so a chat with more readers than that can’t rotate.
<!-- TRUST.md §2 (sizes table), §10 Scale, §10 Protocol bounds -->

## Forward secrecy in windows

A shared document keeps its full history, so Mycel can’t throw away each message’s key after use as Signal does. It limits what a stolen key opens in other ways.
<!-- ARCHITECTURE.md §Design decisions; TRUST.md §10 Forward secrecy in windows -->

- **Reader keys.** In each chat, a device publishes a random X-Wing key that is not derived from its seed, and others seal its lockboxes to that key. It publishes a new one every 7 days. A replaced key is kept for 30 days of running time, because someone who hasn’t seen the new one may still seal to the old, and then deleted.
- **Daily rotation.** A writer rotates the epoch on its next post once it has held the current key for 24 hours, plus up to 6 hours of random delay so that writers don’t all rotate at once.
- **A sealed keyring.** Epoch keys a device has opened are kept in its database, sealed under a key derived from the seed and bound to that chat. A copy of the database without the seed opens nothing.
<!-- TRUST.md §6 Forward secrecy -->

What a stolen key opens depends on what else the attacker has:

- the seed alone, with every encrypted message ever stored anywhere, opens only lockboxes sealed to the seed’s own key: what a member was given when it joined, and what was written until the first rotation after its first reader key, at most about 30 hours of an active chat;
- the seed and a copy of the device’s database opens everything that device has read, plus about the last 37 days of what was sealed to reader keys it still holds;
- the unlocked device itself has everything it can read, and nothing here protects against that.
<!-- TRUST.md §6 What a stolen key opens, What reader keys do not give -->

Someone with the seed can also act as the device, and publish reader keys of their own for others to seal to, until the device is removed. Reader keys only protect what was sealed before the theft.
<!-- TRUST.md §6 What reader keys do not give -->

The schedule has a cost of its own. If a device loses its storage, or a sender was out of touch for over 30 days and sealed to a reader key since deleted, that device can never read the epoch in question. It says so in the graph and the chat moves to a new epoch, so only that stretch is lost.
<!-- TRUST.md §6 When a lockbox cannot be opened, §10 A lost reader key loses its epochs -->

## Messages and files

Each message or change travels in an envelope encrypted with XChaCha20-Poly1305 under the epoch key and signed by its author. Whether an envelope is valid can be decided without decrypting it: the signature, the author’s role and epoch in the membership the author saw, the removal cut-off, and the author’s numbered chain of envelopes. So keepers, which can’t read anything, still refuse writes from people who weren’t allowed to make them.
<!-- TRUST.md §7 Envelope format, Validity without decrypting -->

Members make further checks after decrypting: the author can’t write as someone else, a change must be consistent with the history it declares, and size and expansion limits are checked before anything is parsed, so a small compressed change can’t unfold into an enormous one.
<!-- TRUST.md §7 Checks after decrypting -->

Files are trees of small pieces, each sealed separately and named by the hash of its ciphertext. A receiver checks every piece as it arrives, so a device that sends wrong bytes is caught at that piece and dropped. A **private** file, the default, is sealed with keys derived from a fresh random secret, so the same file sent twice shares nothing. A **public** file, an option in the preview builds, is sealed with keys derived from its own content. That lets devices store and send it once, but anyone who already has the same file can check whether a device holds it, and someone who knows most of a file can test guesses at the rest.
<!-- TRUST.md §7c Private and public files, Fetching, serving and pushing nodes; USER_GUIDE.md §Choose private or public for each file -->

## On the wire

Devices talk over QUIC connections with TLS 1.3 (preferring hybrid post-quantum `X25519MLKEM768` between current builds, with classical fallback for older peers), and each end is authenticated by its device key. Everything received is checked by the receiver; nothing is trusted because of who sent it. A device serves a chat only to its current members, and a removed device is sent the removal and nothing else.
<!-- TRUST.md §8 Transport rules, The mycel/2 protocol -->

Strangers are kept at a distance. A chat started by someone who isn’t a contact arrives as a message request, and until it is accepted the device sends nothing back and accepts no files from it. A stranger can have at most 32 pending requests, and when strangers fill all 256 places the sender with the most pending loses its oldest first. Blocked devices are refused at the network layer. Every peer’s memory use is capped, and devices that share nothing with you draw from a separate pool, so a crowd of new keys can’t push out the people you talk to.
<!-- TRUST.md §8 (Invitations), §8d Message requests, Streams and frame memory, §9b Hardening ("Strangers") -->

## What machines in between can see

Mesh relays, device relays, gateways and carriers forward traffic that is encrypted end to end. They can’t read it, change it, pose as either end or fake a delivery receipt. They do see metadata: which two devices, when, and how much, and, for a relay over the internet, the client’s IP address. Keepers see member keys, which member wrote each envelope, sizes and timing. A relay can drop traffic, and one that lies about its cost can attract traffic and then drop it. Mycel limits that with several routes through different neighbours, by distrusting neighbours that claim impossible costs, and by noticing when acknowledgements stop coming back.
<!-- TRUST.md §8b, §8c; ARCHITECTURE.md §Security -->

Current builds seal carried messages a second time, to the recipient’s key, and pad them to one of five fixed sizes, from about 3 KB to 200 KB. A carrier sees which device a bundle is from and for, its size and when it moves. It can’t see which chat the bundle belongs to, who is in that chat or anything about the messages inside, and clearing a bundle uses an unsigned 32-byte receipt secret rather than a public signature from the recipient. Return delivery receipts for the sender travel sealed and padded the same way, though a receipt’s small size and its timing, shortly after delivery, usually give it away. Until February 2027, older receivers can’t open these bundles and catch up over a live connection instead, while older carriers ignore preimage receipts and hold delivered bundles until expiry.
<!-- TRUST.md §8c Store-and-forward carriers, §1 summary; ROUTING.md §Store-and-forward -->

Devices don’t announce whom they have met. A nearby device learns how likely yours is to reach someone only by asking about that person’s key.
<!-- TRUST.md §8c Store-and-forward carriers, §10 Metadata; ROUTING.md §Summaries -->

A device with no relay server lists the devices it relays through in its public record. It picks them from its contacts, chat members and keepers, so the record hints at some of the devices it knows.
<!-- TRUST.md §10 Metadata -->

There is no onion routing or cover traffic, which would cost too much bandwidth on Bluetooth, so Mycel doesn’t hide which two devices are talking.
<!-- TRUST.md §8b Limits of mesh relaying -->

## Keys on the device

Where the key lives depends on the platform. iPhone keeps the device key in a Keychain item that stays on that device. The native Android app encrypts its seed under an Android Keystore key. A signed Mac app can use the Data Protection Keychain. On Linux the native app can move the identity into the desktop’s keyring. Profiles kept as files rely on the operating system’s file permissions.
<!-- TRUST.md §10 Keys at rest -->

The native apps add two features here. An **encrypted backup** holds the identity, the history and the files you include; whoever has the backup and its separate recovery key can act as that device. **Linked devices** each get their own key, which can be revoked separately. Revoking one changes what it can read from then on, once membership and keys have updated; what it already decrypted stays with it.
<!-- TRUST.md §10 Keys at rest; RUNTIME_API.md §Native profile, carrier and keeper commands -->

The opt-in wake service in the native apps sees the device’s push token, its public ID, which contacts may wake it, and when. A contact can trigger a wake. Incoming-call data is sealed for the intended device.
<!-- TRUST.md §10 Keys at rest; SCREENS.md §6 item 5 -->

## What isn’t protected

- **No external review.** The design and code have had internal adversarial reviews with regression tests, not an independent cryptographic audit.
- **Signatures aren’t post-quantum.** Someone with a working quantum computer could forge membership changes and messages from then on. A forgery needs the quantum computer at the time of the attack, not later.
- **Older builds still fall back to classical X25519 TLS.** Current builds prefer hybrid post-quantum `X25519MLKEM768` end to end between peers (including through relays); classical TLS is used only with older peers, `--no-default-features` builds, or HTTPS servers without ML-KEM, and messages and lockboxes inside stay protected by their own encryption.
- **Metadata is visible** to keepers, relays, gateways and carriers, and the network sees IP addresses and local device names. There is no anonymity.
- **Forward secrecy is per epoch, not per message.** Anyone with an epoch key reads every message under it.
- **Downloaded files are stored decrypted** in the app’s folder, and most of the local database other than keys is not encrypted.
- **No app lock** and no hiding of the app in the app switcher.
- **In the preview builds, one device is one member**, with no recovery if the key is lost.
<!-- TRUST.md §10 No external review, Post-quantum only in part, Metadata, Forward secrecy in windows, Keys at rest, One device per member -->

## How it is checked

Every attack raised in the internal reviews has a regression test, from forged admin operations to file names that try to escape the download folder. The security test suites run on every pull request with no retries, so a regression stays a failure, and a daily job checks every dependency against new security advisories.
<!-- TRUST.md §9 Running the checks, §9b Hardening; TESTING.md §Security regressions -->

Before the native apps are released, the roadmap calls for an independent review of identity, membership, key rotation, delivery receipts, metadata, linked devices and recovery.
<!-- NATIVE_PRODUCTION_ROADMAP.md §Privacy, identity and migration ("Commission an independent review") -->
