"""Generate Flag Rush's three cartoon car bodies and export them as one GLB.

Run headless: blender -b --factory-startup -P make_cars.py -- OUT.glb [--render DIR]

Blender axes: front is -Y, up is +Z, ground at z = -0.5. The glTF exporter's
Y-up conversion turns that into front +Z, up +Y for three.js.
"""

import math
import os
import sys

import bmesh
import bpy
import mathutils

OUTLINE = 0.035
RING = 20


def args():
    """Output path and optional render directory from argv after '--'."""
    a = sys.argv[sys.argv.index("--") + 1:]
    render = a[a.index("--render") + 1] if "--render" in a else None
    return a[0], render


def material(name, color, metallic=0.0, rough=0.5, emissive=None):
    """A named Principled material; glTF exports name, colour, metal and roughness."""
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    p = m.node_tree.nodes["Principled BSDF"]
    p.inputs["Base Color"].default_value = (*color, 1.0)
    p.inputs["Metallic"].default_value = metallic
    p.inputs["Roughness"].default_value = rough
    if emissive:
        p.inputs["Emission Color"].default_value = (*emissive, 1.0)
        p.inputs["Emission Strength"].default_value = 1.0
    if name == "Outline":
        m.use_backface_culling = True
    return m


def mats():
    """All car materials, keyed by name."""
    return {
        "Paint": material("Paint", (0.9, 0.1, 0.1), 0.1, 0.25),
        "Glass": material("Glass", (0.08, 0.14, 0.25), 0.0, 0.1),
        "Trim": material("Trim", (0.05, 0.05, 0.06), 0.0, 0.6),
        "Chrome": material("Chrome", (0.85, 0.87, 0.9), 1.0, 0.15),
        "Rim": material("Rim", (1.0, 0.82, 0.05), 0.6, 0.3),
        "Tyre": material("Tyre", (0.07, 0.07, 0.08), 0.0, 0.9),
        "Light": material("Light", (1.0, 0.97, 0.7), 0.0, 0.3, emissive=(1.0, 0.95, 0.6)),
        "Tail": material("Tail", (1.0, 0.1, 0.1), 0.0, 0.3, emissive=(0.8, 0.0, 0.0)),
        "Flames": material("Flames", (1.0, 0.8, 0.05), 0.0, 0.4),
        "Outline": material("Outline", (0.0, 0.0, 0.0), 0.0, 1.0),
    }


def new_object(name, bm, material_list):
    """Wraps a bmesh in a mesh object linked to the scene, normals facing outward."""
    me = bpy.data.meshes.new(name)
    bm.normal_update()
    centre = sum((v.co for v in bm.verts), mathutils.Vector()) / len(bm.verts)
    if sum(f.normal.dot(f.calc_center_median() - centre) * f.calc_area() for f in bm.faces) < 0:
        bmesh.ops.reverse_faces(bm, faces=bm.faces)
    bm.to_mesh(me)
    bm.free()
    for m in material_list:
        me.materials.append(m)
    ob = bpy.data.objects.new(name, me)
    bpy.context.collection.objects.link(ob)
    return ob


def loft(name, stations, mat, roundness=4.0):
    """Skins superellipse cross-sections along Y into a closed body.

    Each station is (y, half_width, z_bottom, z_top).
    """
    bm = bmesh.new()
    rings = []
    e = 2.0 / roundness
    for y, w, zb, zt in stations:
        zc, h = (zb + zt) / 2, (zt - zb) / 2
        ring = []
        for i in range(RING):
            t = 2 * math.pi * i / RING
            c, s = math.cos(t), math.sin(t)
            x = w * math.copysign(abs(c) ** e, c)
            z = zc + h * math.copysign(abs(s) ** e, s)
            ring.append(bm.verts.new((x, y, z)))
        rings.append(ring)
    for a, b in zip(rings, rings[1:]):
        for i in range(RING):
            j = (i + 1) % RING
            bm.faces.new((a[i], a[j], b[j], b[i]))
    bm.faces.new(list(reversed(rings[0])))
    bm.faces.new(rings[-1])
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    ob = new_object(name, bm, [mat])
    for p in ob.data.polygons:
        p.use_smooth = True
    return ob


