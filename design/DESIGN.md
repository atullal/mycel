# Mycel design

This is the design spec the Mac, iPhone, Android and Linux apps are built
from. It records the decisions taken from the moodboard, the type, spacing
and radius scales, the size and colour of every core element, what each
platform may do its own way, and the logo rules.

Colours are named by their token in `design/tokens.json` (`ink-2`,
`accent-soft`, and so on). Sizes are pt on Apple, dp on Android and px on GTK
at scale 1. Where a desktop size differs from the phone size it is given as
"phone (desktop)".

The drawn reference is the Paper file "Mycel · Moodboard": board
08 · Decisions and board 09 · Elements. If this file and the boards disagree,
this file wins and the board gets fixed.

## Contents

1. Decisions
2. Rules that hold everywhere
3. Type
4. Spacing, radii, sizes
5. Icons
6. Elevation
7. Elements
8. Platforms: what may differ and what must not
9. Logo lockup
10. Token changes
11. Open items

## 1. Decisions

The eight open questions from board 07, answered on board 08.

1. **Direction.** Pearl calm leads, with the spacing, weights and bubble
   shapes of Hatypo Studio's "Messages" shot (dribbble 25429596). The
   editorial direction is dropped. Since 2026-12-11 the light ground is
   white, not pearl grey; the pearl lives on in the mark. Tactile depth survives only as the shadow
   on floating layers.
2. **Flat or depth.** Content is flat: fills and hairlines. Only layers that
   float above content get a shadow (`shadow-pop`): menus, the reaction
   picker, toasts, sheets. No blur or glass materials, because GTK and
   Android Views cannot draw them the same way.
3. **Avatars.** Circles. A contact's own photo when they share one, otherwise
   initials on their tone. With no server most people will see initials, so
   initials must look finished. Circles mean people; rounded squares mean
   Mycel and your own devices.
4. **Bubbles.** Tailless, on both sides. Yours `mine`, theirs `theirs`. In
   the light theme theirs are light grey on a white ground (decided
   2026-12-11; until then they were white on a pearl-grey ground). Runs are
   shown by a 6 corner on the sender's side, not a tail. Time and delivery
   appear once, inside the last bubble of a run.
5. **Tabs.** None, on any platform. Chats is the one screen. When someone is
   in range, a Nearby row of avatars appears at the top of Chats. Calls live
   inside each chat. Settings, linked devices and message requests open from
   the Chats header. Desktop shows the same list as a sidebar.
6. **Black.** Launch, onboarding, incoming and active calls are `#000`.
   Inside the app, black is not used as a ground: the mark sits bare on
   every ground (decided 2026-12-11; the black mark tile is retired). The
   dark theme keeps the tinted night palette from
   the tokens; it is not true black.
7. **Iridescence.** The mark only. The pearl finish lives in the mark bitmap,
   so it shows wherever the mark does (loader, lockup, launch) and
   nowhere else: no sheen on bubbles, no gradient empty states.
8. **Serif.** Nowhere. Mycel is sans only, in each platform's system UI font.
   Hierarchy comes from size and weight. The only fixed letterforms are the
   wordmark's, outlined from Inter Semibold.

## 2. Rules that hold everywhere

- Light theme: a white ground. `bg`, `surface` and `raised` are all white,
  and grey is kept for things that sit on the ground (decided 2026-12-11;
  see "Light grounds" below). The dark theme keeps its tinted night layers.
  Periwinkle (`accent`) for the one main action on a screen.
- Ochre (`nearby`) means nearby: reachable over the local network or
  Bluetooth. It is used for nothing else.
- Sea-glass (`online`, `call-accept`) means online, or accept a call. Both
  share `tone-mint`'s value, so the palette has one mint; a mint avatar is
  still only a person's tone. Sea-glass is used for nothing else. No dark green anywhere.
- `danger` is for decline, delete, block, failed delivery and the recording
  dot.
- `read` is only the read-receipt glyph. It shares `tone-tide`'s value.
- One state, one signal. A dot, a glyph or a pill, never two colours for the
  same thing.
- Naming: "Chats" is the list and the section. A thread is a "chat"; with
  more than two people, a "group chat". "Message" is only what is inside a
  chat. Never "conversation". The product is "Mycel". Sentence case, British
  spelling, no exclamation marks.
- Motion: enter 450 ms `ease-enter` (0.05, 0.7, 0.1, 1); exit 220 ms
  `ease-exit` (0.3, 0, 0.8, 0.15); layout moves on `ease-move`. No bounce,
  no spring overshoot. Respect reduced motion everywhere.
- Three text levels: `ink`, `ink-2`, `ink-3`. `ink-3` text sits only on
  `bg`, `surface`, `surface-2`, `raised`, `fill`, `fill-pressed` and
  `theirs`, where it holds at least 4.5 : 1 in both themes (table below).
  On any coloured fill (`mine`, `accent-soft`, `nearby-soft`, a `tint-*`)
  secondary text steps up to `ink-2`, or `mine-meta` inside your bubbles.
  Glyphs in `ink-3` need only 3 : 1, which they hold on every ground.
- Hit targets are at least 44 × 44 on phones, whatever the drawn size.
- Text scales with the system setting (Dynamic Type, Android font scale, GTK
  text scaling). Rows grow taller; fixed-width slots stay fixed.

### Light grounds (decided 2026-12-11)

The user's decision: in the light theme, in every app and on the website,
the background is white, not grey; bubbles may be grey. The light theme now
has one white, two greys and two hairlines. The dark theme is unchanged.

