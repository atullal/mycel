---
title: Testing and performance
description: How Mycel is tested, what the simulator found at scale, and how its delivery code compares with reference routers.
lede: How Mycel is tested, what the simulator found at scale, and how its delivery code compares with reference routers.
summary: Mycel is tested at three levels. Automated tests start real Mycel nodes that speak real QUIC to each other over loopback or over in-memory links that stand in for radios, and they run on Linux, macOS and Windows for every change. A simulator runs the real routing and delivery code for up to 10,003 devices on a virtual clock, and real nodes over emulated radios in real time. A benchmark replays recorded Bluetooth contacts between people through Mycel’s delivery code and through the reference routers of The ONE, a standard simulator for such networks. Among the results: calls with under 100 ms from mouth to ear on a fast link, a gigabyte file in 21 seconds on a local network, 100% delivery between Bluetooth-only phones on two continents in simulation, and more messages delivered than the best reference router on most contact traces at a fraction of the transmissions. All of it was measured on one Mac, on emulated links or loopback. None of it comes from phones in the field, and passing tests are not a security audit.
updated: 2026-12-11
based: TESTING.md, SIMULATION.md and BENCHMARKS.md
order: 4
---
<!-- summary moved to front matter -->
<!-- TESTING.md intro, §What the tests run on; SIMULATION.md §1; BENCHMARKS.md §1 -->

## How to read these numbers

Unless a section says otherwise, the hardware figures come from one Mac with 18 cores and 24 GB of memory. Most tests use emulated links: one kind is a single link with a set rate and latency that a test can cut and restore; the other is a shared medium with positions, range, rate, delay, jitter and loss. An emulated link can pose as any medium, so switching between radios is tested without the radios.
<!-- TESTING.md §Manual and hardware test results, §What the tests run on -->

The only automated tests that contact outside services, n0’s servers and the public DHT, are two that are switched off by default. What has run on real hardware is short: the app on Macs on a local network; Bluetooth between a real iPhone and Macs; and an iPhone discovering and being discovered on a local network.
<!-- TESTING.md §What the tests run on, §Real hardware -->

## What runs on every change

Continuous integration runs on every pull request and every push to the main branch. It checks formatting and lints with warnings treated as errors on Linux, macOS and Windows, and runs the core test suites on all three. Timing tests can miss their deadlines on small CI machines, so a failed test is rerun up to twice and reported as flaky if it then passes; a test that fails three times fails the build. The security suites are the exception: they run with no retries, so a security regression stays a failure.
<!-- TESTING.md §What CI runs, §Tests, §Security regressions -->

CI also builds the documentation, the WebAssembly rules and the web interface, checks dependencies against security advisories, licences and sources and checks spelling. A separate job checks the dependencies against new advisories every day.
<!-- TESTING.md §CI jobs and their local commands, §Other workflows -->

The suites cover each layer:

- **Cryptography**: tampered, truncated or misdirected input is refused, key derivations stay fixed, and the post-quantum lockboxes refuse the older format.
- **Membership**: every device computes the same members and keys in any delivery order, and operations from removed or unauthorised members never take effect.
- **Sync**: copies converge whatever the delivery order, roles hold everywhere, and hostile changes are bounded before they are parsed.
- **Network**: real nodes find each other, sync and move files over whatever links exist, directly or through other devices, and a peer can’t make a node hold unbounded memory or disk.
- **Calls**: calls set up, carry audio and video, follow the path, end correctly, and can’t be rung or joined from outside the chat.
- **The runtime**: the whole messaging interface works end to end on real storage across restarts, and strangers, blocked devices and hostile files stay out.
<!-- TESTING.md §Automated tests by crate -->

## Calls

Two devices on one computer, with test tones in place of microphones, ran a 10-second call. Ringing started 0.10 s after the call was placed, and both sides were talking at 0.11 s. Each sent and received 509 audio frames and lost none, at 32 kbps with about 1 ms of jitter. Each process used 41 MB of memory. In a separate latency test, a tone took 160 ms to go out and come back, about 80 ms from mouth to ear each way, including both test devices’ 10 ms buffers.
<!-- TESTING.md §Two devices driven over the HTTP API -->

