# dab-scatter reference consumer builder (Blender 5.3, headless).
#
# Builds the estate GN consumer group "DabScatter", wires it onto the
# shared fixture surface, instances the crate's placements (data
# route), smoke-tests the by-hand GN scatter route, measures parity
# of the evaluated instances against the crate placements, and saves
# the .blend + a JSON report.
#
# The dab mark texture is generated procedurally in this script
# (deterministic value noise, original work). No stock art is used:
# the original add-on's dab texture was third-party clipart and does
# not transfer.
#
# Usage:
#   blender -b --disable-autoexec -noaudio --python build_consumer.py -- \
#       placements.json fixture.obj out.blend report.json dab_mark.png
#
# (--disable-autoexec blocks scripts stored in .blend files; this
# command-line script is explicit user invocation and still runs.)
#
# NOTE on node wiring: ShaderNodeMath / ShaderNodeVectorMath repeat
# the socket names "Value" / "Vector" across inputs, so links into
# them are made by input INDEX (helper `li`), never by name.

import json
import math
import sys

import bpy
from mathutils import Euler, Matrix, Quaternion, Vector

# ---------------------------------------------------------------- args

argv = sys.argv[sys.argv.index("--") + 1:]
PLACEMENTS_PATH, FIXTURE_PATH, BLEND_OUT, REPORT_OUT, DAB_PNG = argv[:5]

TOL_POS = 1e-3
TOL_SCALE = 2e-3
TOL_QUAT_DEV = 1e-5  # 1 - |dot|


# ------------------------------------------------------- dab mark art

def _hash2(ix, iy):
    h = (ix * 374761393 + iy * 668265263 + 974634) & 0xFFFFFFFF
    h = ((h ^ (h >> 13)) * 1274126177) & 0xFFFFFFFF
    return ((h ^ (h >> 16)) & 0xFFFF) / 65535.0


def _smooth(t):
    return t * t * (3.0 - 2.0 * t)


def _vnoise(x, y):
    ix, iy = math.floor(x), math.floor(y)
    fx, fy = x - ix, y - iy
    a = _hash2(ix, iy)
    b = _hash2(ix + 1, iy)
    c = _hash2(ix, iy + 1)
    d = _hash2(ix + 1, iy + 1)
    ux, uy = _smooth(fx), _smooth(fy)
    return a + (b - a) * ux + (c - a) * uy + (a - b - c + d) * ux * uy


def _fbm(x, y, octaves=4):
    total, amp, freq = 0.0, 0.5, 1.0
    for _ in range(octaves):
        total += amp * _vnoise(x * freq, y * freq)
        freq *= 2.03
        amp *= 0.5
    return total  # roughly 0..1


def _smoothstep(e0, e1, x):
    t = min(1.0, max(0.0, (x - e0) / (e1 - e0)))
    return t * t * (3.0 - 2.0 * t)


def make_dab_image(size=128):
    """A brush dab: teardrop body, bristle streaks, grain-broken edge.
    Deterministic; white RGB (tint comes from the dab_tint
    attribute), coverage in alpha."""
    img = bpy.data.images.new("DabMark", size, size, alpha=True)
    pixels = [0.0] * (size * size * 4)
    for py in range(size):
        v = py / (size - 1)
        for px in range(size):
            u = px / (size - 1)
            dx = (u - 0.5) / 0.42
            dy = (v - 0.47) / 0.50
            # Teardrop: narrower toward the top of the dab.
            width = 1.0 - 0.38 * (dy * 0.5 + 0.5)
            rr = math.sqrt((dx / width) ** 2 + dy * dy)
            body = _smoothstep(1.0, 0.55, rr)
            ang = math.atan2(dy, dx + 1e-6)
            bristle = 0.80 + 0.20 * math.sin(ang * 11.0 + 3.0 * _fbm(u * 3.1, v * 3.1))
            grain = 0.72 + 0.50 * _fbm(u * 7.0 + 13.7, v * 7.0 + 3.1)
            alpha = min(1.0, max(0.0, body * bristle * grain))
            shade = 0.88 + 0.12 * _fbm(u * 5.0, v * 5.0)
            i = (py * size + px) * 4
            pixels[i:i + 4] = [shade, shade, shade, alpha]
    img.pixels.foreach_set(pixels)
    img.update()
    return img


