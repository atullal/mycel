# Mycel design

This is the design spec the iPhone, iPad, Mac, Android and Linux apps are
built from. It records the decisions, the type, spacing and radius scales,
the size, colour, focus and large-text behaviour of every core element,
what each platform may do its own way, and the logo rules. Screens, flows
and exact words are in `design/SCREENS.md`.

Revised 14 December 2026. This revision folds in the HIG audit and the four
gap audits of that day (`design/audits/2026-12-14-*.md`), including the
user's own decisions in section 11 of the HIG audit.

**Which source wins.** When two sources disagree, the higher one wins and
the lower one gets fixed:

1. `design/tokens.json`: every value (colours, alphas, sizes, type roles,
   motion). Regenerate the per-app files with
   `node scripts/gen-design-tokens.mjs`.
2. This file: how elements are built, and what each value is for.
3. `design/SCREENS.md`: screens, flows and exact strings.
4. Paper, "Mycel · Moodboard" (boards 08 and 09): the drawings.

Colours are named by their token (`ink-2`, `accent-soft`, and so on).
Sizes are pt on Apple, dp on Android and px on GTK at scale 1. Where a
desktop size differs from the phone size it is given as "phone (desktop)".
Phone sizes apply to iPhone, iPad and Android at every width; desktop sizes
apply to Mac and Linux. Contrast ratios are WCAG 2.2, computed from the
token hex values.

Directions are leading and trailing, never left and right. In a
left-to-right language leading is the left; in a right-to-left language it
is the right (section 2, "Right-to-left and other scripts").

## Contents

1. Decisions
2. Rules that hold everywhere
3. Type
4. Spacing, radii, sizes, hit areas
5. Icons
6. Elevation
7. Elements
8. Platforms: layout, what may differ and what must not
9. Logo lockup
10. Token changes
11. Open items

## 1. Decisions

The eight questions from board 07, answered on board 08 and revised since.

1. **Direction.** Pearl calm leads, with the spacing, weights and bubble
   shapes of Hatypo Studio's "Messages" shot (dribbble 25429596). The
   editorial direction is dropped. Since 11 December 2026 the light ground
   is white; the pearl lives on in the mark. Tactile depth survives only as
   the shadow on floating layers.
2. **Flat or depth.** Content is flat: fills and hairlines. Only layers that
   float above content get a shadow (`shadow-pop`): menus, the reaction
   picker, toasts, sheets. No blur or glass on our content, because GTK and
   Android Views cannot draw it the same way.
3. **Avatars.** Circles. The person's own photo when they set one (7.21),
   otherwise their initials on a pale tint (7.2). Many people will never
   set a photo, so initials must look finished. Circles mean people;
   rounded squares mean Mycel and your own devices.
4. **Bubbles.** Tailless, on both sides. Yours are a Petrol gradient by default,
   `mine-top` to `mine-bottom`, anchored to the chat column rather than to
   each bubble, as in iMessage (7.3). Theirs are `theirs`, light grey on the
   white ground. Runs are shown by a 6 corner on the sender's side, not a
   tail. Time and delivery appear once, inside the last bubble of a run.
5. **Tabs.** None, on any platform. Chats is the one screen. When someone is
   in range, a Nearby row of avatars appears at the top of Chats. Calls live
   inside each chat. Settings, linked devices and message requests open from
   the Chats header. Wider windows show the same list as a sidebar.
6. **Black.** Onboarding and calls (incoming, active, video) are `#000`.
   The launch screen is not black: it matches the first screen, white in
   light and `bg` in dark, with no mark (decided 14 December 2026; this
   reverses the black launch, which flashed black before white on every
   cold start). Inside the app black is not a ground, and the mark sits
   bare on every ground. The dark theme is the tinted night palette, not
   true black.
7. **Iridescence.** The mark only. The pearl finish lives in the mark
   bitmap, so it shows wherever the mark does (loader, lockup, onboarding)
   and nowhere else: no sheen on bubbles, no gradient empty states. The one
   gradient in the apps is your bubbles'.
8. **Type.** Inter everywhere, bundled in every app; no serif and no system
   UI font in our content. System chrome keeps the system font (section 3).
   Hierarchy comes from size and weight.

Added on 14 December 2026:

9. **Every state differs by shape, not only by colour.** Delivery glyphs
   and presence dots each have their own shape (7.2, 7.4).
10. **iPad is designed, not stretched.** A split view at regular width, with
    the keyboard, pointer, drag and drop of the desktop apps (section 8).
11. **Your profile photo** travels to your chats, end-to-end encrypted, and
    never to people nearby (7.21).
12. **Your name is hidden from people nearby by default.** The setting
    "Show my name to people nearby" is off until you turn it on
    (`SCREENS.md` §6).
13. **Alerts show the sender's name by default, not the message.** The
    setting "Show in alerts" has three choices; Name only is the default
    (`SCREENS.md` §10).

## 2. Rules that hold everywhere

- Light theme: a white ground. `bg`, `surface` and `raised` are all white;
  grey is kept for things that sit on the ground (see "Light grounds"). The
  dark theme keeps its tinted night layers.
- Petrol (`accent`) is for the one main action on a screen. In the chat
  list it means unread and nothing else (7.1). Your outgoing bubbles use the
  chat’s chosen gradient. Status indicators and avatars keep their own colours.
- Ochre (`nearby`) means nearby: reachable over the local network or
  Bluetooth. It is used for nothing else. No avatar tone is ochre: olive
  replaced it on 14 December 2026, because the ochre tone matched
  `nearby-soft` exactly.
- Sea-glass (`online`, `call-accept`) means online, or accept a call. Both
  share `tone-mint`'s value; a mint avatar is still only a person's tone. No
  dark green anywhere.
- `danger` is for decline, delete, block, failed delivery and the recording
  dot.
- `read` is only the read-receipt disc. It shares `tone-tide`'s value.
- Black screens (onboarding, calls) never take dark-theme values. They use
  the light theme's `accent`, the fixed `on-black-danger` and
  `on-black-accept`, and white at 60, 70 and 12 % (`on-black-2`,
  `on-black-3`, `on-black-fill`). The one exception is error text on black,
  which uses the dark theme's `danger` (8.5 : 1 on black).
- One state, one signal. A dot, a glyph or a pill, never two colours for
  the same thing. Every state also differs by shape, so colour is never the
  only cue.
- Three text levels: `ink`, `ink-2`, `ink-3`. `ink-3` text sits only on
  `bg`, `surface`, `surface-2`, `raised`, `fill`, `fill-pressed` and
  `theirs`, where it holds at least 4.5 : 1 in both themes. On any coloured
  fill (`accent-soft`, `nearby-soft`, a `tint-*`) secondary text steps up
  to `ink-2`, and inside your bubbles to `mine-meta`. Glyphs in `ink-3`
  need 3 : 1, which they hold on every ground.
- No opacity on text. A faded row (a chat you've left, a contact awaiting
  keys) steps each text down one level and fades only the avatar, to 60 %.
- Hit areas are at least 44 × 44 pt on iPhone and iPad, 48 × 48 dp on
  Android, and 28 × 28 on Mac and Linux, whatever the drawn size. Grow the
  hit area, not the drawing.
- Text scales with the system text size (section 3). Rows grow taller.
  Fixed-width slots stay fixed up to the accessibility sizes, where each
  element reflows as its "At accessibility sizes" line says.
- Every focusable element shows keyboard focus with a 2 px `focus-ring`
  (accent at full strength, 6.66 : 1 on white) at an offset of 2, following
  the element's radius plus 2. Each element's "Focus" line gives the
  exceptions. Linux uses this ring, not Adwaita's.
- Motion: enter 450 ms `ease-enter` (0.05, 0.7, 0.1, 1); exit 220 ms
  `ease-exit` (0.3, 0, 0.8, 0.15); layout moves on `ease-move`. No bounce,
  no spring overshoot. Under Reduce Motion every slide becomes a fade.
- Time limits: toasts don't vanish while focused or while a screen reader
  is on; Android uses `getRecommendedTimeoutMillis`.

### Words

- "Chats" is the list and the section. A thread is a "chat"; with more than
  two people, a "group chat". "Message" is only what is inside a chat. The
  product is "Mycel".
- Never "conversation", "friends" or "account". People are "people" or
  "contacts"; what you own on a device is your "profile".
- One name per state on every platform: "Waiting", "Not sent", "Voice
  message" (never "voice note"), "No live connection".
- Possessives say "your": "Your code", "Share with your other devices".
  Toggles about what others see of you speak as you: "Show when I'm
  typing", "Show my name to people nearby".
- Capitalisation:
  - Apple: menu items, alert titles and buttons in title case ("New Chat",
    "Turn On", "Open Settings").
  - Content on every platform (row labels, body text, footnotes, notices,
    headings): sentence case ("New chat" as a row, "Your code").
  - Android and Linux: sentence case throughout, menus and buttons
    included.
  - `SCREENS.md` writes strings in sentence case; Apple applies title case
    where this rule says.
- Alerts say what happened ("Couldn't send message"), never "Mycel" with
  "OK".
- British spelling, typographic apostrophes, no exclamation marks.

### Light grounds (decided 2026-12-11)

The user's decision: in the light theme, in every app and on the website,
the background is white, not grey; bubbles may be grey. The light theme has
one white, two greys and two hairlines. The dark theme is unchanged.

