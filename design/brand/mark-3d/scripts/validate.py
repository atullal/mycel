"""Step 4: re-import every exported model and check it.

Blender -b --python scripts/validate.py
For each file in models/: re-import, print vertex/triangle counts, world
bounds, material and texture sizes, then render it front-on and at a
tumble pose to validate/<name>-front.png and validate/<name>-tilt.png.
Also renders the full and LOD meshes at 96 px for a side-by-side check.
"""
import bpy
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import common  # noqa: E402

MODELS = os.path.join(common.ROOT, "models")
OUT = os.path.join(common.ROOT, "validate")
os.makedirs(OUT, exist_ok=True)
report = {}

for name in ("mark.glb", "mark-nodraco.glb", "mark-lod.glb", "mark-lod-nodraco.glb", "mark.usdz"):
    path = os.path.join(MODELS, name)
    common.reset()
    obj = common.import_model(path)
    bpy.context.view_layer.update()
    mw = obj.matrix_world
    vs = [mw @ v.co for v in obj.data.vertices]
    mn = [round(min(v[i] for v in vs), 4) for i in range(3)]
    mx = [round(max(v[i] for v in vs), 4) for i in range(3)]
    mats = []
    for ms in obj.material_slots:
        m = ms.material
        imgs = [(n.image.name, list(n.image.size)) for n in m.node_tree.nodes
                if n.type == "TEX_IMAGE" and n.image]
        bsdf = next((n for n in m.node_tree.nodes if n.type == "BSDF_PRINCIPLED"), None)
        mats.append(dict(name=m.name, images=imgs,
                         roughness=round(bsdf.inputs["Roughness"].default_value, 3) if bsdf else None,
                         metallic=round(bsdf.inputs["Metallic"].default_value, 3) if bsdf else None))
    info = dict(bytes=os.path.getsize(path), verts=len(obj.data.vertices),
                tris=sum(len(p.vertices) - 2 for p in obj.data.polygons),
                bounds_min_blender=mn, bounds_max_blender=mx, materials=mats)
    report[name] = info
    print("[validate]", name, json.dumps(info))

    stem = os.path.splitext(name)[0] + ("-usdz" if name.endswith(".usdz") else "")
    common.setup_scene(512)
    sc = bpy.context.scene
    sc.render.filepath = os.path.join(OUT, f"{stem}-front.png")
    bpy.ops.render.render(write_still=True)
    obj.matrix_world = common.css_tumble_matrix(35, 50, 20) @ obj.matrix_world
    sc.render.filepath = os.path.join(OUT, f"{stem}-tilt.png")
    bpy.ops.render.render(write_still=True)

# full vs LOD at the 96 px bare-mark size (and 2x for a closer look)
for size in (96, 192):
    for name in ("mark.glb", "mark-lod.glb"):
        common.reset()
        obj = common.import_model(os.path.join(MODELS, name))
        common.setup_scene(size)
        sc = bpy.context.scene
        obj.matrix_world = common.css_tumble_matrix(35, 50, 20) @ obj.matrix_world
        sc.render.filepath = os.path.join(OUT, f"lodcheck-{os.path.splitext(name)[0]}-{size}.png")
        bpy.ops.render.render(write_still=True)

with open(os.path.join(OUT, "report.json"), "w") as f:
    json.dump(report, f, indent=2)
print("[validate] wrote", os.path.join(OUT, "report.json"))