def box(name, size, loc, mat):
    """An axis-aligned box of full `size` centred on `loc`."""
    bm = bmesh.new()
    bmesh.ops.create_cube(bm, size=1.0)
    for v in bm.verts:
        v.co = (v.co.x * size[0] + loc[0], v.co.y * size[1] + loc[1], v.co.z * size[2] + loc[2])
    return new_object(name, bm, [mat])


def cylinder_x(name, radius, depth, loc, mat, segments=18):
    """A cylinder whose axis is X, centred on `loc`."""
    bm = bmesh.new()
    bmesh.ops.create_cone(bm, cap_ends=True, segments=segments, radius1=radius, radius2=radius, depth=depth)
    bmesh.ops.rotate(bm, verts=bm.verts, matrix=mathutils.Matrix.Rotation(math.pi / 2, 3, 'Z'))
    for v in bm.verts:
        x, y, z = v.co
        v.co = (z + loc[0], y + loc[1], x + loc[2])
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    ob = new_object(name, bm, [mat])
    for p in ob.data.polygons:
        p.use_smooth = len(p.vertices) == 4
    return ob


def cylinder_y(name, radius, depth, loc, mat, segments=12):
    """A cylinder whose axis is Y, centred on `loc`."""
    bm = bmesh.new()
    bmesh.ops.create_cone(bm, cap_ends=True, segments=segments, radius1=radius, radius2=radius, depth=depth)
    for v in bm.verts:
        x, y, z = v.co
        v.co = (x + loc[0], z + loc[1], y + loc[2])
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    return new_object(name, bm, [mat])


def arch(name, hub_y, hub_z, radius, x_in, x_out, mat):
    """A fender arch over a wheel: a thick half-ring in the YZ plane, extruded in X."""
    bm = bmesh.new()
    r_in, r_out, n = radius + 0.06, radius + 0.16, 10
    def ring(r, x):
        return [bm.verts.new((x, hub_y - r * math.cos(math.pi * i / n), hub_z + r * math.sin(math.pi * i / n))) for i in range(n + 1)]
    for sx in (1, -1):
        oi, oo = ring(r_in, sx * x_out), ring(r_out, sx * x_out)
        ii, io = ring(r_in, sx * x_in), ring(r_out, sx * x_in)
        for i in range(n):
            for quad in ((oi[i], oi[i + 1], oo[i + 1], oo[i]), (ii[i], io[i], io[i + 1], ii[i + 1]),
                         (oo[i], oo[i + 1], io[i + 1], io[i]), (oi[i], ii[i], ii[i + 1], oi[i + 1])):
                bm.faces.new(quad if sx > 0 else tuple(reversed(quad)))
        for a, b, c, d in ((oi[0], oo[0], io[0], ii[0]), (oi[n], ii[n], io[n], oo[n])):
            bm.faces.new((a, b, c, d) if sx > 0 else (d, c, b, a))
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    return new_object(name, bm, [mat])


def flame(name, x, y0, y1, zb, zt, mat, side):
    """A flat cartoon flame decal on the body side at |x|, tips pointing rearward."""
    bm = bmesh.new()
    zc, h = (zb + zt) / 2, (zt - zb) / 2
    pts = [(y0, zc)]
    tips = 4
    for i in range(tips):
        f = (i + 1) / tips
        y = y0 + (y1 - y0) * f
        pts.append((y - (y1 - y0) / (tips * 2), zc + h * (1 - f * 0.4)))
        pts.append((y, zc + h * 0.2 * (1 - f)))
    for i in reversed(range(tips)):
        f = (i + 1) / tips
        y = y0 + (y1 - y0) * f
        pts.append((y - (y1 - y0) / (tips * 2), zc - h * (1 - f * 0.4)))
    verts = [bm.verts.new((side * x, y, z)) for y, z in pts]
    face = bm.faces.new(verts if side > 0 else list(reversed(verts)))
    bmesh.ops.triangulate(bm, faces=[face])
    return new_object(name, bm, [mat])