| Step | Light value | Tokens | Used for |
| --- | --- | --- | --- |
| White | `#FFFFFF` | `bg`, `surface`, `raised` | Every ground, and white controls: secondary buttons, the selected segment, the focused search field |
| Grey 1 | `#EEF0F7` | `fill`, `surface-2` | Things on the ground: settings groups, the composer field, the request banner, others' reaction chips. Pressed rows on white |
| Grey 2 | `#E4E7F1` | `theirs`, `surface-3`, `fill-pressed` | Others' bubbles in one-to-one chats, the search field, segmented track, toggle-off track, muted badge. Pressed on grey 1 |
| Hairline | `#DBDDE8` | `line-soft` | List dividers, the sidebar edge, a header's edge once content scrolls under it |
| Ring | `#D2D5E1` | `line` | Ring buttons, secondary buttons, the sheet grabber, the dark composer ring |

- **Nothing white sits on white without an edge.** Flat things on the
  ground take a grey fill. White controls keep a `line` ring. Floating
  layers keep `shadow-pop`, which in light starts with a 1 px ring of `ink`
  at 5 %.
- **Panels don't separate by fill.** The sidebar, chat and inspector are
  all white, divided by 1 px `line-soft` hairlines. Headers show their
  hairline only once content scrolls under them.
- **Pressed is one step darker than what it sits on:** `surface-2` on
  white, `fill-pressed` on `fill`.
- **`fill` and `fill-pressed` are roles.** In light they share grey 1 and
  grey 2. In dark, `fill` is `raised` and `fill-pressed` is `surface-2`.
- **A grey bubble needs no ring.** `theirs` stands 1.24 : 1 against white;
  iMessage's grey stands at 1.21 : 1. The text inside carries the meaning,
  so WCAG 1.4.11 asks for no 3 : 1 edge.
- **The composer never reads as a message.** In light the field (grey 1)
  is a step lighter than the bubbles (grey 2). In dark the field and
  `theirs` are 1.02 : 1, so the dark field takes a 1 px `line` ring (7.6).

### Contrast

Text needs 4.5 : 1 (1.4.3); glyphs and dots need 3 : 1 (1.4.11).

`ink-3` text on each ground it is allowed on:

| Ground | Light | Dark |
| --- | --- | --- |
| `bg`, `surface`, `raised` (white) | 5.62 | 5.55 / 5.26 / 4.70 |
| `fill`, `surface-2` (grey 1) | 4.94 | 4.70 / 4.93 |
| `theirs`, `fill-pressed` (grey 2) | 4.55 | 4.81 / 4.93 |
| `surface-3` (glyph only) | 4.55 | 4.43 |

Pairs:

| Pair | Light | Dark | Needs |
| --- | --- | --- | --- |
| `ink` / `ink-2` / `ink-3` on white or `bg` | 16.90 / 7.48 / 5.62 | 15.8 / 8.7 / 5.6 | 4.5 |
| `theirs-ink` on `theirs` | 13.68 | | 4.5 |
| White text on your gradient | 5.73–9.85 | same | 4.5 |
| `mine-meta` on your gradient | 5.38–9.26 | same | 4.5 |
| `mine-delivered` tick on your gradient | 4.18–7.19 | same | 3 |
| `ink-2` on a `tint-*` | 5.91–6.08 | 6.06–6.17 | 4.5 |
| `avatar-ink-*` on its `tint-*` | 4.61–4.65 | 4.60–4.64 | 4.5 |
| `accent` on white / grey 1 / `theirs` | 6.66 / 5.85 / 5.39 | | 4.5 |
| `accent-hover` (quote name) on `theirs` | 7.16 | 12.74 | 4.5 |
| `ink-2` placeholder on `surface-3` | 6.06 | 6.98 | 4.5 |
| `focus-ring` on white | 6.66 | | 3 |
| `toggle-off-ring` on `fill` | 3.21 | 3.38 | 3 |
| White on `photo-meta-bg` over a white photo | 4.74 | same | 4.5 |
| Toast action on the toast pill | 10.10 | 5.41 | 4.5 |
| `read` disc on white | 5.12 | | 3 |
| `online` dot on white / grey 1 | 4.82 / 4.23 | | 3 |
| `nearby` dot on white / grey 1 | 3.62 / 3.18 | | 3 |
| `on-black-accept` / `on-black-danger` on black | 4.36 / 3.20 | same | 3 |
| White glyph on accept / decline | 4.82 / 6.57 | same | 3 |
| `mine-ink` glyph on the `mine` send button | 7.21 | same | 3 |

Edges, for orientation (not WCAG minimums): `theirs` on white 1.24, grey 1
on white 1.14, `line-soft` on white 1.35 and on grey 1 1.19, `line` on
white 1.46.

### Increased contrast

When the system asks for more contrast, swap in the overrides from
`tokens.json` (`increasedContrast`, and `increasedAlpha` for alpha tokens).
Apply them under Increase Contrast on iOS and macOS, Android's high contrast
level, GNOME's high-contrast setting and `prefers-contrast: more` on the
web. The generated files carry them: `Pair.lightHC` and `darkHC` in Swift,
`MycelTokens.INCREASED_CONTRAST` on Android, `COLORS_*_HC` and
`mycel-tokens-hc*.css` on Linux.

| Token | Normal | Increased |
| --- | --- | --- |
| `ink-3` | `#646774` / `#858897` | `ink-2`'s values, `#515465` / `#AAADBB` |
| `line-soft` | `#DBDDE8` / `#21222C` | `#D2D5E1` / `#2E2F3B` |
| `line` | `#D2D5E1` / `#2E2F3B` | `#8E91A0` / `#5A5C6B` |
| `theirs` | `#E4E7F1` / `#1B1C25` | `#D9DCE8` / `#262733` |
| `surface-3` | `#E4E7F1` / `#22232E` | `#D9DCE8` / `#2A2B37` |
| `mine-meta` | `#EBFBFB` | white |
| `mine-delivered` | `#B8E4E9` | `#F3F6FB` |
| `toggle-off-ring` | `#838594` / `#6E7080` | `#646774` / `#858897` |
| `nearby` (light only) | `#B07D1C` | `#8E6210` (4.72 : 1 on grey 1) |
| `waveform-rest` | ink 30 % | ink 50 % |
| `mine-wave-rest` | white 45 % | white 65 % |
| `avatar-edge` | ink 10 % | ink 20 % |

Nothing else changes: no new colours, no thicker type. Values are light /
dark where they differ.

### Right-to-left and other scripts

- **What mirrors** in a right-to-left language: the whole layout follows
  leading and trailing. Your bubbles stay on the trailing side and theirs on
  the leading side, so in a right-to-left language yours sit on the left and
  theirs on the right; run corners mirror with them. The back chevron, the
  forward chevron in rows, reply and forward glyphs, swipe directions and
  voice-message progress all flip.
- **What doesn't mirror:** the play triangle, the digits in times and
  timers, the clock and tick glyphs, the mark and the lockup.
- **Bubble text aligns by its own paragraph language**, not the interface
  language. A Hebrew message in an English interface is right-aligned in
  its bubble; the bubble itself stays on its side.
- **Call buttons** keep decline before accept in reading order, so decline
  is on the leading side in both directions.
- **Names inside strings** ("{Name} is typing…") are wrapped in Unicode
  first-strong isolates, so a right-to-left name doesn't reorder the
  sentence around it.
- **Scripts Inter lacks** (Arabic, Hebrew, CJK, Devanagari, Thai and
  others) fall back to the platform font: SF on Apple, Roboto and Noto on
  Android, Noto through fontconfig on Linux. Line height may grow for those
  runs and is never clipped; fixed line heights are minimums.
- **Initials** count grapheme clusters, not UTF-16 units, so emoji and CJK
  names keep whole characters (7.2).
- Platforms: `chevron.backward` and `chevron.forward` on Apple;
  `android:supportsRtl="true"`, start and end margins and `autoMirrored`
  drawables on Android; `:dir(rtl)` CSS and a mirrored `Glyph` on Linux.

## 3. Type

**Inter everywhere.** Inter 4.1 is bundled in every app from
`design/fonts/inter`, under the SIL Open Font License; ship `OFL.txt` with
it.

| Platform | Files | Weights drawn |
| --- | --- | --- |
| iPhone, iPad, Mac, Watch | Inter static TTFs, registered in the app bundle | 400, 500, 600, 700 |
| Android | `res/font/inter_*.ttf`, `inter_display_*.ttf`, `inter.xml` | 400, 500, 600, 700 (600 is drawn as 600, not Medium) |
| Linux | `InterVariable.ttf` and `InterDisplay-SemiBold.ttf`, registered before any widget exists | 400, 500, 600, 700 |

Inter Display SemiBold sets the `display` and `callName` roles. The
wordmark is outlined from Inter Semibold and never set as live text.

**What stays on the system font.** System chrome: menus, alerts, system
sheets, the share sheet, notifications, keyboard shortcuts and tooltips.

**Scaling.** Text scales with the system text size: Dynamic Type on iOS,
iPadOS and watchOS, the font scale on Android, Large Text on GNOME. Each
role names the iOS text style it scales with (`relativeTo` in tokens). On
iOS use `Font.custom(name, size:, relativeTo:)` and scale line spacing and
tracking with `UIFontMetrics`. On Linux sizes are set in pt
(`px × 0.75`) so Large Text scales them. The Mac follows its own text size
setting where SwiftUI offers one. Avatar initials are the one exception:
they keep a fixed size inside their fixed circle.

