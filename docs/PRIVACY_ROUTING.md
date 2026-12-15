# Privacy routing and metadata minimisation roadmap

Status: partially implemented — Phase 2 ships (2.2–2.4 implemented, 2.1
implemented broker-side with the client still on v1); Phase 3 is proposed.

This document specifies the post-Phase-1 designs for reducing metadata
visibility across Mycel's relays, wake service, and transport connections.
Phase 1 (sealed, bucket-padded DTN bundles in
`crates/mycel-net/src/sealed_bundle.rs` and encounter-history suppression under
`Gradient::Internet` in `crates/mycel-net/src/mesh/dtn.rs`) is implemented and
documented in [TRUST.md](TRUST.md) §8c.

Everything below follows Mycel's design rule: no custom cryptography — only
standard, widely reviewed primitives (`Ed25519`, `X25519`, `ML-KEM-768`,
`HKDF-SHA256`, `ChaCha20-Poly1305` inside HPKE, `BLAKE3`, `XChaCha20-Poly1305`,
and standard TLS 1.3).

## Phase 2: Independent incremental improvements (one PR each)

### 2.1 Anonymous wake tokens (`services/wake/`, `crates/mycel-native/`, `crates/mycel-crypto/`)

Status: partially implemented — the broker's v2 account paths and the token
primitives are in. Builds with a configured wake service still enroll and
wake through v1. Release 0.1.1 seals local registration preferences with the
device key when saved. It can read legacy preferences. A different identity
or damaged ciphertext leaves wake disabled. Disable the service before a
downgrade because an older build cannot read the sealed file. Standard
Android releases have no Firebase SDK or wake endpoint.

Today, `services/wake/broker.py` `/v1/request` and
`crates/mycel-native/src/wake.rs` store each enrolled device's `sign_pk`, its
platform push token, and an `allow` list of up to 2,048 approved contact
`sign_pk`s; every wake request reveals `(sender, recipient, time)` to the wake
operator.

The anonymous account scheme is implemented broker-side:

1. `WakeAccountKey` (`crates/mycel-crypto`) is a dedicated per-broker Ed25519
   keypair, unrelated to the device's `DeviceKeys` identity. A device registers
   `(account_pk, push_token)` via `POST /v2/account`, signed over
   `mycel/v2/os-wake-account`.
2. Per-contact capability tokens are derived, not random:
   `wake_token_derive(root, peer, generation)` (`BLAKE3` `derive_key`
   `mycel/v2/wake-token-derive`) from a per-broker secret `root`, so a contact
   can be re-tokened by bumping `generation`. The token travels over the normal
   end-to-end encrypted `mycel/2` sync channel (or sealed under the contact's
   `kex_pk`).
3. Instead of `allow: [SignPk]`, `POST /v2/account` op `grants` replaces the
   account's grant set with a list (≤ 2,048) of `wake_token_hash(token)` —
   `SHA-256(len("mycel/v2/wake-token") ‖ "mycel/v2/wake-token" ‖ token)`, so the
   Python broker verifies with stdlib `hashlib` rather than BLAKE3 — padded with
   `wake_dummy_hash(seed, index)` decoys to a fixed bucket size. Revoking a
   contact deletes its token hash from the list.
4. A sender wakes a contact via `POST /v2/wake` (or `POST /v2/call` for a
   sealed VoIP notice) with `{ "token": hex(tok), "box"?: sealed_voip_notice }`
   — no sender ID, no recipient `sign_pk`, no sender signature. The broker
   hashes `tok`, looks up the matching grant, enforces per-grant cooldowns
   (30 s wakes, 8 s calls) and a per-account cap of 300 pushes/hour, and
   delivers the OS push. It answers 202 whether or not the token matches, to
   avoid a grant-membership oracle.