| Step | Light value | Tokens | Used for |
| --- | --- | --- | --- |
| White | `oklch(100% 0 0)` `#FFFFFF` | `bg`, `surface`, `raised` | Every ground: chat, chat list, desktop sidebar, headers, settings, chat info, sheets, menus, popovers. Also white controls: secondary buttons, the selected segment, the focused search field |
| Grey 1 | `oklch(95.6% 0.009 275)` `#EEF0F7` | `fill`, `surface-2` | Things that sit on the ground: settings groups, the composer field, the request banner, others' reaction chips. Pressed rows and buttons on white |
| Grey 2 | `oklch(92.8% 0.014 275)` `#E4E7F1` | `theirs`, `surface-3`, `fill-pressed` | Others' bubbles in one-to-one chats. Search field, segmented track, toggle-off track, muted badge. Pressed on a grey 1 fill |
| Hairline | `oklch(90% 0.014 275)` `#DBDDE8` | `line-soft` | Dividers in lists and groups, the line between sidebar and chat, a header's edge once content scrolls under it, the ring on others' reactions |
| Ring | `oklch(87.5% 0.016 275)` `#D2D5E1` | `line` | Ring buttons, secondary buttons, the sheet grabber. Unchanged |

- **Nothing white sits on white without an edge.** Flat things on the
  ground take a grey fill. Controls that stay white keep a `line` ring
  (secondary and ring buttons). Floating layers keep `shadow-pop`, which in
  the light theme now starts with a 1 px ring of `ink` at 5 %, as
  `shadow-sheet` already did, so a white menu has an edge on a white
  window.
- **Panels no longer separate by fill.** The desktop sidebar and the chat
  are both white, divided by a 1 px `line-soft` hairline. Headers are white
  and show their `line-soft` hairline only once content scrolls under them.
- **Pressed is one step darker than what it sits on:** `surface-2` on white,
  `fill-pressed` on `fill`.
- **`fill` and `fill-pressed` are roles, not new colours.** In light they
  share grey 1 and grey 2. In dark, `fill` is `raised` and `fill-pressed`
  is `surface-2`, so every dark element looks as it did before.
- **Grey is for one-to-one chats.** Group chats keep the sender tints
  (decided 2026-12-10, section 7.3). Yours stay `mine`.
- **A grey bubble needs no ring.** `theirs` stands 1.24 : 1 against white;
  iMessage's grey (`#E9E9EB`) stands at 1.21 : 1. iMessage and Signal both
  draw the grey bubble with no ring or shadow. The text inside the bubble carries
  the meaning, so WCAG 1.4.11 does not ask for 3 : 1 on its edge.
- **Grey 1 and grey 2 are two steps on purpose.** Settings groups and the
  composer carry `ink-3` text and must stay light enough for 4.5 : 1;
  bubbles need the darker step to show against white. The composer field
  is lighter than the bubbles above it, so it never reads as a message.
- **The palette shrank** from 33 to 31 light values. Retired: `#F9FAFD`
  (old `surface`), `#F1F2F8` (old `surface-2`, merged into grey 1) and
  `#E4E6ED` (old `line-soft`, replaced by `#DBDDE8` so a hairline still
  shows on grey 1). The old pearl ground `#EEF0F7` is now grey 1, and the
  old `surface-3` is now also `theirs`. `ink-3` light moves from 53 % to
  51.5 % lightness, `#646774`, so it holds 4.5 : 1 inside the grey bubble;
  hue and chroma are unchanged.

**Contrast, light theme** (WCAG 2.2; dark values are unchanged and given
for reference). Text needs 4.5 : 1 (1.4.3); glyphs and dots need 3 : 1
(1.4.11).

| Ground | Light value | `ink-3` light, before 2026-12-11 | `ink-3` light, now | `ink-3` dark |
| --- | --- | --- | --- | --- |
| `bg` | white | 4.65 | 5.62 | 5.55 |
| `surface` | white | 5.07 | 5.62 | 5.26 |
| `raised` | white | 5.29 | 5.62 | 4.70 |
| `fill` | grey 1 | new | 4.94 | 4.70 |
| `surface-2` | grey 1 | 4.74 | 4.94 | 4.93 |
| `theirs` | grey 2 | 5.29 | 4.55 | 4.81 |
| `fill-pressed` | grey 2 | new | 4.55 | 4.93 |
| `surface-3` * | grey 2 | 4.28 | 4.55 | 4.43 |
| `accent-soft` † | | 4.28 | 4.55 | 3.92 |
| `nearby-soft` † | | 4.28 | 4.55 | 3.67 |
| `mine` † | | 4.09 | 4.35 | 3.64 |
| `tint-*` † | | 4.18–4.30 | 4.44–4.57 | 3.85–3.91 |

\* Only the search placeholder and glyph sit on `surface-3`.
† Not used for `ink-3` text: selected rows and tints use `ink-2`, your
bubbles use `mine-meta`. `accent-soft` now passes in light, but the rule
stays because it fails in dark.

| Pair, light | Ratio | Needs |
| --- | --- | --- |
| `ink` / `ink-2` / `ink-3` on white | 16.90 / 7.48 / 5.62 | 4.5 |
| `ink` / `ink-2` / `ink-3` on grey 1 | 14.85 / 6.57 / 4.94 | 4.5 |
| `theirs-ink` on `theirs` | 13.68 | 7 |
| `ink-2` on `theirs` (voice-note duration) | 6.06 | 4.5 |
| `ink-2` on a `tint-*` | 5.91–6.08 | 4.5 |
| `mine-meta` on `mine` | 5.06 | 4.5 |
| `accent` on white / grey 1 / `theirs` | 6.03 / 5.30 / 4.88 | 4.5 |
| `danger` on white / grey 1 | 6.57 / 5.77 | 4.5 |
| `ink-3` glyphs on any ground in the table above | 4.35 or more | 3 |
| `online` dot on white / grey 1 | 4.82 / 4.23 | 3 |
| `nearby` dot on white / grey 1 | 3.62 / 3.18 | 3 |
| `read` glyph on `mine` | 3.96 | 3 |

