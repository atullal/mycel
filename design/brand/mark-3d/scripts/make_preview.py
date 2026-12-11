#!/usr/bin/env python3
"""Step 7: write preview.html (relative links only, no third-party loads).

python3 scripts/make_preview.py
Reads file sizes from disk so the page always states the real numbers.
"""
import json
import os

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def size(rel):
    b = os.path.getsize(os.path.join(ROOT, rel))
    return f"{b / 1024:.0f} KB" if b < 1024 * 1024 else f"{b / 1024 / 1024:.2f} MB"


def row(rel, use):
    return f"<tr><td><a href=\"{rel}\">{rel}</a></td><td class=\"num\">{size(rel)}</td><td>{use}</td></tr>"


files = [
    ("models/mark.glb", "Web (three.js, model-viewer), Android with Draco. Full mesh, 18,150 triangles."),
    ("models/mark-nodraco.glb", "Android Filament / SceneView and any runtime without Draco."),
    ("models/mark-lod.glb", "Small sizes (24 to 96 px). 3,500 triangles, 512 texture."),
    ("models/mark-lod-nodraco.glb", "Small sizes without Draco."),
    ("models/mark.usdz", "Apple: RealityKit, SceneKit, AR Quick Look."),
    ("loader/mark-loader-48-sprite.webp", "Web loader at 24 px (CSS steps; 48 px frames = 2x)."),
    ("loader/mark-loader-48-sprite.png", "Same, PNG; GTK sprite at 24 px."),
    ("loader/mark-loader-96-sprite.webp", "Web loader at 40 px (CSS steps)."),
    ("loader/mark-loader-96-sprite.png", "Same, PNG; GTK sprite fallback."),
    ("loader/mark-loader-192-sprite.webp", "Web loader at 96 px (CSS steps)."),
    ("loader/mark-loader-192-sprite.png", "Same, PNG."),
    ("loader/mark-loader-48.webp", "Animated WebP, 48 px: GTK inline loader."),
    ("loader/mark-loader-96.webp", "Animated WebP: GTK (via gdk-pixbuf webp loader), Android ImageDecoder, &lt;img&gt;."),
    ("loader/mark-loader-192.webp", "Animated WebP, 192 px."),
    ("loader/mark-loader-96.webm", "VP9 with alpha: Chrome, Firefox, Edge."),
    ("loader/mark-loader-192.webm", "VP9 with alpha, 192 px."),
    ("loader/mark-loader-96.mp4", "HEVC with alpha (hvc1): Safari, AVPlayer."),
    ("loader/mark-loader-192.mp4", "HEVC with alpha, 192 px."),
    ("hero/mark-hero-480.webm", "Website hero, VP9 with alpha."),
    ("hero/mark-hero-480.mp4", "Website hero, HEVC with alpha (Safari)."),
    ("hero/mark-hero-480-poster.webp", "Hero poster (first frame)."),
    ("stills/mark-2048.png", "Hero still, transparent."),
    ("stills/mark-1024.png", "Still, transparent."),
    ("stills/mark-512.png", "Still, transparent."),
    ("stills/mark-96.png", "Still at the 96 px bare-mark size."),
]
rows = "\n".join(row(r, u) for r, u in files)
sprite96 = json.load(open(os.path.join(ROOT, "loader/mark-loader-96-sprite.json")))
cols, rws = sprite96["columns"], sprite96["rows"]

