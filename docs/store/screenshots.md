# Screenshot capture plan

Capture from the signed candidate or a simulator build of the same source revision with the same feature flags. Use the steps below to plan captures. Record which revision produced each set. Recapture affected views when the interface changes.

## Visual review

1. **Record the build.** Use a disposable profile and the packaged app. Record the revision, package hash, OS, device, appearance, text size and locale. Mark simulator and debug results explicitly. Compare the prior build and candidate with the same data.
2. **Check the whole screen.** Open each changed view through ordinary taps, then check it after layout settles and after relaunch. Include the smallest supported width, a wide layout, light and dark appearances, default and enlarged text, and a long name. Verify the latest message, composer, keyboard, status text, focus and primary action stay visible.
3. **Inspect the details.** View captures at native size and enlarge the header, avatar, badges, icons and text baselines. Compare insets on opposite sides of circular controls. Try initials, a photo and a right-to-left locale. Check the rendered font and weight against the [type scale](../../design/DESIGN.md). A bundled font file alone cannot show which face the platform chose.
4. **Turn each defect into a check.** Reproduce it on the earlier build. Add a failing assertion for the affected control or state, then rerun it against the package. For example, [the GTK test](../../apps/linux/test_typography.py) checks the font that drew the glyphs, text scaling and the four insets of the profile avatar.
5. **Record the review.** Attach privacy-safe before and after images with the expected and observed results. Have a second reviewer inspect them where available. Record any untested configuration or unresolved difference. Keep affected store captures out of the submission until reviewed.

The GTK package check runs in native CI under Xvfb. For a local run with the same display backend, install Xvfb and xauth and run the following after extracting the candidate.

```sh
stage=$(mktemp -d)
dpkg-deb --extract dist-release/native/*.deb "$stage"
GTK_A11Y=none GSK_RENDERER=cairo GDK_BACKEND=x11 xvfb-run -a \
  /usr/bin/python3 apps/linux/test_typography.py "$stage/usr/bin/mycel-gtk"
```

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
