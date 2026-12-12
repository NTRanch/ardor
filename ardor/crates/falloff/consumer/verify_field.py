"""Parity verification: read the field back off the EVALUATED probe
geometry and compare it against the crate's field text. The probe
group displaces each vertex along its normal by its acc_thickness
value inside Geometry Nodes, so the check is two-fold per vertex:
the acc_coverage / acc_thickness attributes on the evaluated mesh
equal the crate's values, and the displaced position equals
surface position + normal x thickness. Also report the evaluated
shell's size as a sanity check that the shell exists.

Tolerance: 1e-6 absolute throughout. Attributes are stored as f32
end to end, so agreement is expected to be exact or within one
float-print ulp.

Run: blender -Y -b <consumer.blend> --python verify_field.py -- <surface.txt> <field.txt>
Prints one `PARITY ...` line; exit code 0 on PASS, 1 otherwise
(script errors included — Blender alone would exit 0 on those).
"""

import bpy
import json
import sys
import traceback

TOL = 1e-6


def read_rows(path, width):
    rows = []
    with open(path) as fh:
        for line in fh:
            line = line.strip()
            if not line or line.startswith("#"):
                continue
            rows.append([float(x) for x in line.split()[:width]])
    return rows


def main(surface_path, field_path):
    surface = read_rows(surface_path, 6)
    field = read_rows(field_path, 2)
    if len(surface) != len(field):
        raise ValueError("surface/field count mismatch")

    dg = bpy.context.evaluated_depsgraph_get()

    probe = bpy.data.objects["Fixture Probe"]
    ev = probe.evaluated_get(dg)
    pmesh = ev.to_mesh()
    positions = [(v.co.x, v.co.y, v.co.z) for v in pmesh.vertices]
    cov_data = pmesh.attributes["acc_coverage"].data
    thick_data = pmesh.attributes["acc_thickness"].data
    if len(positions) != len(field):
        raise ValueError(f"probe points {len(positions)} != field points {len(field)}")

    max_pos = max_cov = max_thick = 0.0
    for i, (pos, (cov, thick)) in enumerate(zip(positions, field)):
        s = surface[i]
        for axis in range(3):
            expected = s[axis] + s[axis + 3] * thick
            max_pos = max(max_pos, abs(pos[axis] - expected))
        max_cov = max(max_cov, abs(cov_data[i].value - cov))
        max_thick = max(max_thick, abs(thick_data[i].value - thick))
    ev.to_mesh_clear()

    shell = bpy.data.objects["Fixture Shell"]
    sev = shell.evaluated_get(dg)
    smesh = sev.to_mesh()
    shell_verts = len(smesh.vertices)
    shell_faces = len(smesh.polygons)
    if smesh.vertices:
        xs = [v.co.x for v in smesh.vertices]
        ys = [v.co.y for v in smesh.vertices]
        zs = [v.co.z for v in smesh.vertices]
        shell_extent = max(max(xs) - min(xs), max(ys) - min(ys), max(zs) - min(zs))
    else:
        shell_extent = 0.0
    sev.to_mesh_clear()

    covered = sum(1 for cov, _ in field if cov > 0.0)
    result = {
        "points": len(field),
        "points_with_coverage": covered,
        "max_displaced_position_diff": max_pos,
        "max_coverage_diff": max_cov,
        "max_thickness_diff": max_thick,
        "tolerance": TOL,
        "shell_vertices": shell_verts,
        "shell_faces": shell_faces,
        "shell_max_extent": shell_extent,
        "fixture_max_extent": 2.0,
    }
    ok = max_pos <= TOL and max_cov <= TOL and max_thick <= TOL and shell_faces > 0
    result["verdict"] = "PASS" if ok else "FAIL"
    print("PARITY " + json.dumps(result))
    return 0 if ok else 1


if __name__ == "__main__":
    argv = sys.argv[sys.argv.index("--") + 1:]
    try:
        code = main(argv[0], argv[1])
    except Exception:
        traceback.print_exc()
        print('PARITY {"verdict": "ERROR"}')
        code = 1
    sys.exit(code)
