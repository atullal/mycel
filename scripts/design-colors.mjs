// Resolve identical sRGB values for the native apps and the contrast checks.
export function oklchToHex(css) {
  const m = css.match(/^oklch\(([\d.]+)% ([\d.]+) ([\d.]+)\)$/);
  if (!m) return null;
  const L = +m[1] / 100, C = +m[2], h = (+m[3] * Math.PI) / 180;
  const a = C * Math.cos(h), b = C * Math.sin(h);
  const l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const mm = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const s = (L - 0.0894841775 * a - 1.291485548 * b) ** 3;
  const lin = [
    4.0767416621 * l - 3.3077115913 * mm + 0.2309699292 * s,
    -1.2684380046 * l + 2.6097574011 * mm - 0.3413193965 * s,
    -0.0041960863 * l - 0.7034186147 * mm + 1.707614701 * s,
  ];
  const f = (x) => (x <= 0.0031308 ? 12.92 * x : 1.055 * x ** (1 / 2.4) - 0.055);
  return "#" + lin.map((v) => Math.max(0, Math.min(255, Math.round(f(v) * 255))).toString(16).padStart(2, "0")).join("").toUpperCase();
}

export function chatPalettes(tokens) {
  const roles = Object.keys(tokens.colors).filter(k => /^(accent|mine)(-|$)/.test(k));
  const palettes = {};
  for (const [id, overrides] of Object.entries(tokens.chatColors)) {
    if (!/^[a-z][a-z0-9-]*$/.test(id) || Object.keys(overrides).some(k => !roles.includes(k)))
      throw new Error(`Invalid chat color or role for ${id}`);
    palettes[id] = Object.fromEntries(roles.map(role => [role, ["light", "dark"].map((mode, i) => {
      if (!(role in overrides)) return tokens.colors[role][mode].hex;
      const hex = oklchToHex(overrides[role][i]);
      if (!hex) throw new Error(`Invalid ${mode} color for ${id}.${role}`);
      return hex;
    })]));
  }
  return palettes;
}