def add_outline(ob, outline_mat):
    """Bakes an inverted-hull outline: an inflated, inside-out copy of the mesh."""
    if outline_mat.name not in [m.name for m in ob.data.materials]:
        ob.data.materials.append(outline_mat)
    idx = [m.name for m in ob.data.materials].index(outline_mat.name)
    bm = bmesh.new()
    bm.from_mesh(ob.data)
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-5)
    bm.normal_update()
    src = [f for f in bm.faces if f.material_index != idx]
    dup = bmesh.ops.duplicate(bm, geom=src)
    copies = {g for g in dup["geom"] if isinstance(g, bmesh.types.BMVert)}
    for a, b in dup["vert_map"].items():
        if isinstance(a, bmesh.types.BMVert):
            orig, copy = (b, a) if a in copies else (a, b)
            copy.co = orig.co + orig.normal * OUTLINE
    new_faces = [g for g in dup["geom"] if isinstance(g, bmesh.types.BMFace)]
    bmesh.ops.reverse_faces(bm, faces=new_faces)
    for f in new_faces:
        f.material_index = idx
        f.smooth = True
    bm.to_mesh(ob.data)
    bm.free()


def join(name, objects):
    """Joins objects into one named object with origin at world zero."""
    bpy.ops.object.select_all(action="DESELECT")
    for o in objects:
        o.select_set(True)
    bpy.context.view_layer.objects.active = objects[0]
    bpy.ops.object.join()
    ob = bpy.context.view_layer.objects.active
    ob.name = name
    ob.data.name = name
    return ob


def wheel(m, label, x, y, radius, body):
    """A wheel (tyre, rim, hub cap, outline) with its origin at the hub."""
    side = 1 if x > 0 else -1
    parts = [
        cylinder_x("tyre", radius, 0.28, (0, 0, 0), m["Tyre"]),
        cylinder_x("rim", radius * 0.62, 0.3, (0, 0, 0), m["Rim"]),
        cylinder_x("cap", radius * 0.22, 0.32, (0, 0, 0), m["Chrome"], 10),
    ]
    w = join(label, parts)
    add_outline(w, m["Outline"])
    w.location = (x, y, -0.5 + radius)
    w.parent = body
    return w


def wheels(m, body, front_r, rear_r, front_y, rear_y, track=0.87):
    """Four wheels named for three.js: FL/FR/RL/RR, left being +X in car space."""
    for label, x, y, r in (("wheel_FL", track, front_y, front_r), ("wheel_FR", -track, front_y, front_r),
                           ("wheel_RL", track, rear_y, rear_r), ("wheel_RR", -track, rear_y, rear_r)):
        wheel(m, label, x, y, r, body)


def finish(m, name, parts):
    """Joins chassis parts, outlines them, and parents them under a body empty."""
    body = bpy.data.objects.new(name, None)
    bpy.context.collection.objects.link(body)
    chassis = join("chassis", parts)
    add_outline(chassis, m["Outline"])
    chassis.parent = body
    return body


