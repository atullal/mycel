"""Shared scene setup for the Mycel 3D mark renders.

Imported by the render scripts (sys.path is set by each script). Blender
coordinates: the mark lies in the X/Z plane, front facing -Y (which is glTF
+Z after export), one arm pointing straight up (+Z). The camera sits on -Y.
"""
import bpy
import math
import os
import numpy as np
from mathutils import Matrix, Vector

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
STUDIO_HDR = os.path.join(
    os.path.dirname(bpy.app.binary_path), "..", "Resources",
    "%d.%d" % bpy.app.version[:2], "datafiles", "studiolights", "world", "studio.exr")

# Camera distance in units of the mark's diameter (2.0). The CSS loader uses
# perspective = 4 x the element size, so the camera sits 4 diameters away.
CAM_DIST = 8.0
# Half-height of the frame at the origin plane, in model units (radius = 1).
# 1.06 leaves room for perspective growth when an arm tilts toward the camera.
FRAME_HALF = 1.06

VIEW_TRANSFORM = "Standard"   # see README: Standard keeps the baked pastel colours
LOOK = "None"
EXPOSURE = 0.15


def reset():
    bpy.ops.wm.read_factory_settings(use_empty=True)


def import_model(path):
    before = set(bpy.data.objects)
    ext = os.path.splitext(path)[1].lower()
    if ext in (".glb", ".gltf"):
        bpy.ops.import_scene.gltf(filepath=path)
    elif ext in (".usdz", ".usdc", ".usda", ".usd"):
        bpy.ops.wm.usd_import(filepath=path)
    elif ext == ".blend":
        with bpy.data.libraries.load(path) as (src, dst):
            dst.objects = [n for n in src.objects]
        for o in dst.objects:
            bpy.context.scene.collection.objects.link(o)
    new = [o for o in bpy.data.objects if o not in before and o.type == "MESH"]
    assert len(new) == 1, new
    return new[0]


def css_tumble_matrix(ax, ay, az):
    """CSS `rotateX(ax) rotateY(ay) rotateZ(az)` (degrees) as a Blender world
    rotation. CSS axes: x right, y down, z toward the viewer. Blender: the
    viewer is on -Y, up is +Z. P maps CSS -> Blender."""
    def rx(a):
        c, s = math.cos(a), math.sin(a)
        return np.array([[1, 0, 0], [0, c, -s], [0, s, c]])

    def ry(a):
        c, s = math.cos(a), math.sin(a)
        return np.array([[c, 0, s], [0, 1, 0], [-s, 0, c]])

    def rz(a):
        c, s = math.cos(a), math.sin(a)
        return np.array([[c, -s, 0], [s, c, 0], [0, 0, 1]])

    m = rx(math.radians(ax)) @ ry(math.radians(ay)) @ rz(math.radians(az))
    P = np.array([[1, 0, 0], [0, 0, -1], [0, -1, 0]], dtype=float)
    mb = P @ m @ np.linalg.inv(P)
    return Matrix([list(r) for r in mb]).to_4x4()


def setup_scene(size, engine="BLENDER_EEVEE", samples=64, light=None):
    sc = bpy.context.scene
    sc.render.engine = engine
    sc.render.resolution_x = sc.render.resolution_y = size
    sc.render.resolution_percentage = 100
    sc.render.film_transparent = True
    sc.render.image_settings.file_format = "PNG"
    sc.render.image_settings.color_mode = "RGBA"
    sc.render.image_settings.color_depth = "8"
    sc.render.filter_size = 1.2
    sc.view_settings.view_transform = VIEW_TRANSFORM
    sc.view_settings.look = LOOK
    sc.view_settings.exposure = EXPOSURE
    sc.view_settings.gamma = 1.0
    sc.display_settings.display_device = "sRGB"
    if engine == "BLENDER_EEVEE":
        ee = sc.eevee
        ee.taa_render_samples = samples
        for attr, val in (("use_shadows", True), ("use_raytracing", True),
                          ("ray_tracing_method", "SCREEN"), ("use_gtao", True),
                          ("fast_gi_method", "GLOBAL_ILLUMINATION")):
            if hasattr(ee, attr):
                try:
                    setattr(ee, attr, val)
                except Exception:
                    pass
    else:
        sc.cycles.device = "GPU"
        sc.cycles.samples = samples
        sc.cycles.use_denoising = True
    # camera
    cam_data = bpy.data.cameras.new("cam")
    cam_data.sensor_fit = "VERTICAL"
    cam_data.sensor_height = 24.0
    # half-angle so that FRAME_HALF fits at the origin plane
    half = math.atan(FRAME_HALF / CAM_DIST)
    cam_data.lens = (cam_data.sensor_height / 2) / math.tan(half)
    cam_data.clip_start = 0.1
    cam_data.clip_end = 100
    cam = bpy.data.objects.new("cam", cam_data)
    sc.collection.objects.link(cam)
    cam.location = (0, -CAM_DIST, 0)
    cam.rotation_euler = (math.radians(90), 0, 0)
    sc.camera = cam
    setup_lights(light)
    return cam