Integration tests between real nodes measured:
<!-- TESTING.md §Integration tests -->

| What | Result |
|---|---|
| Ring to active | about 105 ms |
| Mouth to ear over loopback | 75–95 ms, no loss |
| Fast link cut; call moves to a Bluetooth-like link (20 KB/s) | moved after about 5.8 s |
| The same call on that link | 12 kbps, about 160 ms mouth to ear |
| Call through a mesh relay, no direct link | 0% loss, about 95 ms |
<!-- TESTING.md §Integration tests -->

In group call tests, four people were rung and three answered; the three-way call was up about 105 ms after the first press, and voices arrived in 80–100 ms. A late joiner connected to all three in about 52 ms. The person who started the call left and the others carried on. An outsider who knew the call’s ID was refused, and a member removed mid-call couldn’t rejoin and wasn’t heard.
<!-- TESTING.md §Group calls -->

The runtime limits a call to 8 people, because each device sends its voice to every other. It has been tested on one computer, not yet on phones.
<!-- RUNTIME_API.md §Call rules; TESTING.md §Group calls; NATIVE_PRODUCTION_ROADMAP.md §Milestones, row 7 ("Qualify size before advertising a maximum") -->

## Messages and files

On one connection reused between two devices, a message took 11–20 ms from send to visible on the other device, with a median of 12 ms. Before connections were reused it took a median of 94 ms. A first sync including the connection handshake took 24–37 ms; later syncs took 2.0–4.0 ms.
<!-- TESTING.md §Two devices on one computer, §Connection reuse -->

Large files were sent between two devices and checked byte for byte:
<!-- TESTING.md §Large attachments -->

| File | Network | Fetch and decrypt | Peak memory per device |
|---|---|---|---|
| 200 MiB | loopback | 6 s | 42 MB and 40 MB |
| 1 GiB | local network | 21 s | 42 MB and 39 MB |
<!-- TESTING.md §Large attachments -->

Memory stays near 40 MB whatever the file size, because files are encrypted and decrypted in pieces. In the app’s interface, a 300 MB file was delivered in about 7 s and downloaded in about 5 s. When a file came from three sources at once, each on its own 4 MB/s link, the download ran at 9.4–9.7 MB/s, 2.6 times one source, and finished when one source shut down a third of the way through.
<!-- TESTING.md §Large attachments, §Multi-source download; ARCHITECTURE.md §Attachments -->

## Paths, the mesh and gateways

Two 10 MB/s links carried one stream at 16.0–16.5 MB/s, 1.91–1.97 times one link. Adding a 20 KB/s Bluetooth-like link to a fast one changed nothing: Bluetooth stayed a backup and carried no bytes. When one of two links was cut, the live one took over after about 5 s.
<!-- TESTING.md §Aggregation -->

Through the mesh, two devices with no direct link synced through a third device that belonged to nothing they shared, and every relayed byte was inspected to confirm no plaintext crossed it. Two separate relays carried 1.8–1.9 times one relay, and the transfer survived one relay leaving. A route healed over a longer path about 5 s after the middle device left.
<!-- TESTING.md §Mesh relaying -->

On a virtual clock, routes across a new link were learnt in 0.4 s at 2 hops and 1.4 s at up to 8 hops; a dead route stopped being used 25 ms after the link dropped; and a ring healed around a cut in 0.6 s. Across 60 link failures in a 30-device mesh carrying traffic, no packet or route ever looped.
<!-- TESTING.md §Global routing and store-and-forward; ROUTING.md §Convergence and loops -->