**Accessibility sizes** are the sizes where the "At accessibility sizes"
rules in section 7 take over: iOS AX1 to AX5, Android font scale 1.3 and
above, and GNOME Large Text.

**Bold Text.** Custom fonts don't follow Bold Text on their own. Step each
role up one weight when it is on: iOS `legibilityWeight == .bold`, Android
`Configuration.fontWeightAdjustment` (API 31+).

**Codes and times.** Inter with tabular figures (`tnum`); codes add a
slashed zero (`zero`). There is no monospace font in the apps; `fonts.mono`
is for the website's code blocks only.

**No off-scale sizes.** Every text in the apps uses one of these roles.
Sizes are size/line height.

| Role | Phone | Desktop | Weight | Tracking | Scales with | Used for |
| --- | --- | --- | --- | --- | --- | --- |
| display | 32/38 | 24/30 | 600 Display | −0.02 em | largeTitle | "Chats" large title, onboarding headlines |
| emptyTitle | 20/26 | 17/22 | 600 | −0.01 em | title3 | empty-state title, profile name |
| callName | 28/34 | 24/30 | 600 Display | −0.01 em | title | caller name on black |
| title | 17/22 | 15/20 | 600 | 0 | headline | chat header name, sheet title |
| name | 16/22 | 14/18 | 600 | 0 | body | names in rows, request banner title |
| body | 16/22 | 14/20 | 400 | 0 | body | message text, composer, row labels |
| button | 16/20 | 13/16 | 600 | 0 | body | button labels |
| preview | 15/20 | 13/18 | 400 | 0 | subheadline | row previews, list values, empty-state body, banner body, file names (500), call type line |
| quote | 14/18 | 12/16 | 400 | 0 | subheadline | reply quote text in bubbles and the composer |
| toast | 15/20 | 13/18 | 500 | 0 | subheadline | toast message; its action at 600 |
| timer | 15/20 | 13/18 | 400, `tnum` | 0 | subheadline | recording timer, call timer, voice-message duration |
| code | 15/20 | 15/20 | 500, `tnum` `zero` | 0 | subheadline | contact codes, safety codes, check codes |
| meta | 13/16 | 12/16 | 400 | 0 | footnote | times, statuses, detail lines, quote names (600), segment labels (500, selected 600) |
| footnote | 13/18 | 12/16 | 400 | 0 | footnote | notices, settings footnotes, request banner footnote |
| sectionLabel | 13/16 | 11/14 | 600 | 0 | footnote | list section labels, sentence case |
| bubbleMeta | 12/16 | 11/14 | 400 | 0 | caption | time inside bubbles, photo pill; day separator at 600 |
| badge | 12/16 | 11/14 | 600 | 0 | caption | counts, pills, reaction counts, "Not sent · Retry" |

The old `caption` role is removed; its uses moved to `bubbleMeta` or
`sectionLabel`. Numbers in times, durations, counts and timers use tabular
figures. No all-caps labels in the apps.

Body is 16, not iOS's default 17, on purpose: Inter at 16 reads close to SF
at 17, and it now scales.

## 4. Spacing, radii, sizes, hit areas

**Spacing.** A 4-based scale: `xxs 2`, `xs 4`, `s 8`, `m 12`, `l 16`,
`l2 20`, `xl 24`, `xxl 32`, `xxxl 48`.

**Radii.**

| Radius | Value | Used for |
| --- | --- | --- |
| `sm` | 6 | joined corners inside a bubble run |
| `icon` | 8 | settings icon tile, file tile inside a bubble |
| `md` | 10 | selected row on desktop |
| `quote` | 14 | reply quote inside a bubble (18 − inset 4) |
| `lg` | 16 | list section groups, the quote inside the composer field |
| `bubble` | 18 | bubbles, photos |
| `field` | 20 | composer field, request banner |
| `sheet` | 24 | top corners of sheets |
| `full` | 999 | buttons, pills, chips, search, toasts, badges, toggles, segmented controls |
| app icon | 0.225 × size | the black app-icon square only |

Nested corners follow one rule: inner radius = outer radius − inset, never
below zero. A focus ring's radius is the element's radius + 2.

**Sizes.** Heights are minimums: they grow with text.

| Thing | Phone | Desktop |
| --- | --- | --- |
| Chat list row | 76 | 60 |
| Settings row | 52 | 40 |
| Chat header | 56 | 52 |
| Button | 44 | 32 |
| Ring icon button | 40 | 32 |
| Composer field | 40 | 36 |
| Search field | 40 | 32 |
| Segmented control | 32 | 28 |
| Toggle | 44 × 26 | 32 × 18 |
| Avatars | 24, 32, 40, 48, 64, 96 | list 40, header 32 |
| Sidebar width | 280–440, ideal 320 | same |
| Inspector width | 280–400, ideal 320 | same |

**Hit areas.** At least 44 pt (iPhone, iPad), 48 dp (Android), 28 (Mac,
Linux), whatever is drawn. These are known to be drawn smaller and need a
larger hit area: reaction chips (24), toggles (26), in-call bar buttons
(26), the delivery glyph (14), sheet Cancel and Done, back and close icon
buttons (34–40), composer buttons (40), jump to latest, voice-message play
(14 glyph), segments (28), the search clear button (18). A toggle's hit area
is its whole row.

## 5. Icons

- **Apple: SF Symbols.** They match the system and scale with text. Use
  the weight that matches the adjacent text's role, and scale symbols with
  the text (`@ScaledMetric`, or a font-relative symbol). Directional
  symbols use the `.backward` and `.forward` names so they mirror.
- **Android and Linux: Lucide** (ISC licence): stroke icons on a 24 grid
  with round caps and joins. Vector drawables on Android, SVG on Linux.
  Directional icons set `autoMirrored` (Android) or mirror in `Glyph`
  (Linux).
- **Our own glyphs on every platform:** the delivery glyphs (7.4), the
  presence dots, the mark. On Apple they are custom symbols.
- Stroke matches the neighbouring text: 1.75 at 20–22 next to 16–17 text;
  2 at 14–16 next to 12–15 text; 2.2 for delivery glyphs.
- Sizes: 22 in the composer and back button, 20 in ring buttons, 16 in rows
  and settings tiles, 14 for delivery and inline notices. On Apple these
  are the base sizes and scale with text.
- Colour: `ink` for actions, `ink-2` for secondary actions and settings
  tiles, `ink-3` for status glyphs.
- Swapping one icon for another (mic to send) is a 150 ms cross-fade with a
  4 px blur on the outgoing glyph. Reduce Motion: a plain cross-fade.

`SCREENS.md` §6 lists the glyph for each settings row on both sets.

## 6. Elevation

- Flat: rows, bubbles, headers, the composer, list groups. Separation comes
  from fills and 1 px hairlines (`line-soft` inside lists and between
  panels, `line` for rings).
- Floating: menus, context menus, the reaction picker, toasts, sheets,
  popovers. These take `shadow-pop` (desktop sheets: `shadow-sheet`). In
  light both begin with a 1 px ring of `ink` at 5 %. Dark shadows are
  black, so they never glow.
- Sheets and dialogs dim what is behind with `scrim`: `ink` at 30 % in
  light, black at 50 % in dark.
- In dark, higher layers are lighter (`surface` → `surface-2` → `raised`)
  as well as shadowed. Sheets in dark are `raised`.
- Rings and hairlines over mixed backgrounds use `ring-translucent` (ink
  12 %).

## 7. Elements

Each element ends with two lines. **At accessibility sizes** says how it
reflows at the sizes defined in section 3. **Focus** says how keyboard focus
shows on Mac, Linux, iPad with a keyboard and Android with a keyboard or
D-pad; where it says nothing else, the section 2 ring applies.

### 7.1 Chat list row

On `surface`. Phone height 76: padding 14 × 16, avatar 48, gap 12.
Desktop height 60: padding 10 × 12, avatar 40, gap 10.

- Line 1: name (name role, `ink`), any inline glyph, and the time (meta,
  `ink-3`) in the trailing slot.
- Line 2: preview (preview role, `ink-2`, one line, end ellipsis) and the
  trailing slot for a badge, pin or pill.
- The trailing slot is 72 wide (desktop 60), trailing-aligned, on both
  lines, so every preview truncates at the same point.
- Hairline 1 px `line-soft` from the text start (76 from the leading edge)
  to the trailing edge. None under the last row, none around a selected
  row.
- Pressed: `surface-2`. Selected (desktop and iPad split view):
  `accent-soft`, radius 10, inset 8 from the sidebar edges. On it the time
  and any `ink-3` glyph step up to `ink-2`.
- Swipe (iPhone, Android): from the trailing edge, Mute and Archive; from
  the leading edge, Pin and Mark Read.

| State | Treatment |
| --- | --- |
| Unread | Preview in `ink`; time in `accent`, 600; count badge `accent` fill, `accent-ink` text. `accent` in the list means unread only |
| Pinned | Pin glyph 16 `ink-3` in the trailing slot when there is no badge; pinned chats sort first |
| Muted | Bell-off glyph 14 `ink-3`, 6 after the name; badge becomes `surface-3` fill, `ink-2` text |
| Group chat | Group avatar; preview starts "Priya: " in `ink`, 500 |
| Message request | "Request" pill: height 20, padding 0 × 8, `fill`, `ink-2` badge text; no presence dot |
| Nearby | Nearby presence dot (7.2) |
| Online | Online presence dot (7.2) |
| Draft | "Draft:" in `ink`, 500, then the draft in `ink-2` |
| Typing | "Typing…" in `ink-2` replaces the preview; group chats: "Priya is typing…". No animated dots in the list |
| Your last message | Delivery glyph 16 before the preview (7.4) |
| Left, or awaiting keys | Name `ink-2`, preview and time `ink-3`, avatar at 60 %. No opacity on text |

