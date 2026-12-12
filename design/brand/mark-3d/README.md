# Mycel mark in 3D

This folder turns the Meshy export of the Mycel mark into production assets:
runtime models for the web, Android and Apple, rendered stills, the loader
tumble in every format the apps and the site need, and a calmer hero loop
for the website. It is for whoever wires the mark into an app or page, and
for whoever has to regenerate it. `preview.html` shows everything playing;
the scripts in `scripts/` rebuild it all from the source file.

Contents

1. What was wrong with the source, and what was fixed
2. Outputs
3. Which file to use where
4. Look: lighting and colour
5. Regenerating
6. Limitations

## 1. What was wrong with the source, and what was fixed

The source is `source/Remeshed Quad Snowflake.glb` (30.9 MB), left
untouched. Its geometry was sound underneath; most of the weight and the
visible faults were in the textures.

**Mesh.** 12,488 vertices, 18,150 triangles, all smooth. Every UV seam had
split the surface: 6,349 vertices had a coincident twin, which left 6,452
boundary edges, so the mesh read as open and carried imported custom
normals. Merging coincident vertices (1e-5) closed it completely: 9,069
vertices, no boundary or non-manifold edges, no holes, no loose geometry.
UVs are stored per face corner, so the merge did not move a single UV; the
exporter splits the seams again where the UVs differ (12,141 vertices in the
GLB). Normals were already consistent and outward (none flipped on
recalculation; positive signed volume). The custom normals and sharp flags
were cleared for plain smooth shading. The top arm leaned 0.12° off vertical
and is now exactly upright. The bounding box is centred on the origin and
scaled so the larger extent is exactly 2.0: X ±0.989, Y (up) ±1.0, depth
±0.189. The front faces glTF +Z. The mark is mirror-symmetric through its
mid-plane, so the back matches the front.

**Textures.** Three 4096 PNGs (30.4 MB together).

- Base colour: clean. Inside the charts luminance stays between 0.71 and
  0.85; there are no dark blotches. But the atlas has no gutter: every chart
  stops on black, which bleeds into chart edges as a dark outline once the
  map is downsized or mipmapped. It was reduced to 1024 with coverage
  weighting, and the empty 29 % of the atlas was filled from the charts'
  own colours (push-pull), so no mip level ever sees black.
- Metallic/roughness: near-uniform. Metallic is 0 almost everywhere;
  roughness runs 0.29 to 0.38 with a standard deviation of 0.017. It was
  dropped for factors: metallic 0, roughness 0.322 (its median).
- Normal: the bake has hard spikes along chart borders (tilts up to about
  50°) and otherwise adds only Meshy's lumpy surface noise (median about
  6°), which the approved mark does not have. Side-by-side renders were
  smoother and cleaner without it, so the shipped material has no normal
  map. A cleaned version (spikes soft-clamped to 20°) is kept at
  `build/tex/normal.png`; `MARK_NORMAL=1` wires it back in.

The material is `MycelPearl`: base colour JPEG, metallic 0, roughness 0.322,
single-sided (the mesh is closed). The source was double-sided, which only
doubled the fragment work.

## 2. Outputs

Sizes as built. All images and videos are transparent.

### Models (`models/`)

| File | Size | Contents |
|---|---|---|
| `mark.glb` | 182 KB | 18,150 triangles, Draco, base colour 1024 JPEG |
| `mark-nodraco.glb` | 594 KB | the same without Draco |
| `mark-lod.glb` | 58 KB | 3,500 triangles, Draco, base colour 512 JPEG |
| `mark-lod-nodraco.glb` | 151 KB | the same without Draco |
| `mark.usdz` | 1063 KB | 18,150 triangles, UsdPreviewSurface, 1024 JPEG, Y-up |

All are 2 units across (radius 1), centred, front toward +Z, Y up. Scale in
code; for AR Quick Look a mark 2 m wide is large, so scale it to about 0.1.
Draco settings: level 7, position 14 bits, normal 10, UV 12.

### Stills (`stills/`)

