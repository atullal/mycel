# Design tokens

`tokens.json` is the one place Mycel's colours, derived alpha colours, shadows, radii, ratios, spacing, type scale, sizes, motion, loader and avatar rules are defined. DESIGN.md says what they are for. Every client reads a file generated from it. The values mirror `apps/host/src/theme.css` on the brand branch.

## Change a token

1. Edit `design/tokens.json`. Each colour keeps its original CSS string (`css`) and its sRGB hex (`hex`). The generator refuses to run if they disagree.
2. Run `node scripts/gen-design-tokens.mjs`.
3. Commit the generated files with the change. `node scripts/gen-design-tokens.mjs --check` exits non-zero if any of them is stale.

Never edit a generated file. Each starts with a "Do not edit" header.

## What it writes

| Platform | Files |
| --- | --- |
| Web | `design/tokens.css` |
| Apple | `apps/apple/Shared/MycelTokens.swift` |
| Android | `res/values/mycel_tokens.xml`, `res/values-night/mycel_tokens.xml`, `MycelTokens.java` |
| Linux | `apps/linux/mycel-tokens.css`, `mycel-tokens-dark.css`, `mycel-tokens-vars.css` (GTK 4.16 and later), `mycel_tokens.py` |

## Chat appearance

The app default uses the base `colors` table. In `chatColors`, each stable
ID overrides a subset of the accent and outgoing-message colours with a
light and dark OKLCH pair. Petrol currently inherits the base values. When
changing the default, retain the previous palette under its original ID.
Add localized names in each picker when adding a palette. Never use a
translated label, list position or raw colour as a saved preference.

The generator writes `MycelChatColors.swift`, `MycelChatColors.java`,
`CHAT_COLORS` in Python and the Apple accent asset. Run
`node scripts/check-design-contrast.mjs` to verify every palette. The website
uses generated `--band-*` values on black backgrounds.

Keep each new option independent of chat color. Missing and unrecognized
values fall back to the app default. Resetting one option must preserve
the other options, the draft and the chat history.

## Names

Take the CSS variable, drop `--`, then:

| CSS | Swift | Android | GTK |
| --- | --- | --- | --- |
| `--ink-2` | `MycelTokens.ink2` | `@color/mycel_ink_2` | `@mycel_ink_2` |
| `--tone-mint` | `MycelTokens.toneMint` | `@color/mycel_tone_mint` | `@mycel_tone_mint` |
| `--r-lg` | `MycelTokens.rLg` | `@dimen/mycel_r_lg` | |
| spacing `m` | `MycelTokens.spaceM` | `@dimen/mycel_space_m` | `SPACE_M`, `var(--mycel-space-m)` |
| `--quote-fill` | `MycelTokens.quoteFill` | `@color/mycel_quote_fill` | `@mycel_quote_fill` |
| `--type-body-size` | `MycelTokens.Typography.body.current` | `@dimen/mycel_type_body`, `MycelTokens.TYPE_BODY` | `TYPE_DESKTOP["body"]` |
| `--size-chat-row` | `MycelTokens.Sizes.chatRow.current` | `@dimen/mycel_size_chat_row` | `SIZE_CHAT_ROW` |
| `--shadow-pop` | `MycelTokens.shadowPop` | `MycelTokens.SHADOW_POP_LIGHT` | `SHADOWS_LIGHT["pop"]` |

Type and sizes come in phone and desktop forms. Swift's `.current` picks desktop on macOS and phone elsewhere. Android carries the phone values; Linux's flat constants and GTK variables carry the desktop values, with `TYPE_PHONE` and `SIZES_PHONE` beside them. Semibold uses the bundled Inter 600 face.

Derived colours are an existing token at an alpha, never a new hue: Swift `AlphaPair`, Android `#AARRGGBB`, GTK `alpha(@mycel_ink, 0.06)`, CSS `color-mix`. The scrim's dark form is black at 50 %, because ink is light in the dark theme.

Swift colours are `Pair(light:dark:)` values in `0xRRGGBB`. Android dark colours live in `values-night`. GTK has no dark mode switch in `@define-color`, so load `mycel-tokens-dark.css` instead of `mycel-tokens.css` when the system is dark.

Motion: Swift `easeEnter`, `durEnter` (seconds); Android `mycel_ease_enter` (string "x1, y1, x2, y2"), `mycel_dur_enter` (ms); CSS `--ease-enter`, `--dur-enter`. The same pattern holds for exit, move, stagger, swap, toggle and the loader (3.2 s linear tumble; `loaderTurnsX/Y/Z`, `loaderMarkScale`, `loaderShowAfter`, `loaderMinVisible` and the reduced-motion pulse).

Out-of-range oklch colours are clamped to sRGB. The web-only `--mycel-mark` image variable is not a token.

The wordmark and lockup files in `design/brand/` come from `design/brand/wordmark.swift` (Inter Display SemiBold, outlined), not from this generator.

## Avatars

A person has the same colour and initials on every device. The tone order is mint, slate, ochre, plum, clay, tide.

**Tone.** Start with `h = 0`. For each UTF-16 code unit `c` of the id, `h = (h * 31 + c) mod 2^32`. The tone is `tones[h mod 6]`.

**Initials.**
1. `words` is the name split on whitespace.
2. `lettered` is the name with each `(...)` group removed, split on whitespace, keeping words that start with a letter.
3. `parts` is `lettered` if it has anything in it, otherwise `words`.
4. No parts gives `?`. One part gives its first two UTF-16 units. Two or more give the first character of the first part and of the last part. Upper-case the result.

So "iPad Pro 11-inch (M5)" gives `IP`. The host has two copies of this logic (`panels/common.tsx` and `messaging/src/ui.tsx`) and they match. Each port exposes it as `toneIndex` and `initials` (Swift, Java) or `tone_index` and `initials` (Python).