def _area(name, loc, size, energy, color=(1, 1, 1)):
    ld = bpy.data.lights.new(name, "AREA")
    ld.shape = "DISK"
    ld.size = size
    ld.energy = energy
    ld.color = color
    o = bpy.data.objects.new(name, ld)
    bpy.context.scene.collection.objects.link(o)
    o.location = loc
    d = Vector((0, 0, 0)) - Vector(loc)
    o.rotation_euler = d.to_track_quat("-Z", "Y").to_euler()
    return o


# Soft studio environment. All light comes from a smooth procedural sky so
# reflections on the glossy pearl have no hard edges (area lights left crisp
# disc highlights). Directions are Blender world space; the camera is on -Y.
LIGHT = dict(
    ambient=(0.42, 0.42, 0.45),   # even base, a touch cool
    lobes=[
        # direction (towards the light), colour, strength, sharpness
        ((-0.55, -0.75, 0.65), (1.00, 1.00, 1.00), 0.70, 3.0),   # key: upper left front
        ((0.70, -0.55, -0.30), (0.93, 0.92, 1.00), 0.35, 2.0),    # fill: right, lavender
        ((0.00, 0.80, 0.60), (1.00, 1.00, 1.00), 0.20, 4.0),      # back rim
    ],
    floor=0.80,   # multiplier for the lower hemisphere (slightly darker)
    strength=1.0,
    # one soft point light (location, radius, watts) for the round highlight
    point=((-3.2, -6.0, 3.6), 1.6, 500),
)