html = f"""<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Mycel mark, 3D: preview</title>
<style>
  :root {{
    --ink: oklch(0.2 0.01 260);
    --muted: oklch(0.5 0.01 260);
    --line: oklch(0.2 0.01 260 / 0.12);
    --paper: oklch(0.985 0.004 260);
    --cols: {cols};
    --rows: {rws};
    --loop: 3.2s;
  }}
  * {{ box-sizing: border-box; }}
  body {{ margin: 0; font: 15px/1.5 -apple-system, BlinkMacSystemFont, "Segoe UI", Cantarell, Roboto, sans-serif;
         color: var(--ink); background: var(--paper); }}
  header {{ background: #000; color: #fff; padding: 56px 48px 48px; display: flex; gap: 40px; align-items: center; }}
  header h1 {{ font-size: 28px; font-weight: 600; letter-spacing: -0.02em; margin: 0 0 6px; }}
  header p {{ margin: 0; color: rgb(255 255 255 / 0.6); max-width: 60ch; }}
  main {{ padding: 8px 48px 64px; max-width: 1240px; }}
  h2 {{ font-size: 17px; font-weight: 600; margin: 40px 0 4px; }}
  p.note {{ color: var(--muted); margin: 0 0 16px; max-width: 75ch; }}
  .pair {{ display: grid; grid-template-columns: 1fr 1fr; border-radius: 16px; overflow: hidden; border: 1px solid var(--line); }}
  .pair > div {{ display: flex; align-items: center; justify-content: center; gap: 32px; padding: 32px; flex-wrap: wrap; }}
  .on-black {{ background: #000; color: rgb(255 255 255 / 0.6); }}
  .on-white {{ background: #fff; color: var(--muted); }}
  figure {{ margin: 0; display: flex; flex-direction: column; align-items: center; gap: 10px; font-size: 12px; }}
  img.still {{ display: block; }}

  /* loader: grid sprite driven by two stepped animations, one per axis */
  .loader {{ width: var(--s); height: var(--s); background-repeat: no-repeat;
             background-size: calc(var(--s) * var(--cols)) calc(var(--s) * var(--rows));
             animation: sprite-x calc(var(--loop) / var(--rows)) steps(var(--cols)) infinite,
                        sprite-y var(--loop) steps(var(--rows)) infinite; }}
  .loader.s48src {{ background-image: url("loader/mark-loader-48-sprite.webp"); }}
  .loader.s96src {{ background-image: url("loader/mark-loader-96-sprite.webp"); }}
  .loader.s192src {{ background-image: url("loader/mark-loader-192-sprite.webp"); }}
  @keyframes sprite-x {{ from {{ background-position-x: 0; }} to {{ background-position-x: calc(var(--s) * var(--cols) * -1); }} }}
  @keyframes sprite-y {{ from {{ background-position-y: 0; }} to {{ background-position-y: calc(var(--s) * var(--rows) * -1); }} }}
  @keyframes pulse {{ 0%, 100% {{ opacity: 1; }} 50% {{ opacity: 0.6; }} }}
  @media (prefers-reduced-motion: reduce) {{
    .loader {{ animation: pulse 1.6s ease-in-out infinite; background-position: 0 0; }}
  }}
  .force-reduced .loader {{ animation: pulse 1.6s ease-in-out infinite; background-position: 0 0; }}

  video.hero {{ width: 480px; height: 480px; display: block; }}
  table {{ border-collapse: collapse; width: 100%; font-size: 14px; }}
  td, th {{ text-align: left; padding: 7px 12px 7px 0; border-bottom: 1px solid var(--line); vertical-align: top; }}
  th {{ font-weight: 600; }}
  td.num {{ font-variant-numeric: tabular-nums; white-space: nowrap; }}
  a {{ color: inherit; }}
  label {{ font-size: 14px; color: var(--muted); }}
</style>
</head>
<body>
<header>
  <div class="loader s192src" style="--s:96px" role="img" aria-label="Loading"></div>
  <div>
    <h1>Mycel mark, 3D</h1>
    <p>Stills, the loader tumble and the website hero, rendered from the optimised model.
    The loader beside this text is the 192 px sprite shown at 96 px.</p>
  </div>
</header>
<main>
  <h2>Stills on both grounds</h2>
  <p class="note">Transparent PNGs, the bare mark with no tile, on #000 and on #FFF.</p>
  <div class="pair">
    <div class="on-black">
      <figure><img class="still" src="stills/mark-512.png" width="256" height="256" alt="Mycel mark"><span>512 at 256</span></figure>
      <figure><img class="still" src="stills/mark-192.png" width="96" height="96" alt=""><span>192 at 96</span></figure>
      <figure><img class="still" src="stills/mark-96.png" width="48" height="48" alt=""><span>96 at 48</span></figure>
    </div>
    <div class="on-white">
      <figure><img class="still" src="stills/mark-512.png" width="256" height="256" alt="Mycel mark"><span>512 at 256</span></figure>
      <figure><img class="still" src="stills/mark-192.png" width="96" height="96" alt=""><span>192 at 96</span></figure>
      <figure><img class="still" src="stills/mark-96.png" width="48" height="48" alt=""><span>96 at 48</span></figure>
    </div>
  </div>

  <h2>Loader at 24, 40 and 96</h2>
  <p class="note">Sprite sheet ({cols} x {rws} frames) played with CSS <code>steps()</code>:
  rotateX 360, rotateY 720, rotateZ 360 in 3.2 s, linear. Each size uses the sheet at twice its
  size: 24 the 48 px sheet, 40 the 96 px sheet, 96 the 192 px sheet. With reduced motion it holds the front view and fades between 0.6 and 1 over 1.6 s.</p>
  <p><label><input type="checkbox" id="rm"> Preview reduced motion</label></p>
  <div class="pair" id="loaders">
    <div class="on-black">
      <figure><div class="loader s48src" style="--s:24px"></div><span>24</span></figure>
      <figure><div class="loader s96src" style="--s:40px"></div><span>40</span></figure>
      <figure><div class="loader s192src" style="--s:96px"></div><span>96</span></figure>
    </div>
    <div class="on-white">
      <figure><div class="loader s48src" style="--s:24px"></div><span>24</span></figure>
      <figure><div class="loader s96src" style="--s:40px"></div><span>40</span></figure>
      <figure><div class="loader s192src" style="--s:96px"></div><span>96</span></figure>
    </div>
  </div>

  <h2>Website hero</h2>
  <p class="note">10 s loop, 480 px, transparent. The page picks the file in script: Safari gets
  HEVC with alpha, every other browser VP9 with alpha. With reduced motion the video does not
  play and the poster stays.</p>
  <div class="pair">
    <div class="on-black"><video class="hero" muted loop autoplay playsinline poster="hero/mark-hero-480-poster.webp"></video></div>
    <div class="on-white"><video class="hero" muted loop autoplay playsinline poster="hero/mark-hero-480-poster.webp"></video></div>
  </div>

  <h2>Files</h2>
  <table>
    <tr><th>File</th><th>Size</th><th>Use</th></tr>
    {rows}
  </table>
</main>
<script>
  document.getElementById("rm").addEventListener("change", e => {{
    document.body.classList.toggle("force-reduced", e.target.checked);
  }});
  const ua = navigator.userAgent;
  const safari = /safari/i.test(ua) && !/chrome|chromium|crios|fxios|android|edg/i.test(ua);
  const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
  for (const v of document.querySelectorAll("video.hero")) {{
    if (still) {{ v.removeAttribute("autoplay"); continue; }}
    v.src = safari ? "hero/mark-hero-480.mp4" : "hero/mark-hero-480.webm";
    v.play().catch(() => {{}});
  }}
</script>
</body>
</html>
"""
with open(os.path.join(ROOT, "preview.html"), "w") as f:
    f.write(html)
print("wrote preview.html")
