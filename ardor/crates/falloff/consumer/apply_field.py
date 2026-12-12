"""Apply a computed accumulation field to the fixture and build the
estate reference consumer: the "Accumulation Shell" GN group.

The group is the by-hand surface of the primitive. Its parameter
surface is its exposed, named group inputs (Geometry, Coverage
Cutoff, Voxel Size, Volume Threshold) plus a documented attribute
contract: the field arrives as POINT-domain float attributes
`acc_coverage` and `acc_thickness`, baked here from the crate's
field text. Internals:

    Geometry ─┬─ Mesh to Points (selection: acc_coverage > cutoff)
              │        └─ Points to Volume (radius: acc_thickness,
              │           exactly where the original drove its radius)
              │           ─ Volume to Mesh ─┐
              └─────────────────────────────┴─ Join ─ Out

A second object carries the "Accumulation Probe" group: it
displaces every vertex along its (radial) normal by its
`acc_thickness` value, inside the group. The verifier reads the
evaluated probe and checks both that the attributes survived
evaluation and that the displaced positions equal
position + normal x thickness from the crate's field — i.e. the
group provably consumed the field data. (A Mesh-to-Points probe
was tried first: evaluated point clouds do not survive `to_mesh()`
— 0 vertices, attributes gone — so the probe stays a mesh.)

Run: blender -Y -b <fixture.blend> --python apply_field.py -- <field.txt> <out.blend>
"""

import bpy
import sys

argv = sys.argv[sys.argv.index("--") + 1:]
field_path, out_path = argv[0], argv[1]

field = []
with open(field_path) as fh:
    for line in fh:
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        cov, thick = line.split()
        field.append((float(cov), float(thick)))

obj = bpy.context.active_object
if obj is None or obj.type != "MESH":
    obj = next(o for o in bpy.data.objects if o.type == "MESH")
mesh = obj.data
assert len(field) == len(mesh.vertices), (
    f"field points {len(field)} != vertices {len(mesh.vertices)}"
)

cov_attr = mesh.attributes.new(name="acc_coverage", type="FLOAT", domain="POINT")
thick_attr = mesh.attributes.new(name="acc_thickness", type="FLOAT", domain="POINT")
for i, (cov, thick) in enumerate(field):
    cov_attr.data[i].value = cov
    thick_attr.data[i].value = thick


def new_group(name):
    group = bpy.data.node_groups.new(name=name, type="GeometryNodeTree")
    group.interface.new_socket(name="Geometry", in_out="INPUT", socket_type="NodeSocketGeometry")
    group.interface.new_socket(name="Geometry", in_out="OUTPUT", socket_type="NodeSocketGeometry")
    nodes, links = group.nodes, group.links
    gin = nodes.new("NodeGroupInput")
    gout = nodes.new("NodeGroupOutput")
    gout.location = (900, 0)
    return group, nodes, links, gin, gout


def named_attr(nodes, name, x, y):
    node = nodes.new("GeometryNodeInputNamedAttribute")
    node.inputs["Name"].default_value = name
    node.location = (x, y)
    return node