Edges, for orientation (not WCAG minimums): `theirs` on white 1.24,
`mine` on white 1.29, grey 1 on white 1.14, `line-soft` on white 1.35 and
on grey 1 1.19 (the old hairline on the old `surface` was 1.19), `line` on
white 1.46, `fill-pressed` on `fill` 1.08. `ink-2` to `ink-3` is now
1.33 : 1 (was 1.41); `ink-3` is also always the smaller type role.

## 3. Type

Sans only. Each platform uses its system UI font:

| Platform | Family | Semibold (600) is drawn as |
| --- | --- | --- |
| Apple | SF Pro (system font; Text and Display optical sizes are automatic) | Semibold |
| Android | Roboto (`sans-serif`, `sans-serif-medium`) | Medium (500); Roboto has no 600 |
| Linux, GNOME 48 and later | Adwaita Sans | SemiBold |
| Linux, older GNOME | Cantarell | SemiBold (variable Cantarell) or Bold |
| Paper and fallback | Inter | SemiBold |

The scale. Sizes are size/line height.

| Role | Phone | Desktop | Weight | Tracking | Used for |
| --- | --- | --- | --- | --- | --- |
| display | 32/38 | 24/30 | 600 | −0.02 em | "Chats" large title, screen titles |
| emptyTitle | 20/26 | 17/22 | 600 | −0.01 em | empty-state title |
| callName | 28/34 | 24/30 | 600 | −0.01 em | caller name on black |
| title | 17/22 | 15/20 | 600 | 0 | chat header name, sheet title, collapsed title |
| name | 16/22 | 14/18 | 600 | 0 | names in rows, request banner title |
| body | 16/22 | 14/20 | 400 | 0 | message text, composer, list row labels |
| preview | 15/20 | 13/18 | 400 | 0 | row previews, list values, empty-state body |
| meta | 13/16 | 12/16 | 400 | 0 | times, statuses, footnotes, quote names (600) |
| bubbleMeta | 12/16 | 11/14 | 400 | 0 | time inside bubbles, day separator (600) |
| badge | 12/16 | 11/14 | 600 | 0 | counts, pills, reaction counts |
| sectionLabel | 13/16 | 11/14 | 600 | 0 | list section labels, sentence case |
| code | 15/20 mono | 15/20 mono | 500 | 0 | pairing codes, safety numbers |

Numbers in times, durations, counts and timers use tabular figures. No
all-caps labels in the apps.

## 4. Spacing, radii, sizes

**Spacing.** A 4-based scale. The tokens `xs 4`, `s 8`, `m 12`, `l 16`,
`xl 24`, `xxl 32` stay. The elements also use 2 (inside a bubble run, meta
gap) and 20 (button padding, empty-state gaps), and 48 for generous section
spacing; see Token changes.

**Radii.**

| Radius | Value | Used for |
| --- | --- | --- |
| `r-sm` | 6 | joined corners inside a bubble run |
| icon | 8 | settings icon tile, file tile inside a bubble |
| `r-md` | 10 | selected row on desktop |
| quote | 14 | reply quote inside a bubble (18 − inset 4) |
| `r-lg` | 16 | list section groups, quote inside the composer field |
| `r-bubble` | 18 | bubbles, photos |
| field | 20 | composer field, request banner |
| sheet | 24 | top corners of sheets |
| full | 999 | buttons, pills, chips, search, toasts, badges, toggles |
| app icon | 0.225 × size | the black app-icon square only |

Nested corners follow one rule: inner radius = outer radius − inset, never
below zero.

**Sizes.**

| Thing | Phone | Desktop |
| --- | --- | --- |
| Chat list row | 76 | 60 |
| Settings row | 52 | 40 |
| Chat header | 56 | 52 |
| Button | 44 | 32 |
| Ring icon button | 40 (44 hit) | 32 |
| Composer field, min | 40 | 36 |
| Search field | 40 | 32 |
| Segmented control | 32 | 28 |
| Toggle | 44 × 26 | 32 × 18 |
| Avatars | 24, 32, 40, 48, 64, 96 | list 40, header 32 |

## 5. Icons

One icon set on every platform, not SF Symbols or Material Symbols: stroke
icons on a 24 grid with round caps and joins, drawn in the style of Lucide
(ISC licence). Ship them as SVG (Linux), vector drawables (Android) and
template PDF or SF-style symbol assets (Apple).

- Stroke matches the neighbouring text: 1.75 at 20–22 next to 16–17 text;
  2 at 14–16 for glyphs next to 12–15 text.
- Sizes: 22 in the composer and back button, 20 in ring buttons, 16 in rows
  and settings tiles, 14 for delivery and inline notices.
- Colour is `ink` for actions, `ink-2` for secondary actions, `ink-3` for
  status glyphs.
- Swapping one icon for another (mic to send) is a 150 ms cross-fade with a
  4 px blur on the outgoing glyph. Reduced motion: plain cross-fade.

## 6. Elevation

- Flat: rows, bubbles, headers, the composer, list groups. Separation comes
  from fills and 1 px hairlines (`line-soft` inside lists and between
  panels, `line` for rings). In the light theme every ground is white
  (decided 2026-12-11), so flat things that sit on it take a grey fill
  (`fill`, `theirs`, `surface-3`), white controls keep a `line` ring, and
  panels are divided by hairlines alone. See "Light grounds" in section 2.
- Floating: menus, context menus, the reaction picker, toasts, sheets,
  popovers. These take `shadow-pop` (sheets on desktop: `shadow-sheet`).
  In the light theme both begin with a 1 px ring of `ink` at 5 %, so a
  white layer keeps an edge over a white window.