def setup_lights(cfg=None):
    cfg = cfg or LIGHT
    w = bpy.data.worlds.new("studio")
    bpy.context.scene.world = w
    w.use_nodes = True
    nt = w.node_tree
    for n in list(nt.nodes):
        nt.nodes.remove(n)
    tc = nt.nodes.new("ShaderNodeTexCoord")
    norm = nt.nodes.new("ShaderNodeVectorMath")
    norm.operation = "NORMALIZE"
    nt.links.new(tc.outputs["Generated"], norm.inputs[0])
    D = norm.outputs["Vector"]

    def rgb(c):
        n = nt.nodes.new("ShaderNodeRGB")
        n.outputs[0].default_value = (*c, 1)
        return n.outputs[0]

    acc = rgb(cfg["ambient"])
    for d, col, st, p in cfg["lobes"]:
        dv = Vector(d).normalized()
        dot = nt.nodes.new("ShaderNodeVectorMath")
        dot.operation = "DOT_PRODUCT"
        nt.links.new(D, dot.inputs[0])
        dot.inputs[1].default_value = dv
        # (dot*0.5+0.5)^p : a wide, soft lobe with no edge
        m1 = nt.nodes.new("ShaderNodeMath")
        m1.operation = "MULTIPLY_ADD"
        nt.links.new(dot.outputs["Value"], m1.inputs[0])
        m1.inputs[1].default_value = 0.5
        m1.inputs[2].default_value = 0.5
        pw = nt.nodes.new("ShaderNodeMath")
        pw.operation = "POWER"
        nt.links.new(m1.outputs[0], pw.inputs[0])
        pw.inputs[1].default_value = p
        sc = nt.nodes.new("ShaderNodeMath")
        sc.operation = "MULTIPLY"
        nt.links.new(pw.outputs[0], sc.inputs[0])
        sc.inputs[1].default_value = st
        mix = nt.nodes.new("ShaderNodeMix")
        mix.data_type = "RGBA"
        mix.blend_type = "ADD"
        mix.inputs["Factor"].default_value = 1.0
        nt.links.new(acc, mix.inputs["A"])
        cm = nt.nodes.new("ShaderNodeMix")
        cm.data_type = "RGBA"
        cm.blend_type = "MULTIPLY"
        nt.links.new(sc.outputs[0], cm.inputs["Factor"])
        cm.inputs["A"].default_value = (0, 0, 0, 1)
        nt.links.new(rgb(col), cm.inputs["B"])
        # MULTIPLY blend with factor f: A*(1-f) + A*B*f -> use LINEAR: simply scale
        cm.blend_type = "MIX"
        nt.links.new(cm.outputs["Result"], mix.inputs["B"])
        acc = mix.outputs["Result"]
    # darker floor: factor = mix(floor, 1, smoothstep of D.z)
    sep = nt.nodes.new("ShaderNodeSeparateXYZ")
    nt.links.new(D, sep.inputs[0])
    mr = nt.nodes.new("ShaderNodeMapRange")
    mr.interpolation_type = "SMOOTHSTEP"
    nt.links.new(sep.outputs["Z"], mr.inputs["Value"])
    mr.inputs["From Min"].default_value = -0.6
    mr.inputs["From Max"].default_value = 0.2
    mr.inputs["To Min"].default_value = cfg["floor"]
    mr.inputs["To Max"].default_value = 1.0
    bg = nt.nodes.new("ShaderNodeBackground")
    nt.links.new(acc, bg.inputs["Color"])
    mulS = nt.nodes.new("ShaderNodeMath")
    mulS.operation = "MULTIPLY"
    nt.links.new(mr.outputs["Result"], mulS.inputs[0])
    mulS.inputs[1].default_value = cfg["strength"]
    nt.links.new(mulS.outputs[0], bg.inputs["Strength"])
    out = nt.nodes.new("ShaderNodeOutputWorld")
    nt.links.new(bg.outputs["Background"], out.inputs["Surface"])
    if cfg.get("point"):
        loc, radius, energy = cfg["point"]
        ld = bpy.data.lights.new("spec", "POINT")
        ld.shadow_soft_size = radius
        ld.energy = energy
        o = bpy.data.objects.new("spec", ld)
        bpy.context.scene.collection.objects.link(o)
        o.location = loc


def add_render_subdivision(obj, levels=1):
    """Renders only: one Catmull-Clark level on the shipped mesh rounds the
    knob silhouettes at 1024 px and above. The triangles are first joined
    back into the quads the Meshy remesh started from."""
    import bmesh
    bm = bmesh.new()
    bm.from_mesh(obj.data)
    bmesh.ops.join_triangles(bm, faces=bm.faces, angle_face_threshold=math.radians(40),
                             angle_shape_threshold=math.radians(40), cmp_uvs=True,
                             cmp_seam=False, cmp_sharp=False, cmp_materials=False)
    bm.to_mesh(obj.data)
    bm.free()
    md = obj.modifiers.new("render_subdiv", "SUBSURF")
    md.levels = md.render_levels = levels
    md.uv_smooth = "PRESERVE_BOUNDARIES"
    return md


def frame_alpha_margin(path):
    """Return (min distance in px from opaque pixels to the frame edge, size)."""
    im = bpy.data.images.load(path)
    w, h = im.size
    a = np.array(im.pixels[:], dtype=np.float32).reshape(h, w, 4)[..., 3]
    bpy.data.images.remove(im)
    ys, xs = np.nonzero(a > 0.004)
    if len(xs) == 0:
        return None, w
    return int(min(xs.min(), ys.min(), w - 1 - xs.max(), h - 1 - ys.max())), w