def wedge(m):
    """Low, sharp supercar with a canopy, side intakes and a big wing."""
    fy, ry, fr, rr = -1.35, 1.35, 0.36, 0.4
    body = loft("body", [
        (-2.1, 0.55, -0.24, -0.16), (-1.95, 0.78, -0.3, -0.02), (-1.5, 0.84, -0.32, 0.08),
        (-0.9, 0.86, -0.32, 0.18), (-0.3, 0.84, -0.32, 0.26), (0.4, 0.86, -0.32, 0.3),
        (1.1, 0.88, -0.32, 0.32), (1.7, 0.88, -0.3, 0.32), (2.0, 0.82, -0.28, 0.28), (2.1, 0.7, -0.24, 0.2),
    ], m["Paint"])
    cabin = loft("cabin", [
        (-0.95, 0.42, 0.1, 0.16), (-0.55, 0.6, 0.12, 0.46), (0.0, 0.64, 0.16, 0.6),
        (0.55, 0.62, 0.2, 0.58), (1.05, 0.5, 0.24, 0.4), (1.3, 0.36, 0.26, 0.3),
    ], m["Glass"], 3.0)
    parts = [body, cabin,
             arch("arch_f", fy, -0.5 + fr, fr, 0.74, 1.04, m["Paint"]),
             arch("arch_r", ry, -0.5 + rr, rr, 0.74, 1.04, m["Paint"]),
             box("wing", (1.9, 0.42, 0.06), (0, 1.88, 0.78), m["Paint"]),
             box("strut_l", (0.06, 0.16, 0.42), (0.55, 1.9, 0.56), m["Trim"]),
             box("strut_r", (0.06, 0.16, 0.42), (-0.55, 1.9, 0.56), m["Trim"]),
             box("intake_l", (0.06, 0.7, 0.2), (0.86, 0.55, 0.02), m["Trim"]),
             box("intake_r", (0.06, 0.7, 0.2), (-0.86, 0.55, 0.02), m["Trim"]),
             box("splitter", (1.5, 0.3, 0.05), (0, -1.93, -0.3), m["Trim"]),
             box("light_l", (0.36, 0.08, 0.08), (0.5, -1.98, -0.1), m["Light"]),
             box("light_r", (0.36, 0.08, 0.08), (-0.5, -1.98, -0.1), m["Light"]),
             box("tail", (1.4, 0.06, 0.08), (0, 2.08, 0.12), m["Tail"])]
    b = finish(m, "body_wedge", parts)
    wheels(m, b, fr, rr, fy, ry)
    return b


def hotrod(m):
    """Long-bonnet supercar with a chrome blower, side pipes and flames."""
    fy, ry, fr, rr = -1.4, 1.3, 0.34, 0.44
    body = loft("body", [
        (-2.1, 0.62, -0.26, 0.08), (-1.95, 0.8, -0.3, 0.2), (-1.2, 0.84, -0.32, 0.26),
        (-0.3, 0.84, -0.32, 0.28), (0.4, 0.84, -0.32, 0.3), (1.2, 0.88, -0.3, 0.34),
        (1.8, 0.88, -0.28, 0.34), (2.08, 0.78, -0.24, 0.26),
    ], m["Paint"], 5.0)
    cabin = loft("cabin", [
        (0.05, 0.5, 0.24, 0.3), (0.3, 0.62, 0.26, 0.66), (0.9, 0.64, 0.28, 0.7),
        (1.4, 0.58, 0.3, 0.6), (1.65, 0.46, 0.32, 0.38),
    ], m["Glass"], 3.5)
    parts = [body, cabin,
             arch("arch_f", fy, -0.5 + fr, fr, 0.74, 1.04, m["Paint"]),
             arch("arch_r", ry, -0.5 + rr, rr, 0.74, 1.04, m["Paint"]),
             box("blower", (0.52, 0.6, 0.3), (0, -0.9, 0.4), m["Chrome"]),
             box("scoop", (0.4, 0.3, 0.2), (0, -0.95, 0.66), m["Trim"]),
             cylinder_y("pipe_l", 0.07, 1.4, (0.9, 0.1, -0.24), m["Chrome"]),
             cylinder_y("pipe_r", 0.07, 1.4, (-0.9, 0.1, -0.24), m["Chrome"]),
             flame("flame_l", 0.88, -0.85, 0.75, -0.22, 0.22, m["Flames"], 1),
             flame("flame_r", 0.88, -0.85, 0.75, -0.22, 0.22, m["Flames"], -1),
             box("spoiler", (1.6, 0.26, 0.05), (0, 1.95, 0.42), m["Trim"]),
             box("grille", (0.9, 0.06, 0.2), (0, -2.08, -0.06), m["Chrome"]),
             box("light_l", (0.22, 0.08, 0.14), (0.58, -2.0, 0.04), m["Light"]),
             box("light_r", (0.22, 0.08, 0.14), (-0.58, -2.0, 0.04), m["Light"]),
             box("tail", (1.3, 0.06, 0.1), (0, 2.06, 0.14), m["Tail"])]
    b = finish(m, "body_hotrod", parts)
    wheels(m, b, fr, rr, fy, ry)
    return b