Badge: height 20, minimum width 20, radius full, padding 0 × 6, badge
role, tabular. Above 99 it shows "99+".

Screen readers get one element per row: the name as the label; unread
count, presence, the delivery state of your last message, typing or draft,
and the time as the value; Pin, Mute, Archive and Mark Read as actions.

**At accessibility sizes:** the trailing slot stops being a column. The
time and badge move under the preview, on their own line, aligned with the
text start. Name and preview may each wrap to 2 lines. The avatar keeps its
size and aligns to the first line. On Android this starts at font scale 1.3.

**Focus:** the ring goes around the row's selection shape (inset 8,
radius 10) at offset 2, so it sits inside the sidebar with radius 12. On
the selected row the ring and the `accent-soft` fill both show. Arrow keys
move between rows; the list is one Tab stop.

### 7.2 Avatars and presence

- **Circle:** `tint-{tone}` with a 1 px inner edge in `avatar-edge` (ink
  10 %), so a pale circle holds on white, grey and the selected row.
- **Initials:** 600, in `avatar-ink-{tone}`, 4.6 : 1 on their tint in both
  themes. Fixed sizes, never scaled with text:

  | Avatar | 24 | 32 | 40 | 48 | 64 | 96 |
  | --- | --- | --- | --- | --- | --- | --- |
  | Initials | 11 | 13 | 16 | 18 | 24 | 36 |

  Never smaller than 11.
- **Tone:** `toneFor` in tokens.json picks one of six: mint, slate, olive,
  plum, clay, tide. Olive took ochre's slot on 14 December 2026, so the
  order and hash are unchanged and everyone keeps their slot.
- **Initials rule:** `avatar.initials` in tokens.json, counting grapheme
  clusters rather than UTF-16 units, so "王小明" gives "王小" and an emoji
  name keeps its whole emoji. A name with no letters gives "?".
- **Photo:** when the person has set one, it fills the circle and keeps
  the 1 px `avatar-edge` ring (7.21).
- **Retired:** white initials on the solid tone (`Theme.onTone`). The
  strong `tone-*` colours remain only for the played bars of a voice
  message in a group tint.
- **Group avatar:** two circles of 0.625 × the slot (30 in 48, 25 in 40).
  The back one at the top-trailing corner, the front one at the
  bottom-leading corner with a 2 ring in the ground colour. They show the
  two most recent senders. Below 48, the back circle drops its initials.
- **Presence dot:** 0.25 × the avatar (12 on 48, 10 on 40, 8 on 32), with a
  2 ring in the ground colour, at the bottom-trailing corner so its ring box
  touches the avatar's corner. No dot on 24 avatars or on the 96 profile
  avatar, which states presence in text.
  - Online: a solid `online` dot.
  - Nearby: a `nearby` dot with a white centre 0.33 × the dot (4 in 12,
    3 in 10 and 8).
  - `nearby` beats `online` when both apply.
  - Every dot tells VoiceOver, TalkBack and Orca its state ("Online",
    "Nearby"), as part of its row's value.
- **Nearby row** (top of Chats when anyone is in range): items 76 wide, 12
  apart, avatar 64 inside a 2 `nearby` ring with a 2 gap, first name below
  in meta `ink`, one line, end ellipsis. The ring is the signal, so these
  avatars carry no presence dot. A stranger who hasn't chosen to show their
  name reads "Someone nearby", with "?" initials.

**At accessibility sizes:** initials and circles keep their size. Nearby
row names wrap to 2 lines; the item stays 76 wide and the row grows taller.

**Focus:** avatars that are buttons (the You button, Nearby row items, the
chat header avatar) take the ring around the circle, radius full.

### 7.3 Bubbles

Chat ground is `bg`. The values below describe Petrol. A colour selected in
**Chat info → Chat color** changes the outgoing palette for this chat in
this local profile. **Use default** clears the override. An explicit Petrol
choice stays Petrol if the app default changes. Incoming messages, avatars,
presence, navigation and other conversations retain their normal colours.

- **Yours:** a vertical gradient from `mine-top` `#0A717C` to `mine-bottom`
  `#074960`, the same in light and dark. The gradient spans the chat
  column's visible height, top to bottom, and each bubble shows the slice
  behind it, so a bubble's colour depends on where it sits and changes as
  you scroll. It spans the chat column, not the window and not the bubble,
  including in iPad Split View and Stage Manager. Interpolate in OKLCH
  (`in oklch` on the web, `Gradient.colorSpace(.perceptual)` on iOS 18 and
  later). A bubble lifted out of the column, into a context-menu preview or
  a drag, keeps the colour it had at rest. Where a gradient can't be drawn
  (the message info preview, share previews), use the flat `mine`
  `#006071`.
- **Theirs:** `theirs` fill, `theirs-ink` text. No border, no shadow, no
  tail.
- Text: body. Padding 10 × 14 (desktop 8 × 12); bottom padding 8 when the
  meta line shows.
- Max width: 78 % of the chat column, and never more than 520.
- Radius 18. In a run, the corners on the sender's side that face another
  bubble of the run drop to 6. For theirs, on the leading side, given as
  top-leading, top-trailing, bottom-trailing, bottom-leading: first
  18/18/18/6, middle 6/18/18/6, last 6/18/18/18. Yours mirror onto the
  trailing side.
- Gaps: 2 inside a run, 12 between runs, 16 above and below a day
  separator.
- A run is consecutive messages from one sender within 5 minutes.
- Meta line, last bubble of a run only: the time and, for yours, the
  delivery glyph. bubbleMeta, trailing-aligned, 2 below the text. Tapping
  any bubble shows its own meta.
- Group chats: sender name above the run (meta 600, `ink-2`, aligned with
  the bubble text), avatar 28 beside the last bubble, 8 gap. Not in
  one-to-one chats.
- **Group chats, sender tints** (user decision, 2026-12-10): each sender's
  bubbles take the pale form of their avatar tone, so a run's colour
  matches the avatar beside it. Yours stay the gradient; one-to-one chats
  keep `theirs`. Each of the six tones has a strong form (`tone-*`) and a
  pale form (`tint-*`, light oklch L 92.5 % C 0.04, dark L 30 % C 0.02;
  mint 0.012 so it never reads as dark green; light slate C 0.026 so it
  doesn't match `mine`). Olive is `#E3EBC9` / `#2D2F23`. Text `ink` (13 : 1
  light, 11 : 1 dark).
- Screen readers get each bubble as one element: "You" or the sender's
  name, then the text. Its value is the time and delivery state. Reply and
  React are custom actions (TalkBack accessibility actions on Android).

**Inside a bubble.** Tints follow the theirs column unless the table says
otherwise.

| Part | Yours | Theirs | Tint |
| --- | --- | --- | --- |
| Text | `mine-ink`, white | `theirs-ink` | `ink` |
| Meta (time, delivery) | `mine-meta` | `ink-3` | `ink-2` |
| Reply quote fill | `mine-quote-fill` (black 14 %) | `quote-fill` (ink 6 %) | `quote-fill` |
| Reply quote bar | white | `accent` | `accent` |
| Reply quote name, 600 | white | `accent-hover` | `accent-hover` |
| Reply quote text | `mine-meta` | `ink-2` | `ink-2` |
| @mentions and links | white, 600, underlined | `accent`, 600, underlined | `accent`, 600, underlined |
| Voice play glyph and played bars | white | `accent` | the sender's `tone-*` |
| Voice unplayed bars | `mine-wave-rest` (white 45 %) | `waveform-rest` (ink 30 %) | `waveform-rest` |
| Voice duration | `mine-meta` | `ink-2` | `ink-2` |
| File tile | white 18 %, glyph white | `surface-2`, glyph `accent` | `surface-2`, glyph `accent` |
| File name | white | `ink` | `ink` |
| File detail | `mine-meta` | `ink-3` | `ink-2` |
| Edit or jump highlight | white stroke, 2 | `accent` stroke, 2 | `accent` stroke, 2 |
| Text selection | `mine-selection` (white 35 %) | system | system |
| Find-in-chat match | `mine-search-hit` (black 28 %), text stays white | `search-hit` (accent 22 %) | `search-hit` |
| Focus ring on a part | white, 2 px | `focus-ring` | `focus-ring` |

Mentions and links are underlined because colour alone can't mark them on
the gradient, and the rule holds on every bubble for consistency.

- **Reply quote:** inset 4 from the bubble edge, radius 14, padding
  8 × 12, a 2 wide bar (radius 1) and a 10 gap. Name in meta 600 ("You"
  for yourself), one line of text in the quote role. The reply text follows
  with padding 6 × 10.
- **Reactions:** chips 4 below the bubble, starting 8 in from its outer
  edge (the leading edge for theirs, the trailing edge for yours), 4 apart.
  Height 24, radius full, padding 0 × 8, emoji 14, count in badge role.
  Others' reactions: `fill` with a 1 `line-soft` ring, count `ink-2`.
  Including yours: `accent-soft`, count `accent`.