- Sheets and dialogs dim what is behind with `ink` at 30 %.
- In the dark theme, higher layers are lighter (`surface` → `surface-2` →
  `raised`) as well as shadowed.
- Rings and hairlines that sit over mixed backgrounds use translucent ink
  (12 %) rather than a solid grey.

## 7. Elements

### 7.1 Chat list row

On `surface`, white in the light theme. Phone height 76: padding 14 × 16,
avatar 48, gap 12.
Desktop height 60: padding 10 × 12, avatar 40, gap 10.

- Line 1: name (name, `ink`) then any inline glyph, and the time in a
  trailing slot. Time is meta, `ink-3`.
- Line 2: preview (preview, `ink-2`, one line, end ellipsis) and the
  trailing slot for a badge, pin or pill.
- The trailing slot is fixed at 72 wide (desktop 60), right-aligned, on
  both lines, so every preview truncates at the same x.
- Hairline 1 px `line-soft` from the text start (x 76) to the right edge.
  None under the last row, none around a selected row.
- Pressed: `surface-2`. Selected (desktop): `accent-soft`, radius 10, inset
  8 from the sidebar edges; the time and any `ink-3` glyph in it step up to
  `ink-2`, because `ink-3` on `accent-soft` is 3.9 : 1 dark (4.55 : 1
  light), and one rule serves both themes.

States:

| State | Treatment |
| --- | --- |
| Unread | Preview in `ink`; time in `accent`, 600; count badge `accent` fill, `accent-ink` text |
| Pinned | Pin glyph 16 `ink-3` in the trailing slot when there is no badge; pinned chats sort first |
| Muted | Bell-off glyph 14 `ink-3`, 6 after the name; badge becomes `surface-3` fill, `ink-2` text |
| Group chat | Group avatar; preview starts "Priya: " in `ink`, 500 |
| Message request | "Request" pill: height 20, padding 0 × 8, `accent-soft`, `accent` badge text; no presence dot |
| Nearby | Ochre presence dot on the avatar |
| Online | Sea-glass presence dot on the avatar |
| Draft | "Draft" in `accent`, 500, then the draft in `ink-2` |
| Typing | "Typing…" in `accent` replaces the preview; group chats: "Priya is typing…". No animated dots in the list |
| Your last message | Delivery glyph 16 before the preview (see 7.4) |

Badge: height 20, min width 20, radius full, padding 0 × 6, badge type,
tabular. Above 99 shows "99+".

### 7.2 Avatars and presence

- Circles. Initials in 600 white on the person's tone (`toneFor`,
  `initials` in tokens.json). Initials size by avatar: 24 → 10, 32 → 13,
  40 → 16, 48 → 18, 64 → 24, 96 → 36. A shared photo fills the circle.
- Group avatar: two circles of 0.625 × the slot (30 in 48, 25 in 40). The
  back one top-right, the front one bottom-left with a 2 ring in the ground
  colour. They show the two most recent senders. Below 48, the back circle
  drops its initials.
- Presence dot: 0.25 × the avatar (12 on 48, 10 on 40, 8 on 32), with a 2
  ring in the ground colour, bottom-right so its ring box touches the
  avatar's bottom-right corner. `nearby` beats `online` when both apply. No
  dot on 24 avatars or on the 96 profile avatar, which states presence in
  text.
- Every dot has an accessibility label ("Nearby", "Online").
- Nearby row (top of Chats when anyone is in range): items 76 wide, 12
  apart, avatar 64 inside a 2 `nearby` ring with a 2 gap, first name below
  in meta, `ink`.

### 7.3 Bubbles

Chat ground is `bg`, white in the light theme.