A device with only Bluetooth, three Bluetooth hops from its gateway, synced with a device behind another gateway in 0.58 s, and a test-tone call along that route had an 84 ms round trip, about 137 ms from mouth to ear, and no loss. Two devices behind routers synced through a third device with no relay server; the first sync took 5 ms once the relay was set up.
<!-- TESTING.md §Global routing and store-and-forward -->

## The simulator

The simulator answers one question at scale: does a message from a Bluetooth-only phone in the US reach a Bluetooth-only phone in Europe, and does it take the fastest path that existed? It works in two tiers.
<!-- SIMULATION.md §1 -->

::figure simulator "Figure 1. The two tiers of the simulator share the same link models, and both are measured against the fastest path that was physically possible."
<!-- SIMULATION.md §2.1, §2.2, §2.4, §2.7 -->

**Tier 1** runs real Mycel nodes in one process over emulated media, in real time. A node costs about 2–2.5 MB and 1% of a core; 500 nodes were measured on one Mac. **Tier 2** runs the real routing core and delivery code on a virtual clock, with the network modelled around them, including the internet’s geography, NAT and relays. It processes about 1.1 million events a second on one core. For each delivered message, both tiers divide the time taken by the fastest path that was physically possible, worked out afterwards from the full record of who could reach whom and when.
<!-- SIMULATION.md §2.1, §2.2, §2.4 -->

Headline results, for seed 1:
<!-- SIMULATION.md §1 -->

| Scenario | Result |
|---|---|
| US to Europe, Bluetooth-only phones, tier 2 | 100% delivered, 95th-percentile latency 0.725 s |
| The same with real nodes, tier 1 | 100% delivered, 95th percentile 0.805 s; a call set up in 1.63 s over the mesh |
| 2,002 devices on six continents | 100% delivered; first message to a stranger 0.741 s and later messages 0.210 s at the 95th percentile; 515 bytes a second of control traffic per device |
| 2,000 Bluetooth-only phones | route announcements cost 3.4 kB/s per device, 8.4% of one Bluetooth radio, and every sampled pair within 8 hops had a route |
| A conference hall of 100 seats, Bluetooth and peer-to-peer Wi‑Fi, no Wi‑Fi network | 100% delivered, 95th percentile 1.10 s |
| An internet shutdown, mesh only, people walking (seeds 1–4) | a call between two walkers was heard every time, with no loss |
<!-- SIMULATION.md §1, §3.1, §3.2 -->

**Adversaries.** Fifteen devices in a crowd of 300 posed as perfect relays and dropped everything. Before a fix, they took delivery down to 82%. Mycel now distrusts a neighbour that claims a cost no honest relay could report, and delivery is back to 100%. A flood of announcements, replayed announcements and a fake gateway also leave delivery at 100%. Liars that claim believable costs are harder: with end-to-end feedback, delivery is 94% at seed 1, but 76% at seed 2 and 87% at seed 3. That is an open problem, and signed route attestations are planned for the next protocol version.
<!-- SIMULATION.md §1, Fixed 20, Fixed 21, Open 15; ROUTING.md §Black holes -->

**A disaster zone** with no infrastructure and people walking between camps delivered a mean of 80.0% of messages over seeds 1–12, between 70% and 85% depending on the seed.
<!-- SIMULATION.md §1, §3.2 (disaster-dtn) -->

The simulator also found real defects: a panic in the QUIC library that took down the whole process, memory that grew without bound as devices walked, and route announcements that took 67% of a Bluetooth radio. Each was fixed and has a regression test.
<!-- SIMULATION.md §4.1 Fixed 9, Fixed 10, Fixed 14 -->

## Against reference routers on real contact traces

When no live path exists, Mycel’s carriers move messages from device to device. To judge that code against established designs, the benchmark replays four recorded contact traces, real Bluetooth sightings between devices carried by people at conferences, in Cambridge and in a simulated Helsinki, through Mycel’s real delivery code and through five routers of The ONE simulator: Epidemic, PRoPHET, Spray-and-Wait, MaxProp and Direct Delivery. Two workloads were used: The ONE’s standard one, with messages of 500 kB to 1 MB, and a chat workload of 1–10 kB messages that have a day to arrive. Overhead counts transmissions per delivered message.
<!-- BENCHMARKS.md §1, §2.2, §2.3 -->