This hides `sign_pk` identities from the wake operator and turns revocation
into a grant-list deletion. Remaining gaps: the native client still speaks v1,
so no deployed client uses the v2 path yet; because each contact holds a
distinct token, the operator can still link repeated wakes from the same
unnamed contact via its token hash (the `wake_dummy_hash` padding exists but
isn't wired into a client), and it still sees sender IP addresses on `POST`
(unless routed through an OHTTP relay or two-hop tunnel) and per-token wake
timestamps.

### 2.2 Hash-preimage DTN delivery receipts (`crates/mycel-net/src/mesh/dtn.rs`, `sealed_bundle.rs`, `receipts.rs`, `mesh/mod.rs`)

Status: implemented.

Instead of circulating a public Ed25519 signature `dtn::Receipt { id, dst, sig }`
through mesh summaries:

1. `MYCEL/DTN/3\0` (`sealed_bundle.rs`) places a 32-byte commitment
   `commit = BLAKE3("mycel/v2/dtn-receipt-commit", receipt_secret)` after the
   prefix (`"MYCEL/DTN/3\0" ‖ commit ‖ postcard(Lockbox)`), binds
   `src ‖ dst ‖ commit` into HKDF `info` (`mycel/v2/dtn-bundle`), and seals
   `receipt_secret` inside the padded lockbox (`Sealed { receipt_secret, inner }`)
   for both `Inner::Data` and `Inner::Return` (bucket sizes `3,232..205,985` B).
2. Outer `Offer` and `Bundle` carry `receipt: Option<Hash32>` (recomputed from
   the payload on `Custody::decode` reload rather than persisted separately),
   while `Summary` carries `preimages: Vec<[u8; 32]>` as a trailing wire field
   alongside legacy `receipts` for transition compatibility.
3. Upon accepting or terminally rejecting a `MYCEL/DTN/3\0` bundle, `dst` opens
   the lockbox, verifies `commit`, and releases `receipt_secret` into carrier
   summaries (never emitting a signed `dtn::Receipt`). Carriers verify
   `receipt_commit(&secret) == commit`, drop held and matching partial copies,
   and maintain a two-tier store (`matched_preimages` — entered only when
   clearing a bundle this carrier held, originated, or delivered locally — vs
   bounded per-neighbour FIFO `unmatched_preimages`) so bogus preimages or
   untrusted offers cannot evict genuine matches.
4. `crates/mycel-sim` `tier2/global.rs` models the same 32-byte `preimages` path
   without destination signatures.

Carriers and passive observers therefore gain no third-party signature proving
`dst` received a specific bundle (only `src` and `dst` learn `receipt_secret`).
Transition decoding of `MYCEL/DTN/2\0`, legacy `DtnPayload`, and signed
`dtn::Receipt`s remains intact until legacy peers phase out.

### 2.3 Post-quantum transport handshake (`vendor/iroh`, `crates/mycel-net/src/tls.rs`, `crates/mycel-net/Cargo.toml`)

Status: implemented.

`mycel-net` enables `pq-tls` by default (`iroh/tls-aws-lc-rs`, forwarded by
`mycel-node`, `mycel-native`, `mycel-cli`, and `mycel-host` with
`default-features = false` on internal `mycel-net` edges so `--no-default-features`
cleanly opts out for constrained packagers). `crates/mycel-net/src/tls.rs`
centralises `transport_crypto()` (preferring `X25519MLKEM768` before
`X25519`, `SECP256R1`, and `SECP384R1`), `install_default_crypto_provider()`, and
`endpoint_builder()`, with every endpoint routed through `endpoint_builder()` and
binaries installing the default provider at startup so both `ring` and
`aws-lc-rs` can coexist safely in the workspace. When talking to an older peer
or a relay/pkarr HTTPS server without ML-KEM, connections fall back to classical
`X25519` (while end-to-end QUIC traffic between two current builds over a relay
stays `X25519MLKEM768`). In `crates/mycel-native/src/wake.rs`, wake HTTPS
requests also use `transport_crypto()` when `pq-tls` is enabled. Full
cross-platform verification of `aws-lc-sys` across non-macOS targets remains
gated on green `apps.yml` and `native.yml` CI runs.

### 2.4 Direct-neighbour-only mesh display names (`crates/mycel-net/src/mesh/`)

Status: implemented.

- `sign_announce` in `crates/mycel-net/src/mesh/wire.rs` always signs an empty
  display name (`""`), keeping the v1 wire layout and `OGM_CTX` intact so
  current and earlier builds keep routing through each other without splitting
  the mesh.
- `Router::origin_name` and `Out::RouteUp.name` are removed from `core.rs`;
  `Inner::note_path` in `crates/mycel-net/src/lib.rs` fills
  `MeshRoute::via_name` from direct link discovery (`Inner::peers`).
- `Router::next_announce` in `crates/mycel-net/src/mesh/core.rs` coarsens
  origination sequence numbers to 60 s buckets shifted by a per-boot random
  phase (`SEQ_BUCKET_MS`), with Babel-style direct and relayed `SeqReq`
  catch-up (clamped to `SEQ_CATCHUP_SLACK_MS = 3 * SEQ_BUCKET_MS`) and
  bucket-aware route freshness margins (`SEQ_FRESH_SLACK_MS`).

## Phase 3: Hiding who talks to whom from relays

To prevent a relay (n0's `iroh-relay`, a device relay in `mesh/relay.rs`, or a
multi-hop mesh relay in `mesh/core.rs`) from seeing which two devices are
talking, two structural changes are required before multi-hop relaying can
provide real privacy: decoupling the transport connection key from the
long-term social identity `sign_pk`, and splitting relay trust across at least
two non-colluding hops.

### 3.1 Rotating connection keys (`EndpointId` separation)

Currently, `Node::spawn` passes `keys.seed()` directly to `iroh::Endpoint`, so
`EndpointId == sign_pk`.

1. On startup and every rotation period `P` (for example, 24 hours with
   jitter), each device generates a fresh ephemeral Ed25519 transport keypair
   `(E_sk, E_pk)` for its Iroh `Endpoint`, never reused across periods.
2. Inside the end-to-end encrypted `mycel/2` (and `mycel/call/1`) handshake,
   the initiator and responder exchange a signed binding:
   ```text
   EndpointBinding {
     sign_pk: SignPk,
     ephemeral_pk: SignPk, // E_pk
     period: u64,
     sig: Ed25519(sign_sk, "mycel/v1/endpoint-binding" ‖ E_pk ‖ period: u64 LE),
   }
   ```
   Because `EndpointBinding` is sent only inside the encrypted `mycel/2` stream
   after the TLS 1.3 handshake authenticates `E_pk`, relays and directories see
   only the rotating `E_pk`, never `sign_pk`, while peers verify that `E_pk` is
   authorised by `sign_pk` before accepting any `SpaceId` or `SyncMsg`.

### 3.2 Space-scoped rendezvous records (replacing public contact-relay lists)

Publishing `sign_pk -> {IP, relay_pk}` in a public DHT/DNS directory lets any
stranger track a user's relays and mobility. Instead, each active space can
publish rendezvous reachability under a standard Ed25519 keypair derived from
shared space secrets (requiring no custom Ed25519 scalar arithmetic):

```text
rv_seed = BLAKE3-derive_key("mycel/v1/rendezvous", epoch_key ‖ period: u64 LE)
rv_key  = Ed25519::from_seed(rv_seed)
```

Only current members of that epoch can derive `rv_key.public` to query the
pkarr/DHT slot and decrypt the encrypted rendezvous payload (containing current
`E_pk`s and relay or introduction handles, sealed under a key derived from
`epoch_key`). Doing the same for 1-to-1 contacts before a shared space exists
would require establishing a pairwise shared secret; today's contact codes
carry only `MemberKeys`, display name, and unsigned address hints.

### 3.3 Two-hop QUIC-in-QUIC circuits (MASQUE / `CONNECT-UDP` style)

Over existing `mycel/mesh/1` hop connections or internet relays:

```text
Alice (E_A) ──[QUIC hop 1]──▶ Guard R1 ──[QUIC hop 2]──▶ Exit/Rendezvous R2 ──[QUIC hop 3]──▶ Bob (E_B)
```

Alice establishes a hop to her Guard `R1` (chosen from non-contact relays with
ASN/subnet diversity, kept sticky for weeks to mitigate predecessor attacks)
and asks `R1` to open a `CONNECT-UDP`-style tunnel to `R2` carrying only an
opaque 4-byte `circuit_id` and AEAD-wrapped inner frames. `R1` sees `E_A` and
`R2`, never `E_B` (or `Bob`); `R2` sees `R1` and `E_B`, never `E_A` (or
`Alice`). Inside the circuit, Alice runs her normal end-to-end `mycel/2` or
`mycel/call/1` QUIC session, exposed to Iroh as a `CustomTransport` path.

Explicit engineering costs to account for:

- Two handshakes and an extra RTT: circuit creation adds a setup handshake and
  one relay hop RTT (about 30–150 ms) over single-hop relaying.
- QUIC-in-QUIC fragmentation: because inner end-to-end QUIC packets require at
  least `MIN_QUIC_MTU = 1200` bytes and outer headers plus AEAD add overhead,
  the outer transport must fragment 1,200-byte inner datagrams (the mesh frame
  layer in `crates/mycel-net/src/mesh/wire.rs` already implements 2-fragment
  splitting for `MIN_QUIC_MTU` payloads, doubling outer packet counts on lossy
  links).
- Direct-path opt-out: to preserve IP privacy, private-relay mode must suppress
  direct IP candidate announcements and hole-punching on `Endpoint` for
  untrusted peers or all peers.

### 3.4 Fundamental limits (no privacy theatre)

Even with rotating `E_pk`, space-scoped rendezvous records, and 2-hop
QUIC-in-QUIC circuits:

1. Without constant-rate cover traffic and mixnet delays (Sphinx + Loopix), an
   adversary observing both `Alice`'s ingress link and `Bob`'s egress link (a
   global passive adversary, or colluding `R1` and `R2`) can still correlate
   traffic bursts by packet timing and size.
2. Multi-hop relaying hides who talks to whom only among the set of users
   sharing those relays at that time. A small relay pool with few concurrent
   users offers weak anonymity against Sybil relays; meaningful anonymity
   requires either a large community relay pool or plugging in an external
   anonymity network (such as Arti/Tor or Nym) as an optional `CustomTransport`
   backend for internet traffic.
