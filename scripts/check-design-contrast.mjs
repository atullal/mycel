#!/usr/bin/env node
// Checks every text and glyph pair the design uses against WCAG 2.x contrast minimums,
// in light, dark and increased contrast, from design/tokens.json.
//   node scripts/check-design-contrast.mjs     exit 1 if any pair fails
// Text needs 4.5:1, glyphs, dots and control edges 3:1. See design/audits/2026-12-14-hig-audit.md.
import { readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import { chatPalettes } from "./design-colors.mjs";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const t = JSON.parse(readFileSync(join(root, "design/tokens.json"), "utf8"));
const hc = t.increasedContrast ?? {};

const rgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
const lum = ([r, g, b]) => {
  const c = (v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; };
  return 0.2126 * c(r) + 0.7152 * c(g) + 0.0722 * c(b);
};
const ratio = (a, b) => { const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p); return (x + 0.05) / (y + 0.05); };
const over = (fg, alpha, bg) => fg.map((v, i) => alpha * v + (1 - alpha) * bg[i]);
const TONES = t.avatar.tones;
// [foreground, background, minimum, what]. A background may be [colour, alpha, over] for a translucent fill.
const PAIRS = [
  ["ink", "bg", 4.5, "body text"],
  ["ink-2", "bg", 4.5, "secondary text"],
  ["ink-3", "bg", 4.5, "meta on the ground"],
  ["ink-3", "fill", 4.5, "meta in grouped settings"],
  ["ink-2", "surface-3", 4.5, "search placeholder"],
  ["theirs-ink", "theirs", 4.5, "their message text"],
  ["ink-3", "theirs", 4.5, "their message meta"],
  ["mine-ink", "mine-top", 4.5, "your message text, top of the screen"],
  ["mine-ink", "mine-bottom", 4.5, "your message text, bottom of the screen"],
  ["mine-ink", "mine", 4.5, "your message text, flat fallback"],
  ["mine-meta", "mine-top", 4.5, "your message meta"],
  ["mine-delivered", "mine-top", 3, "delivered glyph in your bubble"],
  ["mine-ink", ["#000000", 0.14, "mine-top"], 4.5, "quote name in your bubble"],
  ["mine-meta", ["#000000", 0.14, "mine-top"], 4.5, "quote text in your bubble"],
  ["accent", "bg", 4.5, "accent text"],
  ["accent-ink", "accent", 4.5, "button label, send glyph"],
  ["accent", "accent-soft", 4.5, "request pill"],
  ["ink-2", "accent-soft", 4.5, "selected row preview"],
  ["accent-hover", "theirs", 4.5, "quote name on theirs"],
  ["danger", "bg", 4.5, "danger text"],
  ["read", "bg", 3, "read disc"],
  ["online", "bg", 3, "online dot"],
  ["nearby", "bg", 3, "nearby dot"],
  ["nearby", "fill", 3, "nearby dot on grey"],
  ["toggle-off-ring", "fill", 3, "toggle off ring in a group"],
  ["accent", "bg", 3, "focus ring"],
  ["accent", "surface-3", 3, "focus ring on the search field"],
  ["#FFFFFF", ["#000000", 0.55, "#FFFFFF"], 4.5, "photo time pill over a white photo"],
  ["#FFFFFF", "on-black-danger", 3, "decline glyph on black screens"],
  ["#FFFFFF", "on-black-accept", 3, "accept glyph on black screens"],
  ...TONES.map((n) => [`avatar-ink-${n}`, `tint-${n}`, 4.5, `avatar initials, ${n}`]),
  ...TONES.map((n) => ["ink-2", `tint-${n}`, 4.5, `group meta on the ${n} tint`]),
  ...TONES.map((n) => ["accent-hover", `tint-${n}`, 4.5, `quote name on the ${n} tint`]),
];

let fails = 0, total = 0;
function checkPalette(id, palette) {
  const colour = (name, mode, high) => {
    if (name.startsWith("#")) return rgb(name);
    const c = t.colors[name];
    if (!c) throw new Error(`unknown colour token ${name}`);
    return rgb((high && hc[name]?.[mode]) || palette[name]?.[mode === "dark" ? 1 : 0] || c[mode].hex);
  };

  for (const mode of ["light", "dark"])
    for (const high of [false, true]) {
      for (const [fg, bg, min, what] of PAIRS) {
        const back = Array.isArray(bg) ? over(colour(bg[0], mode, high), bg[1], colour(bg[2], mode, high)) : colour(bg, mode, high);
        const r = ratio(colour(fg, mode, high), back);
        total++;
        if (r < min) { fails++; console.error(`FAIL ${id} ${mode}${high ? " high contrast" : ""}: ${what} ${r.toFixed(2)}:1, needs ${min}:1`); }
      }
    }
  // The toast action uses the other theme's accent on the ink pill.
  for (const [mode, other] of [["light", "dark"], ["dark", "light"]]) {
    const r = ratio(colour("accent", other), colour("ink", mode)); total++;
    if (r < 4.5) { fails++; console.error(`FAIL ${id} ${mode}: toast action ${r.toFixed(2)}:1`); }
  }
}
for (const [id, palette] of Object.entries(chatPalettes(t))) checkPalette(id, palette);
if (fails) { console.error(`${fails} of ${total} contrast checks failed`); process.exit(1); }
console.log(`all ${total} contrast checks pass`);
