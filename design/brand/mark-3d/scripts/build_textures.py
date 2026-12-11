"""Step 2: clean and downsize the baked textures, rebuild the material.

Blender -b --python scripts/build_textures.py
Reads  source/Remeshed Quad Snowflake.glb (textures only), build/master.blend
Writes build/tex/basecolor.jpg, build/tex/normal.png (1024 px),
       build/master.blend (mesh + material, textures packed)

The source atlas has no gutter: every chart ends on black. Downsizing (or
mipmapping in a viewer) then pulls black into chart edges, which shows as a
dark outline on the arms. So each map is downsized with coverage weighting
(4x4 box over covered texels only) and the empty atlas space is filled by a
push-pull pyramid, so every mip level sees chart colour, never black.

The metallicRoughness map is near-uniform (metallic 0 everywhere; roughness
0.29-0.38, std 0.017), so it is dropped for factors: metallic 0, roughness =
its median. Its red channel (1 on charts, 0 elsewhere) is used as the
coverage mask.

The normal map is cleaned and written (build/tex/normal.png) but not wired
into the shipped material: its bake has hard spikes along chart borders
(tilts up to ~50 deg) and otherwise only adds Meshy's lumpy surface noise
(median ~6 deg), which the approved mark does not have. Without it the arms
read as smooth pearl and the files are ~1 MB smaller. Set MARK_NORMAL=1 to
wire it in; its tilts are soft-clamped to 20 deg, which removes the spikes.
"""
import bpy
import os
import sys
import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import common  # noqa: E402

SRC = os.path.join(common.ROOT, "source", "Remeshed Quad Snowflake.glb")
MASTER = os.path.join(common.ROOT, "build", "master.blend")
TEX = os.path.join(common.ROOT, "build", "tex")
SIZE = 1024
MAX_TILT_DEG = 20.0
USE_NORMAL = os.environ.get("MARK_NORMAL", "0") == "1"
os.makedirs(TEX, exist_ok=True)


def pixels(img):
    img.colorspace_settings.name = "Non-Color"
    w, h = img.size
    return np.array(img.pixels[:], dtype=np.float32).reshape(h, w, 4)


def srgb_to_lin(c):
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)


def lin_to_srgb(c):
    c = np.clip(c, 0, 1)
    return np.where(c <= 0.0031308, c * 12.92, 1.055 * c ** (1 / 2.4) - 0.055)