- Theirs: `theirs` fill, `theirs-ink` text. Yours: `mine` fill, `mine-ink`
  text. No border, no shadow, no tail. In the light theme `theirs` is grey 2
  (decided 2026-12-11; it was white on the pearl ground). It stands apart
  from the white ground by fill alone, as in iMessage (section 2, "Light
  grounds").
- Text: body. Padding 10 × 14 (desktop 8 × 12); bottom padding 8 when the
  meta line shows.
- Max width: 78 % of the message column on phones, 520 on desktop.
- Radius 18. In a run, the corners on the sender's side that face another
  bubble of the run drop to 6. For theirs (left): first 18/18/18/6, middle
  6/18/18/6, last 6/18/18/18 (top-left, top-right, bottom-right,
  bottom-left). Mirror for yours.
- Gaps: 2 inside a run, 12 between runs, 16 above and below a day separator.
- A run is consecutive messages from one sender within 5 minutes.
- Meta line, last bubble of a run only: time and, for yours, the delivery
  glyph. bubbleMeta, `mine-meta` on yours, `ink-3` on theirs, right-aligned,
  2 below the text. Tapping any bubble shows its own meta.
- Group chats: sender name above the run (meta 600, `ink-2`, aligned with the
  bubble text), avatar 28 beside the last bubble, 8 gap. Not in one-to-one
  chats.
- Group chats, sender tints (user decision, 2026-12-10): each sender's
  bubbles take the pale form of their avatar tone, so a run's colour matches
  the avatar beside it. Yours stay `mine`; one-to-one chats keep `theirs`.
  The grey `theirs` of 2026-12-11 does not replace the tints.
  These are not new hues. Each of the six tones has a strong form (avatars,
  `tone-*`) and a pale form (`tint-*`), made by one rule at the tone's hue:
  light oklch L 92.5 % C 0.04, dark L 30 % C 0.02 (mint 0.012, so it never reads as dark green). One exception: light
  slate uses C 0.026, or it matches `mine`, and pale ochre is `nearby-soft`
  itself, which already sat at that value. Text `ink` (13 : 1 light,
  11 : 1 dark). Meta on a tint is `ink-2` (5.9 : 1 or better), because
  `ink-3` falls to 4.4 : 1 on some tints in light and 3.9 : 1 in dark.
  Voice notes, files and replies sit inside the tinted bubble; photos stay
  edge to edge. Preview: `design-refs/group-tints/preview.png`.

Inside a bubble:

- **Reply quote:** inset 4 from the bubble edge, radius 14, fill `ink` at
  6 %, padding 8 × 12 with a 2 wide `accent` bar (radius 1) and 10 gap.
  Name in meta 600 `accent` ("You" for yourself), one line of text 14/18
  `ink-2`. The reply text follows with padding 6 × 10.
- **Reactions:** chips 4 below the bubble, starting 8 in from its outer
  edge (left for theirs, right for yours), 4 apart. Height 24, radius full,
  padding 0 × 8, emoji 14, count badge type. Others' reactions: `fill` with
  a 1 `line-soft` ring, count `ink-2` (until 2026-12-11 `raised`, which
  would vanish on the white ground; `fill` is `raised` in the dark theme).
  Includes yours: `accent-soft`, count `accent`.
- **Photo:** edge to edge, radius 18 (run corners apply), max 240 × 320
  (desktop 320 × 400). Time on a pill at bottom-right, 8 in: black at 40 %,
  white bubbleMeta, height 20, padding 0 × 8.
- **File:** width 260, padding 10. Tile 40, radius 8, white at 60 % on yours
  (`surface-2` on theirs: in light, grey 1 on the grey 2 bubble, a tile a
  step lighter than the bubble), file glyph 20 `accent`. Name 15/20 500,
  middle-truncated so the extension shows; "PDF · 2.4 MB" in meta.
- **Voice note** (revised 2026-12-10 after the user's reference): width
  250, padding 10 × 14. A bare play glyph 14 in the bubble's colour with a
  32 hit area, no filled circle. Dense waveform: bars 2 wide, 2 apart,
  radius 1, 4–28 high, filling the width between play and duration. The
  played part uses the bubble's colour, the rest `ink` at 18 %. Duration
  12/16 `ink-2`, tabular, right-aligned. "The bubble's colour" is `accent`
  on `theirs` and `mine`, and the sender's `tone-*` on a group tint. Sender,
  forward and record live outside the bubble (name above the run, actions
  in the message menu).
- **Deleted:** no fill, 1 ring of `ink` at 12 %, glyph 14 and 15/20 text in
  `ink-3`: "Message deleted" (yours: "You deleted this message").

### 7.4 Delivery states

| State | Glyph | Colour | Meaning |
| --- | --- | --- | --- |
| Waiting | clock | `ink-3` / `mine-meta` | No route yet; sends by itself when either side is nearby or online |
| Sent | single check | `ink-3` / `mine-meta` | Left this device on a route to theirs |
| Delivered | double check | `ink-3` / `mine-meta` | Reached at least one of their devices |
| Read | double check | `read` | Opened; absent if they turned receipts off |
| Not sent | alert circle | `danger` | Gave up or was refused; "Not sent · Retry" under the bubble |

Glyph 14 in bubbles, 16 in the list, stroke 2. Waiting is normal for Mycel,
not an error, so it stays grey. "Not sent · Retry" sits under the bubble,
right-aligned, badge type in `danger`; tapping the bubble offers Retry and
Delete.

### 7.5 Day separator

bubbleMeta 600, `ink-3`, centred, no line and no pill, 16 above and below.
"Today", "Yesterday", the weekday within the last week, then "3 December",
with the year once it is not the current year ("3 December 2025").

### 7.6 Composer

On the chat ground, padding 8 × 12 plus the bottom safe-area inset. No bar
fill and no hairline.

- Row: leading button, field, trailing button, gaps 8, aligned to the
  bottom so the buttons stay put as the field grows.
- Buttons: 40 circles (44 hit area), glyph 22 `ink-2`, no fill.
- Field: `fill`, radius 20, min height 40, padding 9 × 16, body text,
  placeholder "Message" in `ink-3` (4.94 : 1). Grows to 6 lines, then
  scrolls; the radius stays 20. No ring. Until 2026-12-11 the field was
  `raised`, white on the pearl ground; in light it is now grey 1, a step
  lighter than others' bubbles, and in dark `fill` is `raised`, as before.
- Trailing button: mic when empty; send (arrow up, white, stroke 2.25) on a
  40 `accent` circle when there is text. Send is the one accent fill on the
  chat screen.

States:

- **Empty:** plus, "Message", mic.
- **Typing:** plus, text, send.
- **Recording:** tap the mic to start, on every platform. Leading becomes a
  bin (discard). The field shows an 8 `danger` dot, the timer (15/20,
  tabular) and live bars (2 wide, `ink-3`) filling from the right. Trailing
  is send.
- **Replying:** the field gains a quote at its top: inset 4, radius 16,
  fill `ink` at 6 %, padding 8 × 8 × 8 × 10, 2 `accent` bar, "Replying to
  Priya" in meta 600 `accent`, one line 14/18 `ink-2`, close glyph 18
  `ink-3`. Text below with padding 5 × 12.
- **Editing:** same quote with a pencil glyph 16 `accent` and "Editing
  message". Trailing is a check on the `accent` circle. Escape or close
  cancels.

### 7.7 Headers

- **Chats header (phone):** large title "Chats" (display) 16 from the edge,
  in a 44 row; it collapses to a centred title (title type) on scroll. Right:
  ring buttons for new chat and for you (your avatar 28 inside the ring),
  which opens settings, linked devices and message requests. Search field
  12 below.
- **Ring button:** 40 circle (desktop 32), 1 `line` ring inside, glyph 20 at
  1.75, `ink`. The standard icon button inside content on every platform.
- **Chat header:** height 56 (desktop 52), on `bg`; a `line-soft` hairline
  appears only once content scrolls under it. Back 40 (glyph 22, stroke 2),
  avatar 40 (desktop 32), name in title type, status in meta `ink-2` after
  an 8 dot. Status words: "Nearby" (ochre dot), "Online" (sea-glass dot),
  "Last seen 14:02" (no dot); group chats show "4 people". Actions: ring
  buttons for audio and video call.
- **Desktop sidebar** (decided 2026-12-11): `surface`, white in the light
  theme like the chat beside it, with a 1 px `line-soft` hairline the full
  height between them. Its header follows the chat header: white, with a
  `line-soft` hairline only once content scrolls under it. No sidebar
  material or vibrancy on Mac, and no libadwaita window grey on Linux.

### 7.8 Search field

Height 40 (desktop 32), radius full, `surface-3` fill, padding 0 × 14,
search glyph 18 `ink-3`, gap 8, body text, placeholder "Search". Focused:
`raised` fill, a 2 ring of `accent` at 45 % outside, glyph `ink-2`, and a
clear button: 18 `ink-3` circle with a white cross in a 28 hit area.

### 7.9 Buttons

Height 44 (desktop 32), radius full, padding 0 × 20 (desktop 0 × 14),
label 16/20 600 (desktop 13/16 600). One primary per view.

| Kind | Fill | Label | Pressed |
| --- | --- | --- | --- |
| Primary | `accent` | `accent-ink` | `accent-hover` |
| Secondary | `raised` + 1 `line` ring inside | `ink` | `surface-2` |
| Quiet | none, padding 0 × 12 | `accent` | `surface-2` |
| Destructive | `danger-soft` | `danger` | `danger-soft` darkened by `ink` 6 % |

Disabled: 40 % opacity, no pressed state. Focus (keyboard): 2 ring of
`accent` at 45 %, 2 outside.

Secondary stays white with its `line` ring on the white ground (decided
2026-12-11): the ring is its edge, on white and on a grey `fill` alike.
On a `fill` ground (the request banner, a settings group) the Quiet and
Secondary pressed states use `fill-pressed` instead of `surface-2`.

### 7.10 Toggle and segmented control

- **Toggle:** track 44 × 26 (desktop 32 × 18), radius full, inset 2; thumb
  22 (desktop 14) white with a 0 1 2 `ink` 20 % shadow. On: `accent` track.
  Off: `surface-3` track with a 1 ring of `ink` at 6 %. The thumb moves on
  `ease-move`, 200 ms.
- **Segmented:** height 32 (desktop 28), `surface-3` track, radius full,
  inset 2, segments 2 apart, padding 0 × 14. Selected: `raised` with a
  0 1 2 `ink` 12 % shadow, 13/16 600 `ink`. Others 13/16 500 `ink-2`. Two
  to four segments.

### 7.11 List section

For settings, profile and chat info. Ground `bg`, white in the light theme.

- Label: sectionLabel `ink-3`, sentence case, 16 in from the group edge, 8
  above the group.
- Group: `fill`, radius 16, no ring and no shadow (decided 2026-12-11).
  Until then it was `raised`, white on the pearl ground; in light it is now
  grey 1 on white, and in dark `fill` is `raised`, as before. Pressed row:
  `fill-pressed`.
- Row: 52 (desktop 40), padding 0 × 16, gap 12. Optional icon tile 28,
  radius 8, `accent-soft`, glyph 16 `accent`. Label body `ink`. Value
  preview `ink-3`. Chevron 16 `ink-3`, or a toggle.
- Detail line (optional): meta `ink-2`, 2 below the label, wraps to at
  most 3 lines. The row grows past 52 (40) with 10 top and bottom
  padding; the icon tile and the trailing toggle stay centred on the row.
  It explains or warns; it never repeats a toggle’s state.
- Action row: an icon tile and a label in `accent`, no chevron and no
  trailing control. It does something in place ("Restart Mycel"); a
  chevron promises a page.
- Hairline `line-soft` from the label start (56 with an icon, 16 without);
  1.19 : 1 on grey 1.
- Footnote: 13/18 `ink-3`, 8 below the group, 16 in. 24 between sections.

### 7.12 Sheet header

Sheet: `raised`, top radius 24, `shadow-pop`, scrim `ink` at 30 %. In the
light theme the sheet is white over a white screen; the scrim and the
shadow's 1 px ring separate them, not a fill. Desktop menus, popovers and
dialogs that Mycel draws are the same: `raised` with `shadow-pop`. Phone
sheets have a grabber 36 × 5, `line`, 6 from the top. Header 56 including
the grabber: title in title type, centred; leading quiet "Cancel" (400);
trailing quiet action (600) such as "Create" or "Done". Both slots 88 wide
so the title stays centred. A title too long for the space between the
slots wraps to a second line and the header grows; it is never cut off
with "…" (found on Android, 2026-12-11, with "Deliver while Mycel is
closed?"). Enters with `ease-enter` 450 ms, leaves with
`ease-exit` 220 ms.

### 7.13 Empty state

Centred in the free space. First-run Chats carries the lockup at 32; every
other empty state uses a 28 glyph in `ink-3` instead. Title emptyTitle 24
below the lockup (16 below a glyph), body preview `ink-2`, max 280 wide, 6
below, one primary button 20 below. The copy says what is missing and the
one next step. First-run Chats: "No chats yet" / "Add someone by their code,
or meet nearby and swap codes in person." / "Start a chat".

### 7.14 Message-request banner

Shown in a chat from someone not in your contacts. It replaces the composer
until answered; their messages show above it as usual.

- `fill`, radius 20, padding 16, 12 from the screen edges. Until
  2026-12-11 it was `raised`; it takes the composer field's grey because it
  stands where the composer would. "Delete" stays white with its ring, so
  it shows on the grey card.
- Avatar 40, then the title "Jonas Berg wants to message you" (name type)
  and one line of body 14/20 `ink-2`.
- Buttons 16 below: "Block" (quiet, `danger` label) on the left; "Delete"
  (secondary) and "Accept" (primary) on the right, 8 apart.
- No tinted card and no ochre.

### 7.15 Toast and notice

- **Toast:** `ink` pill, height 44, padding 0 × 18 (0 × 6 × 0 × 18 with an
  action), 15/20 500 `accent-ink`, action 15/20 600 in the dark-theme
  `accent` (`#A8B1F7`), `shadow-pop`. Centred, 12 above the composer or the
  bottom edge. 4 s, or 6 s with an action. One at a time; a new one
  replaces the old. Unchanged by the white ground: a dark pill needs no
  extra edge.
- **Notice:** inline in the chat, centred, max 280, 13/18 `ink-3` with a 14
  glyph. For encryption, waiting ("Ines is offline. Your messages will wait
  and send when one of you is back.") and membership changes.

### 7.16 Loader

The mark tumbling in 3D.

- The bare mark, on every ground: 24 inline, 40 for a screen or panel, 96
  on black screens (launch, onboarding).
- One cycle is 3.2 s, linear, repeating: rotateX 360°, rotateY 720°,
  rotateZ 360° together.
- Every platform plays the frames rendered from the 3D mark
  (`design/brand/mark-3d/loader/`, 192 frames at 60 fps) rather than
  tumbling a flat image, so the loader is identical everywhere (decided
  2026-12-11). The frames fill the box: the margin that keeps the mark
  inside the box at every angle is already in the render. Use the smallest
  render at or above the box's pixel size (48, 96 or 192).
- Shown only after 400 ms of waiting, then for at least 600 ms.
- Reduced motion: no rotation; opacity 0.6 ↔ 1 over 1.6 s.

### 7.17 Mark alone

Retired on 2026-12-11: there is no black mark tile in the apps or on the
web. Where the word cannot fit, the bare mark stands alone, at 20, 24, 32,
40 or 64, with no tile, ring, shadow or bevel. Otherwise use the lockup
(section 9). App icons are the only place the mark sits on a black square.

### 7.18 Incoming call

True black. Caller avatar 96, name callName white 24 below it, then a line
15/20 white at 60 %: the call type and how it reaches you ("Audio call ·
Nearby"). Controls at the bottom:

- Decline and accept: 64 circles, glyph 28 white, stroke 2. Decline
  `danger` with the handset turned 135°; accept `call-accept`. Labels 13/16
  white at 70 %, 8 below. Decline left, accept right, centres 112 apart, on
  every platform.
- Message ("I'll call you back"): 48 circle, white at 12 %, glyph 22 white,
  28 above the pair.
- When the app is closed, the system call UI takes over (CallKit on iPhone,
  a full-screen intent on Android). This screen is ours while the app is
  open, and on Mac and Linux.

## 8. Platforms: what may differ and what must not

**May differ:**

- Window chrome. Mac: traffic lights and a unified toolbar. Linux: a GNOME
  header bar with client-side decorations. Phones: the system status bar,
  dark icons on light screens and light icons on black ones.
- Navigation container. Phones: a stack (Chats, then a chat). Desktop: a
  sidebar with Chats beside the open chat, with chat info as an inspector or
  sheet. Neither uses a tab bar.
- Back. iPhone: edge swipe. Android: predictive back. Desktop: no back
  button in the split view; Escape closes sheets.
- System pickers, share sheets, notifications, context-menu presentation,
  text-selection handles, scroll physics and haptics stay native.
- The font family (section 3), and the weight that stands in for 600 on
  Android.
- Toolbar buttons that live in native window chrome use the platform's
  toolbar button style with our glyphs.

**Must not differ:**

- Palette and colour roles, including ochre for nearby and sea-glass only
  for online and accept.
- Grounds. In the light theme every ground is white on every platform and
  on the website (decided 2026-12-11): no `systemGroupedBackground` grey or
  Mac sidebar material on Apple, no Material surface tint on Android, no
  libadwaita window or sidebar grey on Linux. Grey comes only from our
  tokens (section 2, "Light grounds").
- Type sizes, weights and line heights; spacing; radii.
- Bubble shape, colours, grouping and meta placement.
- List-row anatomy, the trailing slot, badges, pills and presence dots.
- Avatars: circles, tones, initials, group construction.
- Delivery glyphs and their meanings.
- The icon set.
- The composer and its states, the request banner, toasts and notices.
- Our toggle and segmented control (all four toolkits can restyle them).
- No Material You dynamic colour on Android, and no Liquid Glass or other
  blur materials on our content on Apple. System chrome may do what the OS
  does.
- The lockup, the loader and the black moments.
- Motion curves and durations.
- Words: Chats, chat, group chat, message; never "conversation".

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
- Sizes in use: 40 (About, the end of onboarding), 32 (first-run Chats),
  24 (desktop sidebar header). On black: 96 to 200 on launch and onboarding.
- The wordmark ships as outlined vectors (SVG, vector drawable, PDF), never
  as live text, so it is identical on all four platforms.
- Never recolour the wordmark, add effects, set it in the system font,
  stack it under the mark, or put the mark in a tile or box.

## 10. Token changes

Not applied; for whoever owns `tokens.json`.

1. **Drop the serif.** Remove `fonts.display`. Set `type.display.family` to
   `ui`, weight semibold, tracking −0.02 em, sizes phone 32/38, desktop
   24/30. Move the empty-state title out of `display` into `emptyTitle`.
2. **Phone sizes.** Give each `type` entry a phone size and line height
   next to the existing desktop size, and add line heights to the desktop
   sizes, as in the table in section 3. New entries: `name`, `emptyTitle`,
   `callName`, `bubbleMeta`, `badge`. Change `sectionLabel` to sentence case
   at 13/16 phone. `bodyStrong` becomes `name`.
3. **Radii.** Add `icon 8`, `quote 14`, `field 20`, `sheet 24`, `full 999`,
   and `markTileRatio 0.225` with `markScale 0.8`.
4. **Spacing.** Add `xxs 2`, `l2 20` and `xxxl 48`.
5. **Sizes.** Add the size table from section 4 (row heights, button and
   field heights, ring button, toggle, avatar sizes, `presenceRatio 0.25`,
   `hitTarget 44`).
6. **Loader.** Replace the current loader values (1.8 s, eased, 12° tilt)
   with the tumble: `durationMs 3200`, linear, turns `{x: 1, y: 2, z: 1}`,
   `perspective` 4 × size, `markScale 0.72`, `showAfterMs 400`,
   `minVisibleMs 600`, reduced-motion pulse 1600 ms between 0.6 and 1.
7. **Motion.** Add `swapMs 150` (icon swap, 4 px blur) and `toggleMs 200`.
8. **Derived colours.** No new hues, but name the alpha values so every
   platform uses the same ones: `quote-fill` (ink 6 %), `ring-translucent`
   (ink 12 %), `scrim` (ink 30 %), `focus-ring` (accent 45 %),
   `photo-meta-bg` (black 40 %), `on-black-2` (white 60 %), `on-black-3`
   (white 70 %), `on-black-fill` (white 12 %), `mark-tile` (`#000`) and
   `mark-tile-ring-dark` (white 8 %). Add `brand-black` `#000` for the black
   moments.
9. **Shadows.** Add `thumb` (0 1 2, ink 20 %) and `segment` (0 1 2,
   ink 12 %).
10. **Assets, not tokens.** The wordmark (outlined Inter Semibold, SVG and
    PDF and vector drawable) and the lockup files at the sizes in section 9
    go in `design/brand/`.
11. **Darker `ink-3`.** Light `oklch(53% 0.022 278)`, `#686B79` (was
    62 %, `#838594`). Dark `oklch(63% 0.022 275)`, `#858897` (was 58 %,
    `#767A88`). Hue and chroma are unchanged; only lightness moves.
    Superseded in light by item 12.
12. **White light ground** (applied 2026-12-11). Light only; no dark value
    changed. `bg` and `surface` become white. `surface-2` becomes the old
    `bg`, `oklch(95.6% 0.009 275)`. `theirs` becomes `surface-3`'s value,
    `oklch(92.8% 0.014 275)`. `line-soft` becomes `oklch(90% 0.014 275)`,
    `#DBDDE8`. `ink-3` becomes `oklch(51.5% 0.022 278)`, `#646774`. New
    role tokens `fill` (light grey 1, dark = `raised`) and `fill-pressed`
    (light grey 2, dark = `surface-2`). `shadow-pop` light gains a first
    layer, a 1 px ring of `ink` at 5 %. See section 2, "Light grounds", for
    the values and the contrast table.

## 11. Open items

- The request-banner body and the waiting notice describe behaviour; confirm
  the wording against what the core does (contact adding on accept, how
  waiting messages are routed).
- Whether a contact's shared photo exists in the protocol. Initials are the
  default either way.
- The Nearby row and the "you" button in the Chats header are specified as
  parts here; the full Chats, chat, settings and call screens come next.
- The dark-theme versions of the elements follow the token pairs; they have
  not been drawn yet.
- Paper boards 08 and 09 still show the pearl light ground. Redraw them on
  white (section 2, "Light grounds"); until then this file wins.

**Closed: `ink-3` contrast (decided 2026-12-11).** `ink-3` carries times,
section labels, footnotes and notices, so restricting it to glyphs would
have pushed all of that up to `ink-2` and flattened the hierarchy to two
levels. It is darkened instead (section 10, item 11): light
`oklch(53% 0.022 278)` `#686B79`, dark `oklch(63% 0.022 275)` `#858897`.
Only lightness moves; hue and chroma stay those of the old `ink-3`, in the
`ink` and `ink-2` family. The palette does not grow.

Text now meets WCAG 2.2 AA (1.4.3, 4.5 : 1) on every ground it is allowed
on, and glyphs meet 1.4.11 (3 : 1) everywhere. In dark, on `bg`, `ink` /
`ink-2` / `ink-3` read 15.8 / 8.7 / 5.6 : 1, and `ink-2` to `ink-3` is
1.58 : 1.

Later the same day the white light ground (section 2, "Light grounds")
moved light `ink-3` once more, to `oklch(51.5% 0.022 278)` `#646774`, so it
holds 4.5 : 1 inside the grey `theirs` bubble. On white, `ink` / `ink-2` /
`ink-3` read 16.9 / 7.5 / 5.6 : 1, and `ink-2` to `ink-3` is 1.33 : 1. The
full contrast table, before and after, is in section 2. The earlier step,
from 62 % to 53 %, took `ink-3` on the old pearl `bg` from 3.21 to
4.65 : 1.

**Closed: white light ground (decided 2026-12-11).** The user asked for a
white background in the light theme in every app and on the web, with
grey bubbles allowed. Applied as section 2, "Light grounds"; item 12 in
section 10 lists the token changes.

**Open: reply-quote name contrast.** The quote name is `accent` on the
quote fill (`ink` at 6 %) inside a bubble. On light `theirs` that is now
4.36 : 1, below 4.5. It was already below on `mine` (4.16) and the tints
(4.24–4.35), so this is not new to the grey bubble. A fix without a new
colour: the quote name in `accent-hover` (5.67 : 1 on grey 2 in light).
It needs a dark check before it is adopted.
