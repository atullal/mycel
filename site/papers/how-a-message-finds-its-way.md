---
title: How a message finds its way
description: Nearby links, direct and relayed internet paths, address lookup, the mesh, gateways and carried delivery, and what each party can see.
lede: Nearby links, direct and relayed internet paths, address lookup, the mesh, gateways and carried delivery, and what each party can see.
summary: A Mycel device reaches another one over every path it has at once: the network they share, a radio link between them, the internet, or other Mycel devices in between. When the two are near each other, traffic goes straight between them. When they are far apart, they connect directly over the internet if their routers allow it, and through a relay if not. A device finds another’s current address by looking up a record signed with that device’s own key. Devices out of range of each other can pass traffic through a chain of nearby devices, and a device with the internet can be the way in for neighbours without it. When no live path exists at all, the message waits on the sender’s device, on an always-on delivery device, or on devices that carry it toward the recipient. Every one of these steps carries encrypted traffic that the machines in between can’t read, though they can see which two devices are talking, when, and how much. This paper explains each step, what each party can see, and what has and hasn’t been tested.
updated: 2026-12-11
based: ARCHITECTURE.md, ROUTING.md and USER_GUIDE.md
order: 2
---
<!-- summary moved to front matter -->
<!-- USER_GUIDE.md §How devices reach each other; ROUTING.md §Design in brief; TRUST.md §8b, §8c -->

## Paths

A **path** is one way for two devices to exchange data. Mycel keeps several paths open on one connection at once, prefers the fastest, and moves to another when one stops working. You don’t choose a path, though the preview builds show which are in use.
<!-- USER_GUIDE.md §How devices reach each other; ARCHITECTURE.md §Paths and links -->

Connections are QUIC, through the Iroh networking library, and are dialled by the other device’s public key. One connection keeps several paths open and moves between them without reconnecting. Mycel ranks paths by how long a typical 64 KiB exchange would take on each: the round-trip time plus the time to move 64 KiB at the measured rate. Each kind of link starts from a guess, from 100 MB/s for a cable down to 30 kB/s for Bluetooth, and then follows what the path actually delivers. There is no fixed ranking of radios, so new hardware ranks itself by what it measures. The choice is made again every second, and a dead path is noticed within about 3 to 5 seconds.
<!-- ARCHITECTURE.md §Connections and protocols, §Path selection and aggregation -->

Healthy paths of similar speed are used together. Two equal links carried 1.91 to 1.97 times what one did in tests. A much slower path, such as Bluetooth next to Wi‑Fi, stays a backup instead of holding the fast one back.
<!-- ARCHITECTURE.md §Path selection and aggregation; TESTING.md §Aggregation -->

## Nearby

**On the same network**, devices announce themselves and find each other within seconds, using mDNS, or Apple’s Bonjour on iPhone and iPad. This needs no internet, only a network that lets its devices talk to each other. Guest, hotel and office networks often don’t.
<!-- USER_GUIDE.md §On the same network; ARCHITECTURE.md §Discovery -->

**Without a shared network**, devices can use a radio link directly:

- Peer-to-peer Wi‑Fi is Apple’s AWDL, the link AirDrop uses. It connects Macs, iPhones and iPads that have Wi‑Fi on but share no network, at Wi‑Fi speed, over a room or two. It has been tested on emulated links only.
- Bluetooth LE works with Wi‑Fi off and carries tens of kilobytes a second, across a room: fine for text, slow for photos. It runs on Mac, iPhone and Linux, and the Apple and Linux versions can talk to each other. It has run between a real iPhone and Macs; Linux Bluetooth has run on emulated links only.
- Any other network interface becomes a path of its own, such as a cable between two computers.
<!-- USER_GUIDE.md §Connect with no shared network, §Cables and other network interfaces; PLATFORMS.md §Peer-to-peer Wi-Fi, Bluetooth and Wi-Fi Direct -->

Android and Windows have neither radio link; they reach other devices over networks and through other devices. A transfer or call in progress moves to the next path when the current one stops, which takes about 5 seconds to notice.
<!-- USER_GUIDE.md §Connect with no shared network; ARCHITECTURE.md §Platforms and the app -->