def box(a, f):
    h, w = a.shape[:2]
    return a.reshape(h // f, f, w // f, f, *a.shape[2:]).mean(axis=(1, 3))


def push_pull(C, A):
    """C premultiplied colour (h,w,c), A coverage (h,w). Returns filled
    colour: covered texels keep C/A, empty ones get a smooth fill."""
    levels = [(C, A)]
    while levels[-1][1].shape[0] > 1:
        c, a = levels[-1]
        levels.append((box(c, 2), box(a, 2)))
    c, a = levels[-1]
    F = c / np.maximum(a, 1e-6)[..., None]
    for c, a in reversed(levels[:-1]):
        up = np.repeat(np.repeat(F, 2, axis=0), 2, axis=1)
        a1 = np.clip(a, 0, 1)[..., None]
        unp = c / np.maximum(a, 1e-6)[..., None]
        F = np.where(a1 > 0, unp, up) * a1 + up * (1 - a1)
        F = np.where(a1 >= 1, unp, F)
    return F


def save(arr, name, fmt, quality=92):
    h, w = arr.shape[:2]
    rgba = np.ones((h, w, 4), dtype=np.float32)
    rgba[..., :3] = arr
    img = bpy.data.images.new(name, w, h, alpha=False)
    img.colorspace_settings.name = "Non-Color"   # write values as given
    img.pixels.foreach_set(rgba.ravel())
    ext = {"JPEG": "jpg", "PNG": "png"}[fmt]
    path = os.path.join(TEX, f"{name}.{ext}")
    img.filepath_raw = path
    img.file_format = fmt
    sc = bpy.context.scene
    sc.render.image_settings.quality = quality
    if fmt == "JPEG":
        img.save(filepath=path, quality=quality)
    else:
        img.save(filepath=path)
    bpy.data.images.remove(img)
    print(f"[tex] wrote {path} ({os.path.getsize(path) / 1024:.0f} KB)")


common.reset()
bpy.ops.import_scene.gltf(filepath=SRC)
imgs = {im.name: im for im in bpy.data.images}
bc = pixels(imgs["texture_0"])[..., :3]
mr = pixels(imgs["texture_0_metallic_roughness"])
nm = pixels(imgs["normal"])[..., :3]
mask = (mr[..., 0] > 0.5).astype(np.float32)
f = bc.shape[0] // SIZE

rough = float(np.median(mr[..., 1][mask > 0]))
metal = float(np.max(mr[..., 2][mask > 0]))
print(f"[tex] roughness median {rough:.3f} std {mr[..., 1][mask > 0].std():.4f}; metallic max {metal:.3f}")

# base colour: average in linear light, coverage-weighted
lin = srgb_to_lin(bc)
A = box(mask, f)
C = box(lin * mask[..., None], f)
bc_small = lin_to_srgb(push_pull(C, A))

# normal: decode, soft-clamp tilt, coverage-weighted average, renormalise
n = nm * 2 - 1
xy = n[..., :2]
t = np.linalg.norm(xy, axis=-1, keepdims=True)
tmax = np.sin(np.radians(MAX_TILT_DEG))
t_new = tmax * np.tanh(t / tmax)
xy = xy / np.maximum(t, 1e-6) * t_new
z = np.sqrt(np.clip(1 - (xy ** 2).sum(-1, keepdims=True), 0, 1))
n = np.concatenate([xy, z], -1)
Cn = box(n * mask[..., None], f)
nf = push_pull(Cn, A)
flat = np.array([0, 0, 1], dtype=np.float32)
nf = nf / np.maximum(np.linalg.norm(nf, axis=-1, keepdims=True), 1e-6)
nf = np.where(np.isfinite(nf), nf, flat)
nm_small = nf * 0.5 + 0.5
print(f"[tex] normal tilt p99 before {np.degrees(np.arcsin(np.clip(np.percentile(t[mask > 0], 99), 0, 1))):.1f} deg, "
      f"after {np.degrees(np.arcsin(np.clip(np.percentile(np.linalg.norm(nf[..., :2], axis=-1)[A > 0], 99), 0, 1))):.1f} deg")

# Blender pixel rows run bottom-up; we never flipped, so save as-is.
for im in list(bpy.data.images):
    bpy.data.images.remove(im)
for o in list(bpy.data.objects):
    bpy.data.objects.remove(o)

save(bc_small, "basecolor", "JPEG", 90)
save(nm_small, "normal", "PNG")

# open the master mesh and give it the clean material
bpy.ops.wm.open_mainfile(filepath=MASTER)
obj = bpy.data.objects["MycelMark"]
ibc = bpy.data.images.load(os.path.join(TEX, "basecolor.jpg"))
ibc.colorspace_settings.name = "sRGB"
inm = bpy.data.images.load(os.path.join(TEX, "normal.png"))
inm.colorspace_settings.name = "Non-Color"
ibc.pack()
inm.pack()

m = bpy.data.materials.new("MycelPearl")
m.use_nodes = True
m.use_backface_culling = True       # closed mesh: single-sided is correct
nt = m.node_tree
bsdf = nt.nodes["Principled BSDF"]
bsdf.inputs["Metallic"].default_value = 0.0
bsdf.inputs["Roughness"].default_value = round(rough, 3)
t_bc = nt.nodes.new("ShaderNodeTexImage")
t_bc.image = ibc
t_bc.location = (-500, 250)
nt.links.new(t_bc.outputs["Color"], bsdf.inputs["Base Color"])
if USE_NORMAL:
    t_nm = nt.nodes.new("ShaderNodeTexImage")
    t_nm.image = inm
    t_nm.location = (-700, -250)
    nmap = nt.nodes.new("ShaderNodeNormalMap")
    nmap.location = (-300, -250)
    nt.links.new(t_nm.outputs["Color"], nmap.inputs["Color"])
    nt.links.new(nmap.outputs["Normal"], bsdf.inputs["Normal"])
obj.data.materials.clear()
obj.data.materials.append(m)
bpy.ops.wm.save_as_mainfile(filepath=MASTER, compress=True)
print("[tex] wrote", MASTER, "normal map:", USE_NORMAL, "roughness", round(rough, 3))