- **Photo:** edge to edge, radius 18 (run corners apply), max 240 × 320
  (desktop 320 × 400). Time on a pill at the bottom-trailing corner, 8 in:
  `photo-meta-bg` (black 55 %; white text holds 4.7 : 1 even over a white
  photo), white bubbleMeta, height 20, padding 0 × 8. Photos ignore Smart
  Invert. Screen readers hear "Photo", then the caption, then the sender.
  Tapping opens the photo viewer (`SCREENS.md` §15).
- **File:** width 260, padding 10. Tile 40, radius 8, glyph 20. Name in the
  preview role at 500, middle-truncated so the extension shows; "PDF ·
  2.4 MB" in meta.
- **Voice message:** width 250, padding 10 × 14. A bare play glyph 14 with
  the hit area of section 4, no filled circle. Dense waveform: bars 2 wide,
  2 apart, radius 1, 4–28 high, filling the width between play and
  duration. Duration in the timer role, tabular, trailing-aligned. Sender,
  forward and record live outside the bubble. Screen readers get one
  element, "Voice message, 0:40", whose value is "0:12 of 0:40", adjustable
  to seek 5 s at a time; its button reads "Play" or "Pause".
- **Deleted:** no fill, 1 ring of `ring-translucent`, glyph 14 and preview
  text in `ink-3`: "Message deleted" (yours: "You deleted this message").

**At accessibility sizes:** bubble text scales and the bubble grows down,
never past the 78 % or 520 width. The meta line wraps under the text.
Reactions wrap onto further rows. The sender avatar stays 28; sender names
wrap to 2 lines.

**Focus:** bubbles are focusable on desktop and iPad (arrow keys move
between them; Menu or Shift+F10 opens message actions on Linux). The ring
sits 2 outside the bubble with a ground-coloured gap, radius 20 at 18
corners and 8 at 6 corners. The gap is required: the ring alone is 1.1 : 1
against the top of your gradient. Parts inside a bubble (photo, file card,
reply quote, voice play) are their own Tab stops, with the ring colour from
the table above, drawn inside the bubble at offset 2.

### 7.4 Delivery states

| State | Shape | In your bubble | In the chat list | Meaning |
| --- | --- | --- | --- | --- |
| Waiting | clock | `mine-meta` | `ink-3` | Saved locally. A device may already be carrying the message while confirmation is pending. |
| Sent | one tick | `mine-meta` | `ink-3` | Left this device on a route to theirs |
| Delivered | two ticks | `mine-delivered` (3.5 : 1) | `ink-3` | Reached at least one of their devices |
| Read | a filled disc with two ticks cut out | `mine-read`, white | `read` (5.1 : 1) | Opened; absent if they turned receipts off |
| Not sent | alert circle | not shown inside the bubble | `danger` | Gave up or was refused |

SVG, in a 24 viewBox: the disc is `circle r=11`; the ticks are
`M15.5 8.5 9 15l-3-3` and `m19 10.5-4.5 4.5-.8-.8`, stroke 2.2, round caps.
Glyph 14 in bubbles, 16 in the list.

Waiting is normal for Mycel, not an error, so it stays grey. A failed
message keeps its bubble; the alert circle and "Not sent · Retry" sit under
the bubble, trailing-aligned, badge role in `danger`. They sit outside
because `danger` is 1.1 : 1 on the gradient. Tapping the bubble offers
Retry and Delete. Screen readers hear the state names in the table.

**At accessibility sizes:** glyphs keep their size; "Not sent · Retry"
wraps under the bubble.

**Focus:** "Not sent · Retry" is a button with the standard ring. The
glyph inside the meta line is not a separate stop; the bubble's value
carries the state.

### 7.5 Day separator

bubbleMeta 600, `ink-3`, centred, no line and no pill, 16 above and below.
"Today", "Yesterday", the weekday within the last week, then "3 December",
with the year once it is not the current year ("3 December 2025"). Dates
use the locale's format. Screen readers treat it as a heading.

**At accessibility sizes:** it scales and wraps; nothing else changes.

**Focus:** not focusable.

### 7.6 Composer

On the chat ground, padding 8 × 12 plus the bottom safe-area inset. No bar
fill and no hairline.

- Row: leading button, field, trailing button, gaps 8, aligned to the
  bottom so the buttons stay put as the field grows.
- Buttons: 40 circles, glyph 22 `ink-2`, no fill.
- Field: `fill`, radius 20, minimum height 40, padding 9 × 16, body text,
  placeholder "Message" in `ink-3` (4.94 : 1). In dark the field takes a
  1 px `line` ring, because `fill` and `theirs` are 1.02 : 1 there. Grows
  to 6 lines, then scrolls; the radius stays 20. Its accessibility label
  is "Message {first name}" (the chat name in groups).
- Trailing button: mic when the field is empty. With text, send: an
  arrow-up glyph in `mine-ink` (white, stroke 2.25) on a 40 `mine` circle,
  in both themes, so the send button matches your bubbles (6.3 : 1). It is
  the one filled button on the chat screen.
- Return sends on Mac, Linux, iPad and Android with a hardware keyboard;
  Shift-Return adds a newline. On-screen keyboards insert a newline.
- Pasting or dropping an image or file stages it as an attachment.

States:

- **Empty:** plus, "Message", mic.
- **Typing:** plus, text, send.
- **Recording:** tap the mic to start, on every platform. Leading becomes a
  bin (discard). The field shows an 8 `danger` dot, the timer (timer role)
  and live bars (2 wide, `ink-3`) growing in from the trailing edge.
  Trailing is send.
- **Replying:** the field gains a quote at its top: inset 4, radius 16,
  `quote-fill`, padding 8 top, 8 trailing, 8 bottom, 10 leading, a 2
  `accent` bar, "Replying to Priya" in meta 600 `accent`, one line in the
  quote role `ink-2`, close glyph 18 `ink-3` with a full hit area. Text
  below with padding 5 × 12.
- **Editing:** the same quote with a pencil glyph 16 `accent` and "Editing
  message". Trailing is a check on the `mine` circle. Escape or close
  cancels.

**At accessibility sizes:** the field's text scales and the field grows to
6 lines, then scrolls. The buttons keep 40 and stay bottom-aligned. The
reply quote wraps to 2 lines.

**Focus:** the buttons take the ring around their circle. The field shows
focus with its caret and draws no ring, because on desktop it holds focus
almost all the time.

### 7.7 Headers

- **Chats header (phone):** large title "Chats" (display) 16 from the
  edge, in a 44 row; it collapses to a centred title (title role) on
  scroll. Trailing: ring buttons for new chat and for you (your avatar 28
  inside the ring), which opens the You menu. Search field 12 below.
- **Ring button:** 40 circle (desktop 32), 1 `line` ring inside, glyph 20
  at 1.75, `ink`. The standard icon button inside content on every
  platform.
- **Chat header:** height 56 (desktop 52). Back 40 (glyph 22), avatar 40
  (desktop 32), name in the title role, status in meta `ink-2` after an 8
  dot. Status words: "Nearby" (nearby dot), "Online" (online dot), "Not
  reachable right now" (no dot). Group chats show "4 people".
- **Apple conversation header** keeps the avatar, name, status and controls
  sharp while messages scroll underneath. Fade the blurred material into the
  conversation over the lower portion of the header and 12 points beyond it.
  Omit the divider. Keep messages clear of the status icons and allow the
  first message to scroll fully into view. Use a solid background with Reduce
  Transparency, during search and while Mac call controls are visible.
- **Mac window:** the system title bar with a unified toolbar; the window
  title is the open chat. Call, Video and Chat Info are toolbar items. No
  custom drag area and no traffic-light inset. At 1100 × 720, use a 280
  sidebar, 500 conversation and 320 inspector. The three headers align at
  52. Group the sidebar toggle with New Chat (76 × 32) and group Voice
  Call, Video Call and Chat Info (112 × 32). The open inspector gives Chat
  Info an `accent-soft` capsule. Place the 256 × 32 search field directly
  below the toolbar.
- **Linux window** uses a 300-wide sidebar by default. Its 52-high header
  centers Chats between New chat and Main menu. Header buttons are 34 × 34,
  radius 8, transparent at rest. Search chats is 34 high with 12 side insets.
  The conversation header has a bottom hairline and follows the system
  window control layout.
- **Desktop sidebar:** `surface`, white in light like the chat beside it,
  with a 1 px `line-soft` hairline between them. Its header follows the
  chat header. No sidebar material or vibrancy on Mac, no libadwaita grey on
  Linux, and no lockup.

**At accessibility sizes:** the large title wraps rather than truncates.
In the chat header the status moves under the name, and the name wraps to 2
lines, then ends with an ellipsis. Header heights grow.

**Focus:** back, the avatar-and-name button (it opens chat info) and the
call buttons take the ring, radius full on circles.

### 7.8 Search field