def chunky(m):
    """Bubbly, raked toy car with huge rear wheels."""
    fy, ry, fr, rr = -1.3, 1.25, 0.32, 0.48
    body = loft("body", [
        (-2.05, 0.62, -0.3, 0.04), (-1.85, 0.82, -0.34, 0.2), (-1.2, 0.88, -0.34, 0.3),
        (-0.4, 0.9, -0.3, 0.38), (0.4, 0.9, -0.26, 0.46), (1.2, 0.9, -0.22, 0.52),
        (1.8, 0.88, -0.2, 0.52), (2.05, 0.74, -0.16, 0.42),
    ], m["Paint"], 2.6)
    cabin = loft("cabin", [
        (-0.75, 0.46, 0.28, 0.34), (-0.4, 0.7, 0.3, 0.76), (0.2, 0.76, 0.34, 0.85),
        (0.8, 0.72, 0.4, 0.84), (1.3, 0.54, 0.46, 0.62),
    ], m["Glass"], 2.4)
    parts = [body, cabin,
             arch("arch_f", fy, -0.5 + fr, fr, 0.74, 1.04, m["Paint"]),
             arch("arch_r", ry, -0.5 + rr, rr, 0.74, 1.04, m["Paint"]),
             box("spoiler", (1.4, 0.3, 0.06), (0, 1.9, 0.72), m["Paint"]),
             box("strut", (0.08, 0.14, 0.2), (0, 1.9, 0.6), m["Trim"]),
             box("bumper", (1.3, 0.12, 0.12), (0, -2.06, -0.22), m["Chrome"]),
             box("light_l", (0.24, 0.08, 0.16), (0.5, -1.95, 0.0), m["Light"]),
             box("light_r", (0.24, 0.08, 0.16), (-0.5, -1.95, 0.0), m["Light"]),
             cylinder_y("exhaust", 0.09, 0.24, (0.45, 1.95, -0.12), m["Chrome"]),
             box("tail", (1.2, 0.06, 0.1), (0, 2.04, 0.22), m["Tail"])]
    b = finish(m, "body_chunky", parts)
    wheels(m, b, fr, rr, fy, ry)
    return b


def render(directory, bodies):
    """Writes a 3/4-view PNG of each body for a visual check."""
    scene = bpy.context.scene
    scene.render.engine = "BLENDER_EEVEE"
    scene.render.resolution_x, scene.render.resolution_y = 640, 400
    world = bpy.data.worlds.new("w")
    world.use_nodes = True
    world.node_tree.nodes["Background"].inputs["Color"].default_value = (0.6, 0.8, 1.0, 1)
    scene.world = world
    sun = bpy.data.objects.new("sun", bpy.data.lights.new("sun", "SUN"))
    sun.data.energy = 4
    sun.rotation_euler = (0.7, 0.2, 0.6)
    bpy.context.collection.objects.link(sun)
    cam = bpy.data.objects.new("cam", bpy.data.cameras.new("cam"))
    bpy.context.collection.objects.link(cam)
    scene.camera = cam
    cam.location = (4.2, -4.6, 2.2)
    cam.rotation_euler = (math.radians(70), 0, math.radians(42))
    for b in bodies:
        for o in bodies:
            for ob in [o, *o.children]:
                ob.hide_render = o is not b
        scene.render.filepath = os.path.join(directory, f"{b.name}.png")
        bpy.ops.render.render(write_still=True)


def main():
    """Builds the three bodies and exports them."""
    out, render_dir = args()
    bpy.ops.wm.read_factory_settings(use_empty=True)
    m = mats()
    bodies = [wedge(m), hotrod(m), chunky(m)]
    os.makedirs(os.path.dirname(os.path.abspath(out)), exist_ok=True)
    bpy.ops.export_scene.gltf(filepath=out, export_format="GLB", export_yup=True, export_apply=True)
    if render_dir:
        render(render_dir, bodies)


main()