In **Local only** mode Mycel uses only these nearby paths and the mesh described below, and never contacts the internet. In a test with three devices and a keeper in this mode, the only sockets open were local discovery, local QUIC connections and the app’s own interface on the same computer.
<!-- ARCHITECTURE.md §Network modes and outside services; TESTING.md §Several devices on one computer, real UI -->

## Over the internet

In the default mode, which the native apps call **Any network**, devices also use the internet. Two devices first try to reach each other directly through their routers. When the routers don’t allow it, the connection goes through a relay.
<!-- USER_GUIDE.md §Over the internet; SCREENS.md §6 item 4 -->

By default the relay is one of n0’s public relay servers; n0 is the company that develops Iroh. Devices can also relay for each other. A device that the internet can dial in to, has the internet and isn’t on mobile data becomes an **internet relay**, and says so in its published record. A device behind a router with no relay server connected picks up to 2 such relays, but only among devices it already knows and the relays those devices name: two steps from someone it knows, and no further. A relay carries traffic only for devices that asked it to, within its own budget. It also tells its client the address it sees, so a connection that started through a relay can move to a direct path.
<!-- ARCHITECTURE.md §Relays among devices; ROUTING.md §Relays among devices; CONFIGURATION.md §Use no outside server -->

A device on mobile data is never a relay or a gateway, so nobody else’s traffic is paid for by it. It still relays for devices near it, which costs no data.
<!-- ARCHITECTURE.md §Relays among devices -->

## Finding someone’s address

Each device publishes a **reachability record**: a small packet, signed by its own key, that says where to dial it and which devices carry traffic to it. The record goes to two places. One is the BitTorrent Mainline DHT, a public directory that nobody operates. The other is a DNS server run by n0, which is faster. A device that has your contact code looks the record up by your key and keeps the newest one it finds.
<!-- USER_GUIDE.md §Over the internet; ROUTING.md §Reachability records -->

Because records are signed, nobody else can publish one for your device, and a lookup can’t be forged, only withheld. Records expire after 30 minutes. A device publishes its IP address only while it is public: while it relays for others, or while the internet can reach it and it uses no relay server. A device behind a router publishes no IP address and names its relays instead. Because it picks those relays from its contacts and chat members, the record hints at some of the devices it knows.
<!-- TRUST.md §8c Records; ROUTING.md §Reachability records -->

A first contact usually starts from a contact code, which carries the device’s current addresses, so it works even where discovery is blocked.
<!-- ARCHITECTURE.md §Discovery -->

## The mesh

When two devices are out of range of each other and a third is in range of both, traffic goes through the third. That device need not be a contact or a member of anything the other two share. What it forwards is the encrypted QUIC traffic of their connection: it can drop or delay it, but can’t read, change or forge it. There is no server, no coordinator and no special node; every Mycel device is a router.
<!-- ARCHITECTURE.md §The mesh; USER_GUIDE.md §The mesh -->

Each device announces itself about every 16 seconds in an announcement signed by its key (with empty display names and coarsened sequence numbers on current builds, so relays do not learn display names or sub-minute clock offsets), and each neighbour passes it on once with its own cost added. Most announcements travel 2 hops, and every eighth one the full 10. Each hop’s cost is measured: its round-trip time plus the time to move 64 KiB, plus 2 ms. A route is accepted only if it is strictly closer to the destination than anything the device has told others, which keeps routes free of loops even while the mesh is changing. This condition comes from the Babel routing protocol.
<!-- ARCHITECTURE.md §The mesh; ROUTING.md §Feasibility condition, §Fisheye scope -->

Up to 3 routes per destination, through different neighbours, are open as separate paths, so traffic moves to another if one goes dark. A direct path always wins over the mesh. Relaying for others is capped at 1 MiB/s per neighbour and 4 MiB/s in total.
<!-- ARCHITECTURE.md §The mesh; ROUTING.md §Multipath and failover; TRUST.md §8b Load and abuse limits -->