`mark-2048.png` (3.2 MB, the hero still), `mark-1024.png` (986 KB),
`mark-512.png` (306 KB), `mark-256.png` (96 KB), `mark-192.png` (60 KB),
`mark-96.png` (19 KB), each with a lossy WebP twin (`mark-2048.webp`
236 KB down to `mark-96.webp` 7 KB). The mark fills 94 %
of the frame, the same framing as frame 0 of the loader. Ground checks:
`mark-512-on-black.png` and `mark-512-on-white.png`.

### Loader (`loader/`)

The brand tumble exactly: CSS `rotateX(360deg*t) rotateY(720deg*t)
rotateZ(360deg*t)`, linear, perspective 4 × the mark size, 3.2 s at 60 fps,
192 frames. Every axis makes whole turns, so frame 192 is frame 0 and the
loop has no seam (the step from the last frame to the first differs from
frame 0 by the same amount as any other step: PSNR 12.0 dB against 11.6 to
12.3 dB). Frame 0 is the front view. Nothing clips: at 96 and 192 no frame
has any alpha on its border pixels; the 48 px set is framed 3 % looser for
the same result.

| Size | PNG frames | Sprite PNG / WebP | Animated WebP | WebM VP9 | HEVC MP4 |
|---|---|---|---|---|---|
| 192 | `frames-192/` | 5317 / 1071 KB | 957 KB | 344 KB | 503 KB |
| 96 | `frames-96/` | 1707 / 473 KB | 441 KB | 182 KB | 260 KB |
| 48 | `frames-48/` | 521 / 185 KB | 195 KB | 84 KB | 113 KB |

Sprites are a 16 × 12 grid, row-major, described by
`mark-loader-<size>-sprite.json` (frames, fps, frame size, columns, rows,
sheet size). Animated WebPs loop forever; WebP timing is whole
milliseconds, so frames run 17, 17, 16 ms repeating, which totals exactly
3200 ms. HEVC files carry the `hvc1` tag and real alpha: decoding them
through AVFoundation reports `ContainsAlphaChannel` and 82 % transparent
pixels (`scripts/check_hevc_alpha.swift`).

### Hero (`hero/`)

One full turn about the mark's own vertical axis with the tilt breathing
between 8° and 14°, 10 s at 30 fps, 480 px: `mark-hero-480.webm` (VP9 with
alpha, 1027 KB), `mark-hero-480.mp4` (HEVC with alpha, 1397 KB), and the
first frame as `mark-hero-480-poster.png` (256 KB) and `.webp` (41 KB).
The frames are in `hero/frames-480/`.

### Checks

`validate/` holds the re-import report (`report.json`: counts, bounds,
materials for every model), front and tilted renders of each re-imported
model, the full mesh against the LOD at 96 and 192 px
(`lodcheck-96-full-vs-lod.png`), and `compare-approved-final-source.png`
(left the approved mark, middle the final still, right the raw source under
the first test light). `screenshots/` holds headless Chrome captures of
`preview.html`.

## 3. Which file to use where

Sizes follow DESIGN.md §7.16: 24 inline, 40 for a panel, 96 bare on black.
For each size use the asset at twice that size so it stays sharp on 2×
screens: 48 for 24, 96 for 40, 192 for 96.

**Web loader.** The sprite with CSS `steps()`, as in `preview.html`: two
stepped animations on `background-position-x` (16 steps per row, 3.2 s ÷ 12)
and `background-position-y` (12 steps over 3.2 s). It needs no script, no
video element and no codec. With `prefers-reduced-motion: reduce` show
frame 0 and animate opacity 1 → 0.6 → 1 over 1.6 s. For the 96 px launch
loader the WebM (Chrome, Firefox, Edge) or HEVC (Safari) is less than half
the sprite's weight if those bytes matter.

**Web hero.** `<video muted loop autoplay playsinline>` with the poster.
Give Safari the HEVC file and every other browser the WebM; `preview.html`
chooses in script. Under reduced motion do not play; leave the poster.
`mark.glb` also works in three.js or `<model-viewer>` if the hero should be
live 3D instead of video.