Height 40 (desktop 32), radius full, `surface-3` fill, padding 0 × 14,
search glyph 18 `ink-3`, gap 8, body text. The placeholder ("Search", or
the screen's own prompt such as "Find a person") is `ink-2`: `ink-3`
measured 4.43 on dark `surface-3`. The field's accessibility label is the
same as its visible prompt.

Focused: `raised` fill, the 2 px `focus-ring` at offset 2, glyph `ink-2`,
and a clear button: an 18 `ink-3` circle with a cross in the ground colour,
with the full hit area. Matches in results use `search-hit`.

**At accessibility sizes:** the field grows with its text; the glyph and
clear button stay their size and centre on the first line.

**Focus:** the focused state above is its focus ring. The clear button is a
separate stop with its own ring.

### 7.9 Buttons

Height 44 (desktop 32), radius full, padding 0 × 20 (desktop 0 × 14),
button role. One primary per view.

| Kind | Fill | Label | Pressed |
| --- | --- | --- | --- |
| Primary | `accent` | `accent-ink` | `accent-hover` |
| Secondary | `raised` + 1 `line` ring inside | `ink` | `surface-2` |
| Quiet | none, padding 0 × 12 | `accent` | `surface-2` |
| Destructive | `danger-soft` | `danger` | `danger-soft` darkened by `ink` 6 % |

Disabled: 40 % opacity, no pressed state. Secondary keeps its `line` ring
on white and on `fill` alike. On a `fill` ground (the request banner, a
settings group) the Quiet and Secondary pressed states use `fill-pressed`.
On iPad and with a pointer, buttons take the platform's hover effect.

**At accessibility sizes:** the label wraps to 2 lines and the button grows
taller. Buttons side by side stack, full width, when they no longer fit on
one line, the primary on top.

**Focus:** the ring at offset 2, radius full. On a primary button the gap
shows the ground between button and ring.

### 7.10 Toggle and segmented control

- **Toggle:** track 44 × 26 (desktop 32 × 18), radius full, inset 2; thumb
  22 (desktop 14) with the `thumb` shadow.
  - On: `accent` track. Thumb white in light, `accent-ink` in dark.
  - Off: `surface-3` track with a 1.5 ring in `toggle-off-ring` (3.2 : 1),
    and the same ring on the white thumb.
  - The whole row toggles, not just the track. It is announced as a switch
    named by the row's label; Space toggles it on Mac and Linux.
  - The thumb moves on `ease-move`, 200 ms. Reduce Motion: it cross-fades.
- **Segmented:** height 32 (desktop 28), `surface-3` track, radius full,
  inset 2, segments 2 apart, padding 0 × 14. Selected: `raised` with the
  `segment` shadow, meta 600 `ink`. Others meta 500 `ink-2`. Two to four
  segments, each with the full hit area.

**At accessibility sizes:** a settings toggle drops below its label,
aligned with the label's start. A segmented control that no longer fits on
one line becomes a list of the same options, one per row, with a check on
the chosen one.

**Focus:** a toggle's focus is its row's (7.11), not the track's. In a
segmented control the focused segment takes the ring, radius full; arrow
keys move between segments.

### 7.11 List section

For settings, profile and chat info. Ground `bg`.

- Label: sectionLabel `ink-3`, sentence case, 16 in from the group edge, 8
  above the group. Screen readers treat it as a heading.
- Group: `fill`, radius 16, no ring and no shadow. Pressed row:
  `fill-pressed`.
- Row: 52 (desktop 40), padding 0 × 16, gap 12. Optional icon tile 28,
  radius 8, `fill`, glyph 16 `ink-2`. On a `fill` group the tile shows no
  edge and the glyph stands alone; the tile keeps the label column aligned.
  Label body `ink`. Value in preview `ink-3`. Chevron 16 `ink-3` (forward,
  so it mirrors), or a toggle.
- Detail line (optional): meta `ink-2`, 2 below the label, up to 3 lines.
  The row grows past 52 (40) with 10 top and bottom padding; the icon tile
  and the trailing toggle stay centred on the row. It explains or warns; it
  never repeats a toggle's state.
- Action row: an icon tile and a label in `accent`, no chevron and no
  trailing control. It does something in place ("Restart Mycel"); a
  chevron promises a page. A destructive action row ("Erase this profile")
  has its label in `danger`.
- Hairline `line-soft` from the label start (56 with an icon, 16 without)
  to the trailing edge.
- Footnote: footnote role `ink-3`, 8 below the group, 16 in. 24 between
  sections.

**At accessibility sizes:** the value moves under the label; a toggle drops
below the label; the detail line has no line limit. The icon tile stays 28
and aligns to the label's first line.

**Focus:** rows inside a group draw the ring inside the row, inset 4 from
its edges, radius 12 (16 − 4), so it is never clipped by the group or its
neighbours.

### 7.12 Sheet header

Sheet: `raised`, top radius 24, `shadow-pop`, over the `scrim`. Desktop
menus, popovers and dialogs that Mycel draws are the same: `raised` with
`shadow-pop`. Phone sheets have a grabber 36 × 5, `line`, 6 from the top,
only where dragging dismisses the sheet. Header 56 including the grabber:
title in the title role, centred; leading quiet "Cancel" (400); trailing
quiet action (600) such as "Create" or "Done". Both slots are at least 88
wide so the title stays centred. A title too long for the space between
the slots wraps to a second line and the header grows; it is never cut off
with "…". Enters with `ease-enter` 450 ms, leaves with `ease-exit` 220 ms.
Escape closes; Return activates the trailing action when it is enabled.

On Apple the header may be the system toolbar, with Cancel in the
cancellation placement and the action in the confirmation placement; the
words and their order stay.

**At accessibility sizes:** the title takes its own line under Cancel and
Done, and may wrap to 3 lines. Cancel and Done keep their full words.

**Focus:** Cancel and the action take the ring; on open, focus goes to the
first field, or to the title for screen readers.

### 7.13 Empty state

Centred in the free space. First-run Chats carries the lockup at 32; every
other empty state uses a 28 glyph in `ink-3` instead. Title emptyTitle 24
below the lockup (16 below a glyph), body preview `ink-2`, max 280 wide, 6
below, one primary button 20 below. The copy says what is missing and the
one next step. First-run Chats: "No chats yet" / "Add someone by their
code, or meet nearby and swap codes in person." / "Start a chat".

**At accessibility sizes:** the max width becomes the column width minus
32, and the content scrolls if it doesn't fit.

**Focus:** the button takes the ring.

### 7.14 Message-request banner

Shown in a chat from someone not in your contacts. It replaces the composer
until answered; their messages show above it as usual.

- `fill`, radius 20, padding 16, 12 from the screen edges. "Delete" stays
  white with its ring, so it shows on the grey card.
- Avatar 40, then the title "Jonas Berg wants to message you" (name role,
  up to 3 lines) and one line of body in the preview role, `ink-2`.
- Buttons 16 below: "Block" (quiet, `danger` label) on the leading side;
  "Delete" (secondary) and "Accept" (primary) on the trailing side, 8 apart.
- No tinted card and no ochre.

**At accessibility sizes:** the buttons stack, full width: Accept on top,
then Delete, then Block.

**Focus:** each button takes the ring. The banner is one group for screen
readers, read title first.

### 7.15 Toast and notice

- **Toast:** an `ink` pill, minimum height 44, padding 0 × 18 (with an
  action: 18 leading, 6 trailing), toast role in `accent-ink`. The action is
  toast 600 in the other theme's `accent`: `#6AD9DA` on the dark pill in
  the light theme, `#006674` on the light pill in the dark theme. `shadow-pop`. Centred, 12 above the composer or the bottom
  edge.
  - 4 s, or 6 s with an action; on Android, the recommended timeout for
    that duration. It stays while it has focus or the pointer, and while a
    screen reader is on, until dismissed or replaced. Screen readers hear it
    as an announcement.
  - One at a time; a new one replaces the old.
  - Deleting a message: on Mac, ⌘Z undoes it through the undo manager with
    no time limit. On iPhone the "Message deleted" toast with "Undo" stays
    until the next send or navigation.
- **Notice:** inline in the chat, centred, max 280, footnote role `ink-3`
  with a 14 glyph. For encryption, waiting and membership changes. The
  waiting notice: "You can still send messages. Other Mycel devices can
  pass them along to {First name}." (`SCREENS.md` §4).

**At accessibility sizes:** the toast wraps to 3 lines, keeps a minimum
height of 44 and its full radius. The notice's max width becomes the column
width minus 32.

**Focus:** the toast's action takes a ring in the action's own colour,
because `focus-ring` is too close to the pill in the light theme. Notices
are not focusable.

### 7.16 Loader

The mark tumbling in 3D.

- The bare mark, on every ground: 24 inline, 40 for a screen or panel, 96
  on black (onboarding).
- One cycle is 3.2 s, linear, repeating: rotateX 360°, rotateY 720°,
  rotateZ 360° together.
- Every platform plays the frames rendered from the 3D mark
  (`design/brand/mark-3d/loader/`, 192 frames at 60 fps). Use the smallest
  render at or above the box's pixel size (48, 96 or 192).
- Shown only after 400 ms of waiting, then for at least 600 ms.
- The launch screen carries no mark. If Chats isn't ready 400 ms after the
  launch screen, the 40 loader shows centred on the ground.
- Reduce Motion: no rotation; opacity 0.6 ↔ 1 over 1.6 s.
- The loader ignores Smart Invert, and is hidden from screen readers; the
  view it belongs to says "Loading".

**At accessibility sizes:** unchanged.

**Focus:** not focusable.

### 7.17 Mark alone

There is no black mark tile in the apps or on the web (retired 11 December
2026). Where the wordmark cannot fit, the bare mark stands alone, at 20,
24, 32, 40 or 64, with no tile, ring, shadow or bevel. Otherwise use the
lockup (section 9). App icons are the only place the mark sits on a black
square.

**At accessibility sizes:** unchanged. **Focus:** not focusable.

### 7.18 Incoming call

True black, the same in both themes. Caller avatar 96 (their photo if they
have one), name in callName white 24 below it, then a line in the preview
role, `on-black-2`: the call type and how it reaches you ("Audio call ·
Nearby"). Controls at the bottom:

- Decline and accept: 64 circles, glyph 28 white, stroke 2. Decline is
  `on-black-danger` with the handset turned 135°; accept is
  `on-black-accept`. These never take dark-theme values (dark `danger`
  `#EC8A77` would be wrong here). Labels in meta, `on-black-3`, 8 below.
- Decline on the leading side, accept on the trailing side, centres 112
  apart, so decline comes first in reading order on every platform and in
  both directions. A video call adds "Accept with video" as a third 64
  circle (`on-black-accept`, camera glyph) on the trailing side; the three
  centres are 96 apart.
- Message ("I'll call you back"): 48 circle, `on-black-fill`, glyph 22
  white, 28 above the row.
- When the app isn't in front, the system call UI takes over: CallKit on
  iPhone, a CallStyle notification with a full-screen intent on Android.
  On Mac and Linux this screen is shown with a ringtone and a notification
  with Accept and Decline (`SCREENS.md` §7).
- Screen readers: the screen is modal, focus lands on the caller's name,
  and the order is name, call type, Accept, Decline, Message. It is
  announced as "Incoming call from {name}", or "Incoming call" when Show in
  alerts is Nothing.

**At accessibility sizes:** the name wraps to 2 lines, then ends with an
ellipsis. Labels wrap under their circles. If the controls no longer fit,
the Message button moves below the row.

**Focus:** the ring is `focus-ring` (the light `accent` holds 3.5 : 1 on
black), radius full.

### 7.19 Attachment and transfer states

Photos, files and voice messages go through these states. Text follows the
part colours in 7.3.

| State | File card | Photo | Voice message |
| --- | --- | --- | --- |
| Sending | A determinate ring 24 inside the tile, stroke 2, track at 30 % of the progress colour (white in yours, `accent` in theirs); a 10 cross inside it cancels. Detail: "1.1 of 2.4 MB" | The photo shows at once from the local copy; a 40 ring on a `photo-meta-bg` circle, centred, with a cross to cancel | The ring replaces the play glyph |
| Waiting (no route yet) | Clock in the meta line, as for text. Detail: "Waiting · 2.4 MB" | Shows normally; the clock is in the time pill | Shows normally; clock in the meta line |
| Receiving | The ring in the tile, in the bubble's colours. Detail: "1.1 of 2.4 MB" | Placeholder (below) with the 40 ring centred | Ring replaces the play glyph |
| Receiving, sender unreachable | Detail: "Waiting for {first name} · 2.4 MB" | Placeholder, no ring | Ring at its last value, duration hidden |
| Not sent | "Not sent · Retry" under the bubble (7.4) | same | same |
| Couldn't receive | Alert-circle glyph in the tile; detail "Couldn't download · Retry" in `danger` (on yours: `mine-meta`) | Placeholder with the alert circle; tap retries | Alert circle replaces play; tap retries |
| Out of space | Detail "Not enough space on this device" in `danger` | same, under the placeholder | same |
| Too large | Never staged. Toast: "This file is too large to send. The limit is {limit}." | same | n/a |

- **Placeholder:** before a photo arrives or decodes, a box at the photo's
  aspect ratio from its metadata (4:3 when unknown), within the photo max
  sizes, filled `fill`, with a 24 photo glyph in `ink-3` centred. It
  cross-fades to the image in 150 ms; Reduce Motion keeps the fade, without
  blur.
- When the total size is unknown, the ring is replaced by the 24 loader.
- Progress is part of the element's value for screen readers: "Sending,
  45 percent", "Waiting", "Couldn't download".
- Rings use `ease-move` between progress values; Reduce Motion jumps.

**At accessibility sizes:** the detail line wraps to 2 lines under the
file name. Rings keep their size.

**Focus:** the cancel and retry targets are the part's own focus stop
(7.3).

### 7.20 Long content

- **Unbroken strings and URLs** in bubbles break anywhere rather than
  overflow (`overflow-wrap: anywhere` or the toolkit's equivalent). Links
  stay tappable across the break.
- **Emoji-only messages** of 1 to 3 emoji, with no text, show at 40 with no
  bubble fill; the meta line sits under them as under a photo. Four or more
  emoji are ordinary text.
- **Names:**
  - Chat list rows, sender labels in groups, Nearby row items: one line,
    end ellipsis (2 lines at accessibility sizes).
  - Chat header: one line, end ellipsis; the status is never truncated, the
    name gives way.
  - Request banner title: up to 3 lines, then an ellipsis.
  - Incoming call: 2 lines, then an ellipsis.
  - Chat info and profile header: up to 3 lines.
  - Names and group names are at most 64 characters. Fields show a counter,
    "{n} left", once 10 characters remain.
- **File names:** one line, middle-truncated so the extension shows.
- **Counts:** "99+" above 99; the badge widens to fit the text at any size.
- **Message previews:** one line, end ellipsis, with line breaks shown as
  spaces.

**At accessibility sizes:** the line counts above are the minimums; they
grow as each element's own rule says.

### 7.21 Your profile photo

Decided 14 December 2026 at the user's request (HIG audit §9).

- **Where you set it:** the You menu (iPhone, iPad), the General pane of
  Settings (Mac), the profile sheet (Android, Linux), and the optional
  onboarding step. Pick from the photo library, take a photo, or on Mac and
  Linux choose a file or drop one onto the avatar. Flows and words:
  `SCREENS.md` §9.
- **Crop:** on black, a circular window the column width minus 32
  (desktop: 320), the image outside it under black 55 %. Pinch and drag on
  touch; drag and scroll to zoom on desktop. The photo must cover the
  circle; it can't be zoomed out past that.
- **Who sees it:** the photo travels exactly like your name, to every chat
  you can write in, end-to-end encrypted. It is never in your contact code,
  your QR code or the nearby advertisement, so people nearby never see it.
- **Where it shows:** every avatar of you: chat list, chat header, group
  avatars, contact and group info, call screens, alerts (when Show in
  alerts names the sender), and the Watch. Without a photo, the avatar
  falls back to initials on the pale tint.
- **Drawing:** the photo fills the circle and keeps the 1 px `avatar-edge`
  ring, so a white photo still has an edge. Presence dots and group-avatar
  rings apply as for initials. Avatars with photos ignore Smart Invert.
- **The image:** square, 512 × 512, JPEG at about 0.8 quality (typically
  40–80 KB, hard cap 256 KB). EXIF and location data are stripped before it
  leaves the device.
- **Older builds** show initials for people with a photo; nothing else
  breaks. The core and protocol change is in HIG audit §9.

**At accessibility sizes:** avatars keep their size.

**Focus:** your own avatar, where it opens the photo options, takes the
ring around the circle. The drop target on Mac and Linux shows the drop
state from `SCREENS.md` §16 while a file is dragged over it.

## 8. Platforms: layout, what may differ and what must not

### Layout by width

| Width | Platforms | Layout |
| --- | --- | --- |
| Compact | iPhone; iPad in compact width (Slide Over, narrow Split View); Android below 600 dp; Linux windows below 700 px | A stack: Chats, then a chat. Chat info is a pushed page or a sheet |
| Regular | Android 600–839 dp | Sidebar (Chats) beside the open chat. Chat info opens as a sheet |
| Expanded | Android 840 dp and wider; Mac; Linux 700 px and wider; iPad at regular width | Sidebar, chat and the inspector: chat info as a trailing column |

- **Widths:** sidebar 280–440, ideal 280 on Mac, 300 on Linux and 375 on iPad, resizable by dragging its edge
  (Mac `.pointerStyle(.columnResize)`). Inspector 280–400, ideal 320. The
  inspector is a column only while the chat column keeps at least 420;
  below that it closes (Mac) or chat info opens as a sheet (iPad, Android,
  Linux).
- **Bubble width** is always measured from the chat column, never the
  display (7.3).
- **Hiding the sidebar:** Mac View › Show/Hide Sidebar (⌃⌘S), and it hides
  by itself when the window narrows. iPad: the split view's own button and
  edge swipe. Linux and Android show one pane below their thresholds.
- **Minimum windows:** Mac 760 × 520. Linux 360 × 520 (one pane below
  700 px). iPad and Android follow the system.
- **iPad** uses `NavigationSplitView` with a hideable sidebar at regular
  width, and is designed as its own layout, not a stretched phone:
  - the menu commands and keyboard shortcuts of the Mac work there;
  - hardware Return sends, Shift-Return adds a newline;
  - chat info opens in the inspector;
  - images can be dropped and pasted into a chat;
  - buttons take the pointer hover effect;
  - sizes are the phone sizes.

### Keyboard

The same commands on every platform with a keyboard; ⌘ on Apple, Ctrl on
Android and Linux.

| Command | Apple | Android, Linux |
| --- | --- | --- |
| New chat | ⌘N | Ctrl+N |
| Find (chat list, or in a chat) | ⌘F; Find Next ⌘G, Previous ⇧⌘G | Ctrl+F |
| Settings | ⌘, | Ctrl+, |
| Show or hide chat info | ⌥⌘I | — |
| Reply to the focused message | ⌘R | — |
| Delete the focused message | ⌘⌫ | — |
| Contacts | ⌥⌘C | — |
| Quit | ⌘Q | Ctrl+Q (Linux) |

Mac menus: a Chat menu (Find in Chat, Find Next, Find Previous, Show/Hide
Chat Info, Voice Call, Video Call, Pin, Mute, Archive, Delete Chat…) and a
Message menu (Reply, React…, Edit, Forward…, Copy, Delete). Message
Requests and Archived Chats sit under View. Linux has a shortcuts window;
Android lists them with Meta+/.

### May differ

- Window chrome. Mac: the system title bar and unified toolbar. Linux: a
  GNOME header bar with client-side decorations. Phones: the system status
  bar, dark icons on light screens and light icons on black ones.
- The navigation container (the table above).
- Back. iPhone and iPad: edge swipe. Android: predictive back. Desktop: no
  back button in the split view; Escape closes sheets.
- Launch: iOS and Android show a launch screen in the first screen's ground
  (white in light, `bg` in dark) with no mark; the Android splash icon is
  transparent. Mac and Linux open the window directly.
- Appearance: Apple follows the system appearance and has no Theme setting.
  Android and Linux keep an in-app Theme setting that defaults to System;
  Linux reads the XDG portal colour scheme.
- System pickers, share sheets, notifications, context-menu presentation,
  text-selection handles, scroll physics and haptics stay native.
- Icons: SF Symbols on Apple, Lucide on Android and Linux (section 5).
- Toolbar buttons in native window chrome use the platform's toolbar style
  with our glyphs.

### Must not differ

- Palette and colour roles, including ochre for nearby and sea-glass only
  for online and accept.
- Grounds. In light every ground is white on every platform and on the
  website: no `systemGroupedBackground` grey or Mac sidebar material, no
  Material surface tint, no libadwaita window or sidebar grey.
- Type: Inter, its roles, sizes, weights and line heights. Spacing, radii.
- Bubble shape, the gradient and its anchoring, colours, grouping and meta
  placement.
- List-row anatomy, the trailing slot, badges, pills and presence shapes.
- Avatars: circles, tints, initials, photos, group construction.
- Delivery glyphs and their meanings.
- The composer and its states, the request banner, toasts and notices.
- Our toggle and segmented control (all four toolkits can restyle them).
- Focus rings and hit-area minimums.
- No Material You dynamic colour on Android, and no Liquid Glass or other
  blur on our content on Apple. System chrome may do what the OS does.
- The lockup, the loader and the black moments.
- Motion curves and durations.
- Words: `SCREENS.md` strings, and the vocabulary in section 2.

## 9. Logo lockup

Wherever the logo appears, except app icons, the mark has the wordmark
"Mycel" beside it.

- **On light grounds:** the bare mark, wordmark black (`#000`). No tile.
- **On black and on the dark theme's grounds:** the bare mark, wordmark
  white.
- **App icons:** the mark alone on black, no wordmark.

Construction, with H the height of the mark:

- Gap from mark to wordmark: 0.28 H.
- Wordmark: Inter Semibold, size 0.5625 H, tracking −0.02 em. Its cap
  height (0.41 H) is centred on the mark.
- Clear space: 0.5 H on every side.
- Minimum: H 20 (wordmark 11.25).
- Sizes in use: 40 at the end of onboarding; 32 on first-run Chats and the
  desktop empty state; 24 in the About footer of Settings (iPhone, iPad,
  Android, Linux). On black: 96 to 200 in onboarding. The Mac's About is
  the standard About panel, which shows the app icon.
- Not in the sidebar header, not on the launch screen, not in headers.
- The wordmark ships as outlined vectors (SVG, vector drawable, PDF), never
  as live text, so it is identical on all platforms.
- Never recolour the wordmark, add effects, set it in another font, stack
  it under the mark, or put the mark in a tile or box.

## 10. Token changes

All applied; `tokens.json` is the record. This list says what changed and
when, so older code and boards can be read.

**10–11 December 2026.**

1. The serif is dropped; `display` is Inter semibold.
2. Every type role has phone and desktop sizes with line heights; new roles
   `name`, `emptyTitle`, `callName`, `bubbleMeta`, `badge`.
3. Radii `icon 8`, `quote 14`, `field 20`, `sheet 24`, `full 999`.
4. Spacing `xxs 2`, `l2 20`, `xxxl 48`.
5. Sizes from section 4, `presenceRatio 0.25`, `hitTarget 44`.
6. The loader tumble: 3200 ms linear, turns x 1, y 2, z 1.
7. Motion `swapMs 150`, `toggleMs 200`.
8. Named alphas: `quote-fill`, `ring-translucent`, `scrim`, `focus-ring`,
   `photo-meta-bg`, `on-black-2`, `on-black-3`, `on-black-fill`, and
   `brand-black`.
9. Shadows `thumb` and `segment`.
10. `ink-3` darkened, then darkened again for the white ground: light
    `#646774`, dark `#858897`.
11. The white light ground: `bg` and `surface` white, `fill` and
    `fill-pressed` roles, `theirs` grey 2, `line-soft` `#DBDDE8`, the 1 px
    ring in light `shadow-pop`.

**14 December 2026** (HIG audit and gap audits).

12. `fonts`: Inter and Inter Display, bundled; `mono` for the website only.
13. Type roles `quote`, `toast`, `timer`, `footnote` and `button` added;
    `caption` removed; every role has `relativeTo`; `code` is Inter with
    `tnum` and `zero`.
14. Your bubble: `mine-top`, `mine-bottom`, `mine-ink`, `mine-meta`,
    `mine-delivered`, `mine-read`, and the alphas `mine-quote-fill`,
    `mine-wave-rest`, `mine-selection`, `mine-search-hit`.
15. Avatars: `avatar-ink-*` for each tone and `avatar-edge`. Ochre replaced
    by olive (`tone-olive`, `tint-olive`, `avatar-ink-olive`).
16. `toggle-off-ring`, `on-black-danger`, `on-black-accept`.
17. `focus-ring` at full strength; `photo-meta-bg` at 55 %;
    `waveform-rest` at ink 30 %; `search-hit`; the dark `scrim` is black
    50 %.
18. `increasedContrast` overrides and `increasedAlpha` values.

There are no mark-tile tokens: `markTileRatio`, `mark-tile` and
`mark-tile-ring-dark` were proposed before the tile was retired and were
never added.

## 11. Open items

**Paper is behind this file.** Until it is redrawn, this file wins. Needed:

- dark versions of every element section and of the main screens: chat
  list, one-to-one and group chats, the composer in all states, settings,
  a sheet over the scrim, the toast, the request banner, the selected
  desktop row, the Mac window;
- accessibility-size (AX5), increased-contrast and right-to-left passes;
- iPad, Android medium and expanded, and Linux window layouts;
- keyboard focus on a desktop chat (a row, your bubble, theirs);
- the screens `SCREENS.md` defines but Paper lacks (gap audit H1 and the
  missing-mocks table);
- stale text on board 09: the composer field "raised" (and its grey-bar
  mock), list groups and the request banner "raised", reactions "raised
  fill", search "ring at 45 %", the toggle with no off ring, the bubble
  inside-spec (quote white 18 %, photo pill 40 %, voice rest 18 %, file
  white 60 %), white delivered ticks, and a gradient interpolated per bubble
  in oklab;
- board 08 card 7 ("the one gradient is the flat periwinkle wash"), and
  board 08 › Sizes in use, "24 · desktop sidebar";
- board 12 › Mark alone, which still shows the retired black tile;
- the rows "Who can message you" and "Typing indicator" and "Linked devices"
  under Privacy, none of which match `SCREENS.md`;
- the 09 › 08 footnote "Nothing passes through a server", which is false
  because the wake service is a server. Use "Messages go device to device."

**Open in the spec.**

- `tokens.json` `avatar.initials` still says "first 2 UTF-16 code units".
  The 14 December decision is grapheme clusters (7.2); the tokens text
  needs the same change.
- The Watch has no spec: screens, states and copy.
- App icons: a layered icon with dark, tinted and clear variants; unmasked
  Mac layers; the Android monochrome layer and notification icon; Linux
  scalable, sized and symbolic icons; a simpler silhouette for 32 px and
  below.
- Android edge-to-edge insets, and whether predictive back animates the
  chat view.
- The pale mark is faint on white (about 1.3–1.5 : 1, estimated); whether
  the light-appearance render gets a deeper edge.
- The photo pill under Reduce Transparency and Increase Contrast (opaque
  or not).
- The request-banner body and the waiting notice describe behaviour;
  confirm the wording against what the core does.
- The attachment size limit ({limit} in 7.19) comes from the core.

**Closed.**

- `ink-3` contrast (2026-12-11): darkened rather than restricted to glyphs,
  so the three text levels stay.
- White light ground (2026-12-11): section 2, "Light grounds".
- Reply-quote name contrast (2026-12-14): `accent-hover`, 6.3 : 1 on light
  `theirs` and 10.1 : 1 in dark.
- Ochre avatar tone (2026-12-14): replaced by olive.
- A contact's shared photo (2026-12-14): the profile photo, 7.21.
- Dark send button (2026-12-14): `mine` with `mine-ink` in both themes.
- Mac sidebar: it stays custom (no sidebar material) and gains hide and
  show; iPad uses `NavigationSplitView`.