## Gateways: from Bluetooth to the other side of the world

A Bluetooth hop reaches across a room, so radio alone can’t carry a message between continents. Mycel splits the job: the mesh covers a neighbourhood, the internet covers distance, and signed records join the two.
<!-- ROUTING.md §Why the layers; ARCHITECTURE.md §Gateways and global routing -->

A device that has the internet and relays for others is a **gateway**. A device without the internet sends anything it has no route for to the gateway with the lowest total cost, mesh cost plus the gateway’s measured uplink cost, so a fast gateway four hops away beats a congested one next door. It also signs a record naming its 2 best gateways, which the gateways publish for it after checking the signature. Anyone on the internet who looks up its key gets one path per gateway.
<!-- ARCHITECTURE.md §Gateways and global routing; ROUTING.md §Gateways, §Reachability records -->

::figure gateways "Figure 1. Two phones with no internet, in Boston and Berlin, talk over one encrypted connection through a gateway at each end."
<!-- ARCHITECTURE.md §Gateways and global routing (diagram); ROUTING.md §Reaching a device through its record; site-copy.md §How a message gets there (colours) -->

A gateway is not an open proxy. It never looks up or dials anyone on behalf of traffic that came from the internet, and it passes traffic between two internet hops only as the chosen relay of one of them. Traffic crossing between the mesh and the internet has its own cap of 2 MiB/s per gateway.
<!-- TRUST.md §8c Open proxy; ROUTING.md §Gateways -->

## When nobody can be reached

A message is saved on the sender’s device first. It waits there until a recipient or a keeper has it, so in the simplest case the sender has to be running when the recipient comes back.
<!-- USER_GUIDE.md §Deliver messages to someone who is offline; RUNTIME_API.md §Sending and delivery -->

**Delivery devices.** A keeper, called the delivery device in the native apps, is an always-on member of a chat that stores its encrypted data and passes it to members. It can’t read anything. With one in place, a sender can post and go offline, and the recipient collects the message later. A keeper helps a message reach *Sent*; only the recipients’ own devices can make it *Delivered*.
<!-- USER_GUIDE.md §Run a keeper; ARCHITECTURE.md §Keepers; RUNTIME_API.md §Sending and delivery, §Native profile, carrier and keeper commands -->

**Carried messages.** When a sync to a member fails, or isn’t through within 10 seconds, the envelopes that member lacks are also handed to carriers as a **bundle**: sealed to the recipient’s key and padded to one of five fixed sizes, under an ID signed by the source. The bundle moves along whatever part of the route is up, with each device taking responsibility before the previous one lets go. With no next hop, spare copies spread: a bundle starts with 32 copies if it is 16 KiB or smaller, falling to 4 at 256 KiB, and a device holding several gives half to the neighbour most likely to help. A last single copy climbs toward devices more likely to meet the internet, using a measure of how often devices meet. Devices don’t broadcast whom they have met: a neighbour asks only about the destinations of the bundles it holds. A bundle that reaches one of the destination’s gateways waits there in a mailbox. Once the destination takes it, it reveals the bundle’s sealed 32-byte receipt secret rather than signing a public carrier receipt, and every carrier that verifies the matching commitment drops its copy.
<!-- ARCHITECTURE.md §Store-and-forward; ROUTING.md §From live route to stored bundle, §Mailboxes and receipts -->

A carrier holds at most 64 MiB of other people’s bundles, 4 MiB from any one sender and 256 KiB per bundle, for at most 7 days. Bundles carry messages only, never files: at Bluetooth speed a gigabyte would take nine hours of contact. Files reach someone who was away through devices that hold them on a fast link or over the internet.
<!-- ARCHITECTURE.md §Store-and-forward; TRUST.md §7c Limits of chunked files -->