# ------------------------------------------------------------- helpers

def L(tree, src, src_socket, dst, dst_socket):
    """Link by socket name (only for uniquely-named sockets)."""
    tree.links.new(src.outputs[src_socket], dst.inputs[dst_socket])


def li(tree, src, src_socket, dst, index):
    """Link into a repeated-name input by index (Math / Vector Math)."""
    tree.links.new(src.outputs[src_socket], dst.inputs[index])


def new_node(tree, bl_idname, x=0.0, y=0.0):
    node = tree.nodes.new(bl_idname)
    node.location = (x, y)
    return node


def vec_math(tree, op, x, y):
    node = new_node(tree, "ShaderNodeVectorMath", x, y)
    node.operation = op
    return node


def math_node(tree, op, x, y):
    node = new_node(tree, "ShaderNodeMath", x, y)
    node.operation = op
    return node


def combine_xyz(tree, x, y, cx=0.0, cy=0.0, cz=0.0):
    node = new_node(tree, "ShaderNodeCombineXYZ", x, y)
    node.inputs["X"].default_value = cx
    node.inputs["Y"].default_value = cy
    node.inputs["Z"].default_value = cz
    return node


# ---------------------------------------------------------------- main

def main():
    report = {"tolerances": {"pos": TOL_POS, "scale": TOL_SCALE, "quat_dev": TOL_QUAT_DEV}}

    with open(PLACEMENTS_PATH, "r", encoding="utf-8") as fh:
        dabs = json.load(fh)
    report["placements"] = len(dabs)

    bpy.ops.wm.read_factory_settings(use_empty=True)

    # --- fixture surface ---
    bpy.ops.wm.obj_import(filepath=FIXTURE_PATH)
    surface_obj = bpy.context.selected_objects[0]
    surface_obj.name = "Surface"
    # The OBJ importer puts its Y-up -> Z-up axis conversion into the
    # object matrix. Our fixture OBJ is already authored in Blender
    # (Z-up) convention -- the same frame the crate emits placements
    # in -- so the conversion must not be applied: reset the object
    # transform to identity and keep the mesh data as written.
    surface_obj.matrix_world = Matrix.Identity(4)

    # --- dab mark image ---
    dab_img = make_dab_image()
    dab_img.filepath_raw = DAB_PNG
    dab_img.file_format = "PNG"
    dab_img.save()
    dab_img.pack()

    # --- points object carrying the crate placements as attributes ---
    positions = [tuple(d["position"]) for d in dabs]

    # Euler transport check: crate Euler (XYZ) vs crate quaternion.
    max_euler_dev = 0.0
    eulers = []
    transport = "crate"
    for d in dabs:
        q_crate = Quaternion((d["orientation"][3], d["orientation"][0],
                              d["orientation"][1], d["orientation"][2]))
        e = Euler(tuple(d["euler"]), "XYZ")
        dev = 1.0 - abs(e.to_quaternion().dot(q_crate))
        max_euler_dev = max(max_euler_dev, dev)
        eulers.append(e)
    if max_euler_dev > 1e-6:
        # Fall back to Blender-canonical Euler derived from the quats.
        transport = "blender-derived"
        eulers = []
        for d in dabs:
            q = Quaternion((d["orientation"][3], d["orientation"][0],
                            d["orientation"][1], d["orientation"][2]))
            eulers.append(q.to_euler("XYZ"))
    report["euler_transport"] = transport
    report["euler_transport_max_dev"] = max_euler_dev

    mesh = bpy.data.meshes.new("DabPointsMesh")
    mesh.from_pydata(positions, [], [])
    mesh.update()
    attr_e = mesh.attributes.new("dab_euler", "FLOAT_VECTOR", "POINT")
    attr_e.data.foreach_set("vector", [c for e in eulers for c in (e.x, e.y, e.z)])
    attr_s = mesh.attributes.new("dab_scale", "FLOAT", "POINT")
    attr_s.data.foreach_set("value", [d["scale"] for d in dabs])
    attr_t = mesh.attributes.new("dab_tint", "FLOAT_COLOR", "POINT")
    attr_t.data.foreach_set(
        "color", [c for d in dabs for c in (d["tint"][0], d["tint"][1], d["tint"][2], 1.0)]
    )
    points_obj = bpy.data.objects.new("DabPoints", mesh)
    bpy.context.collection.objects.link(points_obj)
    points_obj.hide_render = True

    # --- camera object (the scatter run's camera) ---
    cam_pos = Vector((2.5, -3.0, 2.2))
    cam_dir = Vector((-0.45, 0.55, -0.4))
    cam_data = bpy.data.cameras.new("Camera")
    cam_obj = bpy.data.objects.new("Camera", cam_data)
    bpy.context.collection.objects.link(cam_obj)
    cam_obj.location = cam_pos
    cam_obj.rotation_mode = "QUATERNION"
    cam_obj.rotation_quaternion = cam_dir.to_track_quat("-Z", "Y")
    bpy.context.scene.camera = cam_obj

    # --- dab material ---
    mat = bpy.data.materials.new("DabMaterial")
    mat.use_nodes = True
    try:
        mat.surface_render_method = "DITHERED"
    except Exception:
        pass
    mt = mat.node_tree
    tex = new_node(mt, "ShaderNodeTexImage", -600, 200)
    tex.image = dab_img
    attr_node = new_node(mt, "ShaderNodeAttribute", -600, -100)
    attr_node.attribute_name = "dab_tint"
    try:
        attr_node.attribute_type = "INSTANCER"
    except Exception:
        pass
    mix = new_node(mt, "ShaderNodeMixRGB", -350, 150)
    mix.blend_type = "MULTIPLY"
    mix.inputs["Fac"].default_value = 1.0
    bsdf = mt.nodes["Principled BSDF"]
    bsdf.inputs["Roughness"].default_value = 0.9
    L(mt, tex, "Color", mix, "Color1")
    L(mt, attr_node, "Color", mix, "Color2")
    L(mt, mix, "Color", bsdf, "Base Color")
    L(mt, tex, "Alpha", bsdf, "Alpha")

    # ------------------------------------------------ GN consumer group
    group = bpy.data.node_groups.new("DabScatter", "GeometryNodeTree")
    iface = group.interface
    iface.new_socket(name="Geometry", in_out="INPUT", socket_type="NodeSocketGeometry")
    iface.new_socket(name="Placements", in_out="INPUT", socket_type="NodeSocketObject")
    s = iface.new_socket(name="Use Placement Data", in_out="INPUT", socket_type="NodeSocketBool")
    s.default_value = True
    s = iface.new_socket(name="Seed", in_out="INPUT", socket_type="NodeSocketInt")
    s.default_value = 47
    s = iface.new_socket(name="Density", in_out="INPUT", socket_type="NodeSocketFloat")
    s.default_value = 6.0
    s = iface.new_socket(name="Scale Min", in_out="INPUT", socket_type="NodeSocketFloat")
    s.default_value = 0.6
    s = iface.new_socket(name="Scale Max", in_out="INPUT", socket_type="NodeSocketFloat")
    s.default_value = 1.4
    s = iface.new_socket(name="Base Color", in_out="INPUT", socket_type="NodeSocketColor")
    s.default_value = (0.9, 0.35, 0.2, 1.0)
    s = iface.new_socket(name="Variation", in_out="INPUT", socket_type="NodeSocketFloat")
    s.default_value = 0.6
    s = iface.new_socket(name="Facing", in_out="INPUT", socket_type="NodeSocketFloat")
    s.default_value = 1.0
    iface.new_socket(name="Camera", in_out="INPUT", socket_type="NodeSocketObject")
    s = iface.new_socket(name="Dab Size", in_out="INPUT", socket_type="NodeSocketFloat")
    s.default_value = 1.0
    iface.new_socket(name="Geometry", in_out="OUTPUT", socket_type="NodeSocketGeometry")

    gin = new_node(group, "NodeGroupInput", -1500, 0)
    gout = new_node(group, "NodeGroupOutput", 1500, 0)

    # ---- shared: the dab patch (a grid) with the dab material ----
    grid = new_node(group, "GeometryNodeMeshGrid", 200, -750)
    L(group, gin, "Dab Size", grid, "Size X")
    L(group, gin, "Dab Size", grid, "Size Y")
    grid.inputs["Vertices X"].default_value = 2
    grid.inputs["Vertices Y"].default_value = 2
    setmat = new_node(group, "GeometryNodeSetMaterial", 450, -750)
    setmat.inputs["Material"].default_value = mat
    L(group, grid, "Mesh", setmat, "Geometry")

    # ---- data route: instance the crate placements ----
    info_pts = new_node(group, "GeometryNodeObjectInfo", -1000, 500)
    L(group, gin, "Placements", info_pts, "Object")

    na_euler = new_node(group, "GeometryNodeInputNamedAttribute", -1000, 300)
    na_euler.data_type = "FLOAT_VECTOR"
    na_euler.inputs["Name"].default_value = "dab_euler"
    na_scale = new_node(group, "GeometryNodeInputNamedAttribute", -1000, 150)
    na_scale.data_type = "FLOAT"
    na_scale.inputs["Name"].default_value = "dab_scale"

    e2r = new_node(group, "FunctionNodeEulerToRotation", -750, 300)
    L(group, na_euler, "Attribute", e2r, "Euler")

    # Instance scale is the per-dab scale alone (the grid patch itself
    # carries Dab Size), so world patch size = dab scale * Dab Size.
    scale_vec = combine_xyz(group, -500, 150)
    L(group, na_scale, "Attribute", scale_vec, "X")
    L(group, na_scale, "Attribute", scale_vec, "Y")
    L(group, na_scale, "Attribute", scale_vec, "Z")

    iop_data = new_node(group, "GeometryNodeInstanceOnPoints", -150, 400)
    L(group, info_pts, "Geometry", iop_data, "Points")
    L(group, setmat, "Geometry", iop_data, "Instance")
    L(group, e2r, "Rotation", iop_data, "Rotation")
    L(group, scale_vec, "Vector", iop_data, "Scale")

    # ---- by-hand route: GN-native seeded scatter (same recipe) ----
    dist = new_node(group, "GeometryNodeDistributePointsOnFaces", -1000, -200)
    dist.distribute_method = "RANDOM"
    L(group, gin, "Geometry", dist, "Mesh")
    L(group, gin, "Density", dist, "Density")
    L(group, gin, "Seed", dist, "Seed")

    nrm = new_node(group, "GeometryNodeInputNormal", -1000, -450)
    pos = new_node(group, "GeometryNodeInputPosition", -1000, -620)
    info_cam = new_node(group, "GeometryNodeObjectInfo", -1200, -850)
    L(group, gin, "Camera", info_cam, "Object")

    # view = normalize(cam_pos - point); Vector Math inputs by index.
    vsub = vec_math(group, "SUBTRACT", -750, -620)
    li(group, info_cam, "Location", vsub, 0)
    li(group, pos, "Position", vsub, 1)
    vnorm = vec_math(group, "NORMALIZE", -550, -620)
    li(group, vsub, "Vector", vnorm, 0)

    def project_onto_plane(src, src_socket, x, y):
        """t = normalize(dir - n * (dir . n)) for a vector source."""
        dotn = vec_math(group, "DOT_PRODUCT", x, y)
        li(group, src, src_socket, dotn, 0)
        li(group, nrm, "Normal", dotn, 1)
        scaled = vec_math(group, "SCALE", x + 200, y)
        li(group, nrm, "Normal", scaled, 0)
        li(group, dotn, "Value", scaled, 3)
        subn = vec_math(group, "SUBTRACT", x + 400, y)
        li(group, src, src_socket, subn, 0)
        li(group, scaled, "Vector", subn, 1)
        normn = vec_math(group, "NORMALIZE", x + 600, y)
        li(group, subn, "Vector", normn, 0)
        return normn

    t_cam = project_onto_plane(vnorm, "Vector", -750, -380)
    up_const = combine_xyz(group, -750, -160, 0.0, 1.0, 0.0)
    t_ref = project_onto_plane(up_const, "Vector", -750, -160 + 60)

    # t_blend = normalize(t_ref * (1 - Facing) + t_cam * Facing)
    one_minus = math_node(group, "SUBTRACT", 300, -160)
    one_minus.inputs[0].default_value = 1.0
    li(group, gin, "Facing", one_minus, 1)
    s_ref = vec_math(group, "SCALE", 500, -160)
    li(group, t_ref, "Vector", s_ref, 0)
    li(group, one_minus, "Value", s_ref, 3)
    s_cam = vec_math(group, "SCALE", 500, -380)
    li(group, t_cam, "Vector", s_cam, 0)
    li(group, gin, "Facing", s_cam, 3)
    t_add = vec_math(group, "ADD", 700, -280)
    li(group, s_ref, "Vector", t_add, 0)
    li(group, s_cam, "Vector", t_add, 1)
    t_blend = vec_math(group, "NORMALIZE", 900, -280)
    li(group, t_add, "Vector", t_blend, 0)

    # R1: align local Z to the face normal.
    align = new_node(group, "FunctionNodeAlignRotationToVector", -150, -320)
    align.axis = "Z"
    align.inputs["Factor"].default_value = 1.0
    L(group, nrm, "Normal", align, "Vector")

    scatter_orientation = align
    orientation_mode = "normal-only"
    try:
        # t0 = R1 * (0,1,0); twist R1 about its local Z by the signed
        # angle from t0 to t_blend around the normal.
        rotvec = new_node(group, "FunctionNodeRotateVector", 100, -320)
        y_const = combine_xyz(group, -50, -520, 0.0, 1.0, 0.0)
        L(group, y_const, "Vector", rotvec, "Vector")
        L(group, align, "Rotation", rotvec, "Rotation")
        crossn = vec_math(group, "CROSS_PRODUCT", 350, -480)
        li(group, rotvec, "Vector", crossn, 0)
        li(group, t_blend, "Vector", crossn, 1)
        sin_dot = vec_math(group, "DOT_PRODUCT", 550, -480)
        li(group, crossn, "Vector", sin_dot, 0)
        li(group, nrm, "Normal", sin_dot, 1)
        cos_dot = vec_math(group, "DOT_PRODUCT", 550, -580)
        li(group, rotvec, "Vector", cos_dot, 0)
        li(group, t_blend, "Vector", cos_dot, 1)
        atan2 = math_node(group, "ARCTAN2", 750, -520)
        li(group, sin_dot, "Value", atan2, 0)
        li(group, cos_dot, "Value", atan2, 1)
        # Blender 5.3's Rotate Rotation takes a "Rotate By" rotation,
        # not raw axis/angle: compose it via Axis Angle to Rotation
        # about the local Z (the normal, after R1).
        aa = new_node(group, "FunctionNodeAxisAngleToRotation", 800, -160)
        z_axis = combine_xyz(group, 650, -160, 0.0, 0.0, 1.0)
        L(group, z_axis, "Vector", aa, "Axis")
        L(group, atan2, "Value", aa, "Angle")
        twist = new_node(group, "FunctionNodeRotateRotation", 950, -320)
        L(group, align, "Rotation", twist, "Rotation")
        L(group, aa, "Rotation", twist, "Rotate By")
        scatter_orientation = twist
        orientation_mode = "normal+camera-azimuth"
    except Exception as exc:  # node set differs: fall back, recorded
        report["scatter_orientation_fallback"] = repr(exc)
    report["scatter_orientation"] = orientation_mode

    # Scatter-route scale: Random Value in [Scale Min, Scale Max].
    rnd_scale = new_node(group, "FunctionNodeRandomValue", -150, -750)
    rnd_scale.data_type = "FLOAT"
    L(group, gin, "Scale Min", rnd_scale, "Min")
    L(group, gin, "Scale Max", rnd_scale, "Max")
    L(group, gin, "Seed", rnd_scale, "Seed")
    sc_vec = combine_xyz(group, 100, -750)
    L(group, rnd_scale, "Value", sc_vec, "X")
    L(group, rnd_scale, "Value", sc_vec, "Y")
    L(group, rnd_scale, "Value", sc_vec, "Z")

    iop_scatter = new_node(group, "GeometryNodeInstanceOnPoints", -150, 100)
    L(group, dist, "Points", iop_scatter, "Points")
    L(group, setmat, "Geometry", iop_scatter, "Instance")
    L(group, scatter_orientation, "Rotation", iop_scatter, "Rotation")
    L(group, sc_vec, "Vector", iop_scatter, "Scale")

    # Scatter-route tint: m = 1 + (u - 0.5) * Variation; tint = Base * m.
    # The tint Random Value's seed is set statically at build time
    # (group Seed + 7919): its Seed socket is int-typed and cannot
    # take the float output of a Math node.
    rnd_tint = new_node(group, "FunctionNodeRandomValue", 250, -900)
    rnd_tint.data_type = "FLOAT"
    rnd_tint.inputs["Min"].default_value = 0.0
    rnd_tint.inputs["Max"].default_value = 1.0
    rnd_tint.inputs["Seed"].default_value = 47 + 7919
    tint_sub = math_node(group, "SUBTRACT", 450, -900)
    li(group, rnd_tint, "Value", tint_sub, 0)
    tint_sub.inputs[1].default_value = 0.5
    tint_mul = math_node(group, "MULTIPLY", 600, -900)
    li(group, tint_sub, "Value", tint_mul, 0)
    li(group, gin, "Variation", tint_mul, 1)
    tint_add = math_node(group, "ADD", 750, -900)
    tint_add.inputs[0].default_value = 1.0
    li(group, tint_mul, "Value", tint_add, 1)
    tint_scale = vec_math(group, "SCALE", 900, -900)
    li(group, gin, "Base Color", tint_scale, 0)
    li(group, tint_add, "Value", tint_scale, 3)
    store_tint = new_node(group, "GeometryNodeStoreNamedAttribute", 1100, 100)
    store_tint.data_type = "FLOAT_COLOR"
    store_tint.domain = "INSTANCE"
    store_tint.inputs["Name"].default_value = "dab_tint"
    L(group, iop_scatter, "Instances", store_tint, "Geometry")
    L(group, tint_scale, "Vector", store_tint, "Value")

    # ---- select route, join with the surface, output ----
    switch = new_node(group, "GeometryNodeSwitch", 800, 300)
    switch.input_type = "GEOMETRY"
    L(group, gin, "Use Placement Data", switch, "Switch")
    L(group, store_tint, "Geometry", switch, "False")
    L(group, iop_data, "Instances", switch, "True")
    join = new_node(group, "GeometryNodeJoinGeometry", 1100, 200)
    L(group, gin, "Geometry", join, "Geometry")
    L(group, switch, "Output", join, "Geometry")
    L(group, join, "Geometry", gout, "Geometry")

    # ---- wire the modifier ----
    # Blender 5.3 modifier inputs live at
    # mod.properties.inputs.<identifier>.value (the 4.x-era
    # mod[identifier] ID-property route is gone).
    mod = surface_obj.modifiers.new("DabScatter", "NODES")
    mod.node_group = group
    ids = {}
    for item in group.interface.items_tree:
        if getattr(item, "item_type", None) == "SOCKET" and item.in_out == "INPUT":
            ids[item.name] = item.identifier

    def set_input(name, value):
        setattr(getattr(mod.properties.inputs, ids[name]), "value", value)

    set_input("Placements", points_obj)
    set_input("Camera", cam_obj)
    set_input("Use Placement Data", True)
    set_input("Seed", 47)
    set_input("Density", 6.0)
    set_input("Scale Min", 0.6)
    set_input("Scale Max", 1.4)
    set_input("Base Color", (0.9, 0.35, 0.2, 1.0))
    set_input("Variation", 0.6)
    set_input("Facing", 1.0)
    set_input("Dab Size", 1.0)

    # ------------------------------------------------ parity (data route)
    def collect_instances():
        dg = bpy.context.evaluated_depsgraph_get()
        found = []
        debug = []
        for inst in dg.object_instances:
            if not inst.is_instance:
                continue
            if len(debug) < 4:
                debug.append({
                    "object": getattr(inst.object, "name", "?"),
                    "instance_object": getattr(
                        getattr(inst, "instance_object", None), "name", "?"),
                })
            found.append(inst.matrix_world.copy())
        return found, debug

    matrices, debug = collect_instances()
    report["instance_debug"] = debug
    report["instances_found"] = len(matrices)

    remaining = list(range(len(dabs)))
    max_pos = 0.0
    max_scale = 0.0
    min_dot = 1.0
    for m in matrices:
        loc = m.to_translation()
        best, best_d2 = None, None
        for i in remaining:
            p = dabs[i]["position"]
            d2 = (loc.x - p[0]) ** 2 + (loc.y - p[1]) ** 2 + (loc.z - p[2]) ** 2
            if best_d2 is None or d2 < best_d2:
                best, best_d2 = i, d2
        if best is None:
            break
        remaining.remove(best)
        d = dabs[best]
        max_pos = max(max_pos, math.sqrt(best_d2))
        basis = m.to_3x3()
        scales = [basis.col[j].length for j in range(3)]
        max_scale = max(max_scale, abs(sum(scales) / 3.0 - d["scale"]))
        if min(scales) > 1e-12:
            cols = [basis.col[j] / scales[j] for j in range(3)]
            rot = Matrix((
                (cols[0].x, cols[1].x, cols[2].x),
                (cols[0].y, cols[1].y, cols[2].y),
                (cols[0].z, cols[1].z, cols[2].z),
            ))
            qi = rot.to_quaternion()
            qc = Quaternion((d["orientation"][3], d["orientation"][0],
                             d["orientation"][1], d["orientation"][2]))
            min_dot = min(min_dot, abs(qi.dot(qc)))
        else:
            min_dot = 0.0
    report["unmatched_placements"] = len(remaining)
    report["max_pos_err"] = max_pos
    report["max_scale_err"] = max_scale
    report["min_quat_dot"] = min_dot
    report["quat_dev"] = 1.0 - min_dot
    report["parity_pass"] = bool(
        len(matrices) == len(dabs)
        and not remaining
        and max_pos <= TOL_POS
        and max_scale <= TOL_SCALE
        and (1.0 - min_dot) <= TOL_QUAT_DEV
    )

    # --------------------------------------- by-hand route smoke test
    set_input("Use Placement Data", False)
    bpy.context.view_layer.update()
    scatter_mats, _ = collect_instances()
    finite = all(
        math.isfinite(c) for m in scatter_mats for row in m for c in row
    )
    report["scatter_route_instances"] = len(scatter_mats)
    report["scatter_route_finite"] = bool(finite)
    report["scatter_route_smoke_pass"] = bool(len(scatter_mats) > 0 and finite)
    set_input("Use Placement Data", True)
    bpy.context.view_layer.update()

    bpy.ops.wm.save_as_mainfile(filepath=BLEND_OUT)
    with open(REPORT_OUT, "w", encoding="utf-8") as fh:
        json.dump(report, fh, indent=2, sort_keys=True)
    print("DAB-SCATTER REPORT:", json.dumps(report, sort_keys=True))


if __name__ == "__main__":
    main()
