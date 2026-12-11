"""Step 1: clean the Meshy export into a normalised master mesh.

Blender -b --python scripts/fix_mesh.py
Reads  source/Remeshed Quad Snowflake.glb (never modified)
Writes build/master.blend (mesh only, material rebuilt by build_textures.py)

What it does, in order:
  1. applies object transforms (bakes them into the vertices)
  2. merges coincident vertices left by the UV-seam split (1e-5, positions
     only; UVs live on face corners in Blender so they are untouched)
  3. recalculates face normals outward, clears the imported custom split
     normals and sets every face smooth (no sharp edges)
  4. rotates about the view axis so the top arm points exactly straight up
  5. centres the bounding box on the origin and scales so the larger of the
     X / Z extents is exactly 2.0 (radius 1)
  6. reports non-manifold edges, holes and loose geometry
"""
import bpy
import bmesh
import math
import os
import sys
from mathutils import Matrix, Vector

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import common  # noqa: E402

SRC = os.path.join(common.ROOT, "source", "Remeshed Quad Snowflake.glb")
OUT = os.path.join(common.ROOT, "build", "master.blend")
os.makedirs(os.path.dirname(OUT), exist_ok=True)

common.reset()
obj = common.import_model(SRC)
obj.name = obj.data.name = "MycelMark"
bpy.context.view_layer.objects.active = obj
obj.select_set(True)

# 1. transforms
obj.parent = None
bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)

me = obj.data
bm = bmesh.new()
bm.from_mesh(me)
v0, b0 = len(bm.verts), sum(e.is_boundary for e in bm.edges)

# 2. merge seam duplicates
res = bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-5)
v1 = len(bm.verts)
b1 = sum(e.is_boundary for e in bm.edges)
nm1 = sum(not e.is_manifold for e in bm.edges)
print(f"[fix] merge: verts {v0} -> {v1}; boundary edges {b0} -> {b1}; non-manifold {nm1}")

# remove loose / degenerate geometry if any
loose_v = [v for v in bm.verts if not v.link_faces]
if loose_v:
    bmesh.ops.delete(bm, geom=loose_v, context="VERTS")
deg = bmesh.ops.dissolve_degenerate(bm, edges=bm.edges, dist=1e-7)
print(f"[fix] loose verts removed {len(loose_v)}")

# 3. normals
bm.normal_update()
before = {f.index: f.normal.copy() for f in bm.faces}
bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
bm.normal_update()
flipped = sum(1 for f in bm.faces if f.normal.dot(before[f.index]) < 0)
print(f"[fix] faces flipped by normal recalculation: {flipped}")
for f in bm.faces:
    f.smooth = True

# holes: fill only if trivial (small boundary loops)
holes = []
boundary = [e for e in bm.edges if e.is_boundary]
if boundary:
    print(f"[fix] {len(boundary)} boundary edges remain; filling small holes")
    r = bmesh.ops.holes_fill(bm, edges=boundary, sides=8)
    holes = r["faces"]
    for f in holes:
        f.smooth = True
print(f"[fix] holes filled: {len(holes)}")
nm2 = sum(not e.is_manifold for e in bm.edges)
print(f"[fix] non-manifold edges after fix: {nm2}; "
      f"wire edges {sum(e.is_wire for e in bm.edges)}; "
      f"non-manifold verts {sum(not v.is_manifold for v in bm.verts)}")
bm.to_mesh(me)
bm.free()

# clear imported custom normals and sharp flags -> plain smooth shading
if me.has_custom_normals:
    bpy.ops.mesh.customdata_custom_splitnormals_clear()
for name in ("sharp_edge", "sharp_face"):
    if name in me.attributes:
        me.attributes.remove(me.attributes[name])
me.shade_smooth()

# Check normals point outward: signed volume must be positive.
vol = 0.0
for p in me.polygons:
    vs = [me.vertices[i].co for i in p.vertices]
    for i in range(1, len(vs) - 1):
        vol += vs[0].dot(vs[i].cross(vs[i + 1])) / 6.0
print(f"[fix] signed volume {vol:.5f} ({'outward' if vol > 0 else 'INWARD'})")
if vol < 0:
    me.flip_normals()

# 4. orientation: the top arm's knob should sit on x = 0.
co = [v.co.copy() for v in me.vertices]
cx = (max(c.x for c in co) + min(c.x for c in co)) / 2
cz = (max(c.z for c in co) + min(c.z for c in co)) / 2
zmax = max(c.z for c in co)
top = [c for c in co if c.z > zmax - 0.02]
tx = sum(c.x for c in top) / len(top) - cx
angle = math.atan2(tx, zmax - cz)
print(f"[fix] top knob offset x {tx:.5f}, arm tilt {math.degrees(angle):.3f} deg")
# rotate about Y (the view axis) so the knob sits straight above the centre
R = Matrix.Rotation(-angle, 4, "Y") if abs(angle) > math.radians(0.05) else Matrix()
me.transform(Matrix.Translation((-cx, 0, -cz)))
me.transform(R)

# 5. centre + scale
co = [v.co for v in me.vertices]
mn = Vector([min(c[i] for c in co) for i in range(3)])
mx = Vector([max(c[i] for c in co) for i in range(3)])
me.transform(Matrix.Translation(-(mn + mx) / 2))
ext = mx - mn
s = 2.0 / max(ext.x, ext.z)
me.transform(Matrix.Scale(s, 4))
co = [v.co for v in me.vertices]
mn = Vector([min(c[i] for c in co) for i in range(3)])
mx = Vector([max(c[i] for c in co) for i in range(3)])
print(f"[fix] scale x{s:.5f}; bounds min {tuple(round(x, 5) for x in mn)} max {tuple(round(x, 5) for x in mx)}")
rmax = max(c.length for c in co)
print(f"[fix] bounding-sphere radius {rmax:.5f}")
me.update()

# Front/back: the mesh is mirror-symmetric through its mid-plane; the glTF
# exporter maps Blender -Y to glTF +Z, so the face toward -Y is the front.
print(f"[fix] final verts {len(me.vertices)} faces {len(me.polygons)} "
      f"tris {sum(len(p.vertices) - 2 for p in me.polygons)}")

# drop the imported textures/material; build_textures.py makes a new one
obj.data.materials.clear()
for m in list(bpy.data.materials):
    bpy.data.materials.remove(m)
for im in list(bpy.data.images):
    bpy.data.images.remove(im)
bpy.ops.wm.save_as_mainfile(filepath=OUT, compress=True)
print("[fix] wrote", OUT)