The native apps carry encrypted messages for others by default. You can turn off **Help deliver messages for others** in Settings → Delivery. The preview builds carry other people’s bundles by default; only starting Mycel with the mesh switched off stops it. When a carried message arrives, the recipient’s sealed acknowledgement can come back to the sender through a different device while carriers clear their copies with an unsigned receipt secret, so a carrier neither holds third-party signed proof of delivery nor can it fake delivery itself.
<!-- CONFIGURATION.md §Do not relay for others; RUNTIME_API.md §Native profile, carrier and keeper commands, §Recipients reached by a carrier; SCREENS.md §6 item 5 -->

**Waking a phone.** An iPhone that iOS has suspended receives nothing until Mycel is opened again, because waking it needs Apple’s push service and that needs a server. The native apps add an opt-in wake service for this; it is covered under what each party sees, below.
<!-- USER_GUIDE.md §Phones in the background; SCREENS.md §6 item 5 -->

## What each party can see

The content of a message is end-to-end encrypted on every path. What differs is the metadata each machine on the way can observe.
<!-- TRUST.md §8c intro, §10 Metadata -->

| Party | Can see | Can’t do |
|---|---|---|
| n0’s relay server | only encrypted QUIC traffic; the docs don’t say more | read or change traffic |
| A device relaying over the internet | which two devices, when, and how much, plus the client’s IP address | read, change or forge traffic, or pose as either end |
| A device in the mesh | which two devices, when, and how much; direct neighbours’ names | read, change or forge traffic |
| A carrier | which device a bundle is from and for, its padded size, and when it moves | see which chat it belongs to, read or alter it, or fake a receipt |
| A keeper or delivery device | member keys, who wrote each envelope, sizes and timing | read content; it can withhold data |
| The DHT and n0’s lookup server | a device’s signed record: the IP address of public devices, or the relays a device uses | forge a record |
| The wake service (native, opt-in) | the device’s push token, ID and IP address, which contacts may wake it, and when | see messages or chat names |
<!-- TRUST.md §8b What a relay learns ("source and destination device keys ... in clear to each relay"; sizes and timing), §8c Device relays, Store-and-forward carriers, Records, §1 Out of scope; ROUTING.md §Limitations ("see keys, sizes and timing"); ARCHITECTURE.md §Connections and protocols (relay server "sees only encrypted QUIC traffic"); SCREENS.md §6 item 5 -->

There is no onion routing, and only carried bundles are padded, so Mycel doesn’t hide which two devices are talking from the devices that carry the traffic.
<!-- TRUST.md §8b Limits of mesh relaying -->

## Turning things off

Any network and Local only are the two modes in the apps; a change takes effect after Mycel restarts. In the desktop preview builds, n0’s relays, n0’s lookup server and the DHT can each be switched off when Mycel is started from a terminal, as can relaying for others. With n0’s relays and lookup server off, only other devices and the DHT are involved. With the lookup server and the DHT both off, devices find each other only nearby and through contact codes. The phone apps can’t be given these settings.
<!-- SCREENS.md §6 item 4; USER_GUIDE.md §Network settings; CONFIGURATION.md §Phones -->

## What has and hasn’t been tested

The routing figures come from simulation and from tests over emulated links on one computer. Relaying between devices and running without n0’s servers have been tested between processes on one computer with a local test DHT, not across real routers or on the public DHT. Bluetooth is the only radio link that has run between real devices.
<!-- ROUTING.md §Limitations and open questions; TESTING.md §What is not tested -->

The known limits:

- Devices need clocks within 10 minutes of each other, or their announcements are rejected as replays.
- A device finds internet relays only among the devices it knows and the relays those name. If none of them can be reached from the internet and no relay server is connected, the device can’t be reached from the internet.
- Mobile data is recognised by the name of the network interface, so a phone’s hotspot looks like any Wi‑Fi.
- The hop count and cost in an announcement aren’t signed. A relay that lies about them plausibly is caught only by end-to-end feedback after it has dropped traffic. Signed route attestations are planned for the next protocol version.
- A slow mesh route is kept even when the internet through the destination’s gateways would be faster. Whether to change that is undecided.
<!-- ROUTING.md §Limitations and open questions -->

The testing paper gives the measured figures behind these designs.
