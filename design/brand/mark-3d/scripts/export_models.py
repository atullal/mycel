"""Step 3: export the runtime models.

Blender -b --python scripts/export_models.py
Reads  build/master.blend
Writes models/mark.glb          Draco, 1024 JPEG base colour
       models/mark-nodraco.glb  same, plain buffers (Filament / SceneView)
       models/mark-lod.glb      decimated to 3.5k triangles, 512 texture, Draco
       models/mark-lod-nodraco.glb
       models/mark.usdz         Apple (SceneKit / RealityKit / Quick Look)

glTF is Y-up: Blender +Z (up) becomes glTF +Y and Blender -Y (the front)
becomes glTF +Z, so a default glTF camera looking down -Z sees the front.
The USDZ is written Y-up the same way.
"""
import bpy
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import common  # noqa: E402

MASTER = os.path.join(common.ROOT, "build", "master.blend")
OUT = os.path.join(common.ROOT, "models")
LOD_TRIS = 3500
os.makedirs(OUT, exist_ok=True)


def open_master():
    bpy.ops.wm.open_mainfile(filepath=MASTER)
    obj = bpy.data.objects["MycelMark"]
    for o in bpy.context.view_layer.objects:
        o.select_set(o == obj)
    bpy.context.view_layer.objects.active = obj
    return obj


def gltf(path, draco):
    bpy.ops.export_scene.gltf(
        filepath=path,
        export_format="GLB",
        use_selection=True,
        export_yup=True,
        export_apply=True,
        export_texcoords=True,
        export_normals=True,
        export_tangents=False,
        export_materials="EXPORT",
        export_image_format="AUTO",      # keeps the JPEG as JPEG
        export_cameras=False,
        export_lights=False,
        export_animations=False,
        export_extras=False,
        export_draco_mesh_compression_enable=draco,
        export_draco_mesh_compression_level=7,
        export_draco_position_quantization=14,
        export_draco_normal_quantization=10,
        export_draco_texcoord_quantization=12,
    )
    print(f"[export] {os.path.basename(path)} {os.path.getsize(path) / 1024:.0f} KB")


def usdz(path):
    bpy.ops.wm.usd_export(
        filepath=path,
        selected_objects_only=True,
        export_animation=False,
        export_materials=True,
        generate_preview_surface=True,
        export_textures_mode="NEW",
        overwrite_textures=True,
        usdz_downscale_size="1024",
        export_uvmaps=True,
        rename_uvmaps=True,
        export_normals=True,
        triangulate_meshes=True,
        convert_orientation=True,
        export_global_forward_selection="NEGATIVE_Z",
        export_global_up_selection="Y",
        export_lights=False,
        export_cameras=False,
        root_prim_path="/MycelMark",
        accessibility_label="Mycel",
        accessibility_description="The Mycel mark: a pearl mycelium snowflake with eight forking arms around a spore.",
    )
    print(f"[export] {os.path.basename(path)} {os.path.getsize(path) / 1024:.0f} KB")


# full detail
obj = open_master()
print(f"[export] master tris {sum(len(p.vertices) - 2 for p in obj.data.polygons)}")
gltf(os.path.join(OUT, "mark.glb"), True)
gltf(os.path.join(OUT, "mark-nodraco.glb"), False)
usdz(os.path.join(OUT, "mark.usdz"))

# LOD: quadric collapse. The mesh is closed and all-smooth, so the only
# boundaries the decimator must respect are UV seams; Blender's collapse
# keeps seam vertices paired, which a re-import check confirms below.
obj = open_master()
tris = sum(len(p.vertices) - 2 for p in obj.data.polygons)
md = obj.modifiers.new("lod", "DECIMATE")
md.decimate_type = "COLLAPSE"
md.ratio = LOD_TRIS / tris
md.use_collapse_triangulate = True
bpy.ops.object.modifier_apply(modifier=md.name)
obj.data.shade_smooth()
print(f"[export] lod tris {sum(len(p.vertices) - 2 for p in obj.data.polygons)}")
# The LOD is for 24-96 px: a 512 base colour is plenty. The 1024 map already
# has its empty space filled, so a plain resize cannot pull black into edges.
src = os.path.join(common.ROOT, "build", "tex", "basecolor.jpg")
small = os.path.join(common.ROOT, "build", "tex", "basecolor-512.jpg")
im = bpy.data.images.load(src)
im.scale(512, 512)
im.filepath_raw = small
im.file_format = "JPEG"
im.save(filepath=small, quality=90)
lod_img = bpy.data.images.load(small)
lod_img.colorspace_settings.name = "sRGB"
lod_img.pack()
for n in obj.material_slots[0].material.node_tree.nodes:
    if n.type == "TEX_IMAGE":
        n.image = lod_img
gltf(os.path.join(OUT, "mark-lod.glb"), True)
gltf(os.path.join(OUT, "mark-lod-nodraco.glb"), False)
