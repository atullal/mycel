# Inspect a glTF/USD file: counts, bounds, materials, manifold report.
# Usage: Blender -b --python inspect.py -- <file>
import bpy, bmesh, sys, mathutils
path = sys.argv[sys.argv.index("--")+1]
bpy.ops.wm.read_factory_settings(use_empty=True)
if path.endswith(".usdz") or path.endswith(".usdc") or path.endswith(".usda"):
    bpy.ops.wm.usd_import(filepath=path)
else:
    bpy.ops.import_scene.gltf(filepath=path)
for o in bpy.context.scene.objects:
    print("OBJ", o.name, o.type, "loc", tuple(round(v,4) for v in o.location), "rot", tuple(round(v,4) for v in o.rotation_euler), "scale", tuple(round(v,4) for v in o.scale), "parent", o.parent.name if o.parent else None)
    if o.type != 'MESH': continue
    me = o.data
    mw = o.matrix_world
    vs = [mw @ v.co for v in me.vertices]
    mn = [min(v[i] for v in vs) for i in range(3)]; mx = [max(v[i] for v in vs) for i in range(3)]
    print("  verts", len(me.vertices), "faces", len(me.polygons), "tris", sum(len(p.vertices)-2 for p in me.polygons))
    print("  world bounds min", [round(x,4) for x in mn], "max", [round(x,4) for x in mx])
    print("  uv layers", [l.name for l in me.uv_layers], "attrs", [a.name for a in me.attributes])
    print("  smooth faces", sum(p.use_smooth for p in me.polygons))
    bm = bmesh.new(); bm.from_mesh(me)
    nm = [e for e in bm.edges if not e.is_manifold]
    bnd = [e for e in bm.edges if e.is_boundary]
    print("  non-manifold edges", len(nm), "boundary edges", len(bnd), "loose verts", sum(1 for v in bm.verts if not v.link_edges))
    # duplicates
    kd = mathutils.kdtree.KDTree(len(bm.verts))
    for i,v in enumerate(bm.verts): kd.insert(v.co, i)
    kd.balance()
    dup = sum(1 for v in bm.verts if len(kd.find_range(v.co, 1e-5))>1)
    print("  verts with coincident twin (1e-5)", dup)
    bm.free()
    for ms in o.material_slots:
        m = ms.material
        print("  MAT", m.name if m else None)
        if m and m.use_nodes:
            for n in m.node_tree.nodes:
                extra = ""
                if n.type == 'TEX_IMAGE' and n.image:
                    extra = f" image={n.image.name} {tuple(n.image.size)} cs={n.image.colorspace_settings.name}"
                if n.type == 'BSDF_PRINCIPLED':
                    extra = " metallic=%s rough=%s" % (n.inputs['Metallic'].default_value, n.inputs['Roughness'].default_value)
                print("    node", n.type, n.name, extra)
            for l in m.node_tree.links:
                print("    link", l.from_node.name, l.from_socket.name, "->", l.to_node.name, l.to_socket.name)
