"""Build the consumer fixture: a unit icosphere (subdivisions 3,
162 vertices) and its surface file (position + normal per vertex).
For a unit sphere centred at the origin the normal is the position
itself, so the surface file is exact by construction.

Run: blender -Y -b --python build_fixture.py -- <out_dir>
Writes <out_dir>/fixture.blend and <out_dir>/surface.txt.
"""

import bpy
import sys

argv = sys.argv[sys.argv.index("--") + 1:]
out_dir = argv[0]

bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_ico_sphere_add(subdivisions=3, radius=1.0, location=(0, 0, 0))
obj = bpy.context.active_object
obj.name = "Fixture"
mesh = obj.data

lines = []
for v in mesh.vertices:
    p = v.co
    lines.append(f"{p.x} {p.y} {p.z} {p.x} {p.y} {p.z}\n")

with open(f"{out_dir}/surface.txt", "w") as fh:
    fh.writelines(lines)

bpy.ops.wm.save_as_mainfile(filepath=f"{out_dir}/fixture.blend")
print(f"FIXTURE vertices={len(mesh.vertices)} out={out_dir}")