def build_shell_group():
    group, nodes, links, gin, gout = new_group("Accumulation Shell")
    # Exposed parameter surface: named group inputs, grouped by the
    # interface order below (coverage gate, then volume shaping).
    cutoff = group.interface.new_socket(
        name="Coverage Cutoff", in_out="INPUT", socket_type="NodeSocketFloat"
    )
    cutoff.default_value = 0.0
    cutoff.min_value = 0.0
    cutoff.max_value = 1.0
    voxel = group.interface.new_socket(
        name="Voxel Size", in_out="INPUT", socket_type="NodeSocketFloat"
    )
    voxel.default_value = 0.02
    voxel.min_value = 0.001
    threshold = group.interface.new_socket(
        name="Volume Threshold", in_out="INPUT", socket_type="NodeSocketFloat"
    )
    threshold.default_value = 0.1

    cov = named_attr(nodes, "acc_coverage", 0, -220)
    cov.label = "Field: coverage"
    thick = named_attr(nodes, "acc_thickness", 0, -360)
    thick.label = "Field: thickness"

    gate = nodes.new("ShaderNodeMath")
    gate.operation = "GREATER_THAN"
    gate.label = "Coverage gate"
    gate.location = (220, -220)
    links.new(cov.outputs["Attribute"], gate.inputs[0])
    links.new(gin.outputs["Coverage Cutoff"], gate.inputs[1])

    m2p = nodes.new("GeometryNodeMeshToPoints")
    m2p.label = "Surface points"
    m2p.location = (220, 0)
    links.new(gin.outputs["Geometry"], m2p.inputs["Mesh"])
    links.new(gate.outputs["Value"], m2p.inputs["Selection"])

    p2v = nodes.new("GeometryNodePointsToVolume")
    p2v.label = "Points to volume"
    p2v.location = (440, 0)
    links.new(m2p.outputs["Points"], p2v.inputs["Points"])
    links.new(thick.outputs["Attribute"], p2v.inputs["Radius"])
    links.new(gin.outputs["Voxel Size"], p2v.inputs["Voxel Size"])
    try:
        p2v.inputs["Resolution Mode"].default_value = "Size"
    except Exception as exc:  # older/newer socket shape: keep default
        print("note: PtV resolution mode not set:", exc)

    v2m = nodes.new("GeometryNodeVolumeToMesh")
    v2m.label = "Volume to mesh"
    v2m.location = (640, 0)
    links.new(p2v.outputs["Volume"], v2m.inputs["Volume"])
    links.new(gin.outputs["Volume Threshold"], v2m.inputs["Threshold"])

    join = nodes.new("GeometryNodeJoinGeometry")
    join.location = (820, 0)
    links.new(v2m.outputs["Mesh"], join.inputs["Geometry"])
    links.new(gin.outputs["Geometry"], join.inputs["Geometry"])
    links.new(join.outputs["Geometry"], gout.inputs["Geometry"])
    return group


def build_probe_group():
    group, nodes, links, gin, gout = new_group("Accumulation Probe")
    thick = named_attr(nodes, "acc_thickness", 0, -200)
    thick.label = "Field: thickness"
    pos = nodes.new("GeometryNodeInputPosition")
    pos.location = (0, 0)
    norm = nodes.new("ShaderNodeVectorMath")
    norm.operation = "NORMALIZE"
    norm.label = "Radial normal (unit fixture)"
    norm.location = (220, 0)
    links.new(pos.outputs["Position"], norm.inputs[0])
    scale = nodes.new("ShaderNodeVectorMath")
    scale.operation = "SCALE"
    scale.label = "normal x thickness"
    scale.location = (440, 0)
    links.new(norm.outputs["Vector"], scale.inputs[0])
    links.new(thick.outputs["Attribute"], scale.inputs["Scale"])
    set_pos = nodes.new("GeometryNodeSetPosition")
    set_pos.label = "Displace by thickness"
    set_pos.location = (640, 0)
    links.new(gin.outputs["Geometry"], set_pos.inputs["Geometry"])
    links.new(scale.outputs["Vector"], set_pos.inputs["Offset"])
    links.new(set_pos.outputs["Geometry"], gout.inputs["Geometry"])
    return group


shell_group = build_shell_group()
probe_group = build_probe_group()

shell_obj = obj
shell_obj.name = "Fixture Shell"
mod = shell_obj.modifiers.new(name="Accumulation Shell", type="NODES")
mod.node_group = shell_group

probe_obj = obj.copy()
probe_obj.data = mesh
probe_obj.name = "Fixture Probe"
probe_obj.modifiers.clear()  # the copy inherited the shell modifier
bpy.context.collection.objects.link(probe_obj)
pmod = probe_obj.modifiers.new(name="Accumulation Probe", type="NODES")
pmod.node_group = probe_group

bpy.ops.wm.save_as_mainfile(filepath=out_path)
print(f"APPLIED points={len(field)} out={out_path}")