**Apple (SwiftUI, SceneKit, RealityKit).** `mark.usdz` for live 3D
(RealityKit `Entity(named:)`, SceneKit `SCNScene(url:)`, Quick Look). For
the loader, a live model is unnecessary: play `mark-loader-<size>.mp4` with
`AVPlayerLooper` in an `AVPlayerLayer` (keep the layer's background clear),
or cycle the PNG frames. A SceneKit view with the USDZ and a 3.2 s rotation
action also matches the motion if one view is already 3D.

**Android.** `mark-nodraco.glb` (or `mark-lod-nodraco.glb` for small views)
in Filament or SceneView, whose gltfio does not decode Draco. If the
renderer has Draco (three.js in a WebView, Babylon), use `mark.glb`. For
the loader without 3D, the animated WebP plays through `ImageDecoder` /
`AnimatedImageDrawable` (API 28+); below that, step through the PNG frames.

**Linux GTK.** GTK has no 3D. Use `mark-loader-48.webp` or `-96.webp` in a
`GtkPicture` where the system has the gdk-pixbuf WebP loader
(`webp-pixbuf-loader`); without it, step a `GtkPicture` through the PNG
frames with a 16.67 ms tick, or draw the PNG sprite cell by cell from a
`GdkTexture`. Stills from `stills/`.

**Small static marks.** `stills/mark-96.png` and up, or the WebP twins.

## 4. Look: lighting and colour

Renders use Eevee with the Standard view transform. AgX was tried and
greyed the pastels; Standard keeps the baked colours as baked, and the mean
colour of the final still (RGB 0.715, 0.797, 0.890) sits within 0.01 of
the approved mark (0.722, 0.801, 0.879). Exposure +0.15.

Light comes from a procedural studio sky in `scripts/common.py` (`LIGHT`):
an even cool ambient, a broad key from upper left front, a faint lavender
fill from the right, a soft back rim and a slightly darker lower half, plus
one large soft point light for the round highlight on the spore and knobs.
Area lights and Blender's bundled studio HDRI were tried first and left
hard-edged white patches on the glossy surface. The texture and its colours
are unchanged apart from the cleaning in section 1.

Renders add one subdivision level to the shipped mesh at render time (the
triangles are joined back into Meshy's quads first). It rounds the knob
silhouettes at 1024 px and above; at loader sizes it makes no visible
difference. The shipped models are not subdivided.

## 5. Regenerating

```
scripts/build_all.sh
```

That runs, in order: `fix_mesh.py` (clean, orient and normalise the mesh
into `build/master.blend`), `build_textures.py` (clean and downsize the
maps, build the material), `export_models.py` (GLB, LOD, USDZ),
`validate.py` (re-import and render every model), `render.py` (stills,
loader at 192, 96 and 48, hero), `package.sh` (sprites, JSON, animated
WebP, WebM, HEVC), `check_hevc_alpha.swift`, and `make_preview.py`. Each
step also runs on its own, for example
`Blender -b --python scripts/render.py -- loader 96`. `inspect.py` prints
counts, bounds, manifold state and material of any GLB or USDZ.

It needs Blender 5.2 (`BLENDER` overrides the path), ffmpeg with libvpx-vp9
and hevc_videotoolbox (so a Mac for HEVC), cwebp, img2webp, webpmux,
python3, and swift for the alpha check. A full run takes about 20 minutes
on an M5 Pro, most of it the 300 hero frames.

To change the look, edit `LIGHT`, `EXPOSURE` or `VIEW_TRANSFORM` in
`scripts/common.py`. To change the framing, `CAM_DIST` and `FRAME_HALF`.

## 6. Limitations

- Only the Blender re-import and Blender renders validate the models. They
  were not loaded in three.js, Filament, SceneView, RealityKit or Quick
  Look.
- The HEVC alpha was confirmed through AVFoundation, and the WebM and the
  CSS sprite in headless Chrome. Nothing was played in Safari, Firefox, on
  a phone or in GTK.
- The sprites are heavy for what they show: 185 KB for the 24 px loader and
  1.07 MB for the 96 px one, and the 192 sheet decodes to about 28 MB of
  texture memory. A 30 fps sprite (every other frame) would halve them;
  the spec asked for 60 fps, so it was not made.
- At the CSS loader's perspective the tumble passes edge-on several times
  per cycle, where the mark is a thin bar. That is the specified motion, not
  a rendering fault.
- The mesh is the Meshy remesh at 18,150 triangles. Below 1024 px its
  facets do not show; a hero larger than that in live 3D would want a
  subdivided export.
