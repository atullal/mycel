# Screenshot capture plan

Capture from the signed candidate or a simulator build of the same source revision with the same feature flags. Replace the old captures after the new UI lands. These are shot directions. No new images have been captured.

## A single test conversation

Create disposable profiles called Mira, Sol and Jo. Use “Saturday walk” for the group. Seed the following conversation on real test peers. Use short, legible messages and let the app render names, receipts, times and attachments.

| Sender | Content |
| --- | --- |
| Mira | Meet at the garden gate at 10? |
| Sol | Yes. I’ll bring the trail map. |
| Jo | A test photo of a footbridge with location metadata removed |
| Mira | Let’s take the path by the stream. |
| Sol | A six-second voice message recorded for this test |
| Jo | A small locally authored file called Saturday walk.pdf |

Use initials and a landscape photograph you own. Set an ordinary local time and leave notifications from other apps disabled. Never capture a real invitation, key, nearby stranger, location, personal contact, QR code, recovery screen, serial number or unlicensed photograph. Use the system screenshot function at the selected resolution. Retake any frame that needs private information obscured.

## Shot order and accessible descriptions

| ID | Frame and acceptance check | Alternative text |
| --- | --- | --- |
| 01 | Show the group in light mode. Keep the question and reply visible with the composer closed. | Three people agree to meet for a Saturday walk in a Mycel group chat. |
| 02 | Show a one-to-one conversation in dark mode with the test photo and an actual delivered reply. | A photo of a footbridge and a reply appear in a dark conversation. |
| 03 | Show a real local-only connection with the two peers online and internet disconnected. Exclude technical identifiers. | Mycel shows Local only while two devices chat on the same network. |
| 04 | Scroll to the voice message and file. Check clipping and the actual play control. | A voice message and the Saturday walk document appear together in the group. |
| 05 | Show the request from a separate test profile before accepting. Keep both available actions legible. | A message request offers a choice to accept or block the sender. |
| 06 | Show the privacy settings with nearby name sharing off. Verify the switch state after a restart. | The privacy screen shows that sharing a display name nearby is off. |

If a screen is missing or the test fails, omit that frame. Do not fabricate delivery receipts, artwork inside the interface or privacy controls.

## Capture matrix

The dimensions below are selected production targets in pixels. Preserve each platform’s native interface. Change the simulator or emulator configuration before capture if its aspect ratio is different.

| Channel | Target | Planned shots |
| --- | --- | --- |
| Apple iPhone, large Dynamic Island | 1320 × 2868 portrait | 01–06 |
| Apple iPhone, medium Dynamic Island | 1206 × 2622 portrait | 01–06 with separate captures |
| Apple iPad 13-inch | 2752 × 2064 landscape | 01, 02, 04, 05 with sidebar and selected chat. Show the real inspector where available. |
| Apple Watch | 416 × 496 portrait throughout | Recent chats, the Saturday walk thread, and a reply that reached the phone. Use the same size across languages. |
| Mac | 2560 × 1600 landscape | 01, 02, 04, 06. Show the desktop layout with no unrelated windows. |
| Google Play phone | 1080 × 1920 portrait | 01–06. Use the Android app and a 9∶16 emulator. |
| Google Play tablets | 1920 × 1080 landscape | 01, 02, 04, 05 independently at 7-inch and 10-inch densities. Confirm large-screen layouts before publishing. |
| Linux AppStream | 1600 × 900 landscape | 01, 02, 04. Capture the GTK window with no desktop background. Replace the current 760 × 502 public beta image after hosting and validating the new files. |

Use plain RGB PNG captures without alpha for the shared workflow. Keep Play screenshots below 8 MB each. Retain the original frames. Export the Play icon separately at 512 × 512 and the feature graphic at 1024 × 500. Use the project’s existing mark on a simple background, with the subject centered and no promotional badge, price, device frame or store logo. Keep artwork separate from interface screenshots.

Apple’s [screenshot specifications](https://developer.apple.com/help/app-store-connect/reference/app-information/screenshot-specifications/) list accepted device classes and [Google’s preview asset guidance](https://support.google.com/googleplay/android-developer/answer/9866151?hl=en) covers the separate Play assets. Recheck the classes shown in each console before uploading. Do not add foldable, TV, Chromebook or Wear OS claims without testing those form factors.

## Handoff

Keep originals outside the public tree. Organize as `<revision>/<locale>/<channel>/<device>/<shot>-<theme>.png`. Record the build, device, OS, dimensions, locale, feature flags, SHA-256, alternative text and reviewer. Inspect the full image and a thumbnail for clipping, stale branding, tiny text, accidental personal data, false claims and identical frames. Verify the first three frames tell a coherent story in order. Approve each locale and device class separately.