| Trace and workload | Best reference router | Mycel |
|---|---|---|
| Infocom 2006, large messages | MaxProp: 38.0% delivered, overhead 202.8 | 57.0% delivered, overhead 7.3 |
| Infocom 2006 with gateways, large messages | MaxProp: 40.3%, overhead 277.0 | 58.5%, overhead 5.3 |
| Helsinki, large messages | MaxProp: 47.4%, overhead 31.8 | 62.9%, overhead 4.7 |
| Infocom 2006, chat | MaxProp: 83.2%, overhead 215.4 | 83.2%, overhead 18.3 |
| Helsinki, chat | MaxProp: 98.1%, 98.0% within an hour, overhead 90.4 | 97.2%, 94.4% within an hour, overhead 26.1 |
| Cambridge, chat | MaxProp: 51.5%, overhead 6.0 | 50.6%, overhead 5.1 |
<!-- BENCHMARKS.md §1 summary table -->

With large messages, Mycel delivered more than the best reference router on all six trace variants and needed 2 to 52 times fewer transmissions than MaxProp. On five of the six it also delivered as much or more within an hour; on Helsinki with gateways, Spray-and-Wait delivered more within an hour, 31.3% against 27.7%. With chat messages Mycel was within a point of MaxProp on Cambridge and both conference traces, with up to 12 times less overhead, and ahead on the conference trace with gateways, where MaxProp’s run didn’t finish. On Helsinki chat MaxProp still delivers a little more, by copying messages to everyone.
<!-- BENCHMARKS.md §1, §3.3 -->

These figures come after fixes the benchmark itself prompted. The first run showed that 95–99% of the transfers Mycel started on the large-message workload were refused only after the whole payload had crossed the link, and then retried a second later. Offering a bundle before sending it, resuming cut transfers, counting lifetimes from creation, and making room by dropping the bundles that expire soonest turned that around.
<!-- BENCHMARKS.md §6.1, §6.4 -->

The conditions matter. The traces are from 2005 and 2006 and sampled every 120 s, so short contacts are missing. Links run at 250 kB/s with no loss and one transfer at a time. Signatures were switched off in the replay. Bundles were allowed up to 4 MiB instead of Mycel’s real 256 KiB so that one message is one bundle. Each trace has one seeded message list. The benchmark replays recorded contacts through a harness; it doesn’t run devices, radios or the full node.
<!-- BENCHMARKS.md §2.5, §5 -->

## The native apps

The native apps have their own checks. Mac and iPhone user-interface tests cover adding a contact, confirming before saving, sending, line breaks in the composer and reading a QR code from the screen. The Android app has exchanged messages, replies, edits and reactions with a separate identity on an emulator, sent camera video and received a 4 MiB file that matched its sender’s hash. Two Linux GTK windows with separate profiles exchanged messages and kept them across a restart. A four-device test covered linking and revoking a device. Sign-off on real phones is still open.
<!-- NATIVE_PRODUCTION_ROADMAP.md §Implementation update, §What works today -->

## What hasn’t been tested

- Peer-to-peer Wi‑Fi on Mac and iPhone, Bluetooth and Wi‑Fi Direct on Linux, and UWB or 802.15.4 radios have not run between real devices.
- Android has not run on a physical phone, and the iPhone camera has not run on a real device.
- The Windows and Linux preview apps have run only on CI machines, not on desktops.
- No default test uses the public DHT or n0’s servers, checks reachability on a real network, or moves a relayed connection to a direct one through real routers.
- In the simulator, most results are for one seed, every radio and network is emulated or modelled, and the runs shared a busy machine, so real-time latencies are pessimistic.
<!-- TESTING.md §What is not tested; SIMULATION.md §1 caveats, §6 -->
