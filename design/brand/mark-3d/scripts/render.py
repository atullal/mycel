"""Step 5: render stills, the loader tumble and the hero turn.

Blender -b --python scripts/render.py -- stills
Blender -b --python scripts/render.py -- loader 192      (and 96)
Blender -b --python scripts/render.py -- hero 480

Renders come from build/master.blend: the same mesh and material that the
GLB/USDZ ship, plus one subdivision level at render time (see
common.add_render_subdivision). Eevee, transparent film, Standard view
transform, the soft procedural studio in common.LIGHT.

Loader: CSS `rotateX(360t) rotateY(720t) rotateZ(360t)` for t = i/192,
i = 0..191 (3.2 s at 60 fps). Every axis makes whole turns, so frame 192
equals frame 0 and the loop has no seam. Frame 0 is the front view.

Hero: 10 s at 30 fps (300 frames). One full turn about the mark's own
vertical axis, `rotateX(tilt) rotateY(360t)`, with the tilt breathing
between 8 and 14 degrees once per loop, so it also loops seamlessly.
"""
import bpy
import json
import math
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import common  # noqa: E402

MASTER = os.path.join(common.ROOT, "build", "master.blend")
args = sys.argv[sys.argv.index("--") + 1:]
mode = args[0]


def scene(size, samples):
    common.reset()
    obj = common.import_model(MASTER)
    common.add_render_subdivision(obj)
    common.setup_scene(size, samples=samples)
    return obj, bpy.context.scene


def render_to(path):
    sc = bpy.context.scene
    sc.render.filepath = path
    bpy.ops.render.render(write_still=True)


if mode == "stills":
    out = os.path.join(common.ROOT, "stills")
    os.makedirs(out, exist_ok=True)
    for size in (2048, 1024, 512, 256, 192, 96):
        obj, sc = scene(size, 128)
        render_to(os.path.join(out, f"mark-{size}.png"))
        m, w = common.frame_alpha_margin(os.path.join(out, f"mark-{size}.png"))
        print(f"[render] still {size}: margin {m}px")

elif mode == "loader":
    size = int(args[1])
    frames = 192
    out = os.path.join(common.ROOT, "loader", f"frames-{size}")
    os.makedirs(out, exist_ok=True)
    if size < 64:
        # at 48 px the anti-aliasing tail of a knob tilted toward the camera
        # reached the edge pixel in one frame; 3 % more room keeps it inside
        common.FRAME_HALF = 1.09
    obj, sc = scene(size, 64)
    base = obj.matrix_world.copy()
    worst = size
    for i in range(frames):
        t = i / frames
        obj.matrix_world = common.css_tumble_matrix(360 * t, 720 * t, 360 * t) @ base
        p = os.path.join(out, f"f{i:03d}.png")
        render_to(p)
        m, _ = common.frame_alpha_margin(p)
        worst = min(worst, m)
    print(f"[render] loader {size}: {frames} frames, tightest margin to frame edge {worst}px")

elif mode == "hero":
    size = int(args[1])
    fps, seconds = 30, 10
    frames = fps * seconds
    out = os.path.join(common.ROOT, "hero", f"frames-{size}")
    os.makedirs(out, exist_ok=True)
    # a little more room than the loader: the hero sits on a page, not in a box
    common.FRAME_HALF = 1.12
    obj, sc = scene(size, 96)
    base = obj.matrix_world.copy()
    worst = size
    for i in range(frames):
        t = i / frames
        tilt = 11 + 3 * math.sin(2 * math.pi * t)
        obj.matrix_world = common.css_tumble_matrix(tilt, 360 * t, 0) @ base
        p = os.path.join(out, f"f{i:03d}.png")
        render_to(p)
        m, _ = common.frame_alpha_margin(p)
        worst = min(worst, m)
    print(f"[render] hero {size}: {frames} frames, tightest margin {worst}px")
else:
    raise SystemExit(f"unknown mode {mode}")
