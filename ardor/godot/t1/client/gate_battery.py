#!/usr/bin/env python3
"""ardor T1 gate battery — external agent session vs live Godot editor.

Independent of the addon: ground truth is parsed here from the
project files on disk (project.godot, main.tscn, the .tres files),
never from the session. Gates:

  contract.freeze        contract file's freeze hash recomputes
  endpoint.appears       the editor's plugin publishes its endpoint
  endpoint.contract      endpoint cites the frozen contract
  refuse.noauth          a query as first frame is refused + closed
  refuse.wrongtoken      a wrong token is refused + closed
  describe.surface       describe == contract (ops, freeze, read_only)
  mutation.construction  mutation ops -> unknown_op; surface has none
  scenes.list            live answer == .tscn files on disk
  scene.current          the scene the editor holds open
  nodes.tree             live tree == tree parsed from main.tscn
  node.properties.*      planted values read back exactly (per node)
  resources.list         live answer == .tres files on disk
  resource.properties.*  planted values read back exactly (per resource)
  project.settings       planted settings read back exactly
  liveness.superset      session returns live-object properties the
                         .tscn never stored (not a file echo)
  twin.sessions          two full sessions byte-identical (canonical)

Exit code 0 iff every gate passes. Writes evidence/battery-transcript.json.
"""

import hashlib
import json
import re
import socket
import sys
import time
from pathlib import Path

T1 = Path(__file__).resolve().parent.parent
PROJECT = T1 / "project"
CONTRACT_PATH = T1 / "contract" / "session-contract.json"
ENDPOINT_PATH = PROJECT / ".ardor-session" / "endpoint.json"
EVIDENCE = T1 / "evidence"

SETTING_KEYS = [
    "application/config/name",
    "ardor_t1/planted/setting_code",
    "ardor_t1/planted/tick_target",
    "physics/common/physics_ticks_per_second",
]
MUTATION_OPS = [
    "godot.node.set_property",
    "godot.node.add_child",
    "godot.node.remove",
    "godot.scene.save",
    "godot.project.set_setting",
    "session.execute_command",
]

GATES = []


def gate(name, ok, detail=""):
    GATES.append((name, bool(ok)))
    print(("PASS " if ok else "FAIL ") + name + ((" :: " + detail) if detail else ""), flush=True)
    return ok


def canonical(obj):
    return json.dumps(obj, sort_keys=True, separators=(",", ":"), ensure_ascii=False)


# ---------------------------------------------------------------------
# Ground truth from disk
# ---------------------------------------------------------------------

def parse_scalar(raw):
    raw = raw.strip()
    if raw.startswith('"') and raw.endswith('"'):
        return json.loads(raw)
    if raw in ("true", "false"):
        return raw == "true"
    if re.fullmatch(r"-?\d+", raw):
        return int(raw)
    if re.fullmatch(r"-?\d+\.\d+([eE][+-]?\d+)?", raw):
        return float(raw)
    return raw


def parse_value(raw, ext_ids):
    raw = raw.strip()
    m = re.fullmatch(r"Vector2\(([^)]*)\)", raw)
    if m:
        x, y = (float(p) for p in m.group(1).split(","))
        return ("Vector2", x, y)
    m = re.fullmatch(r"Vector3\(([^)]*)\)", raw)
    if m:
        x, y, z = (float(p) for p in m.group(1).split(","))
        return ("Vector3", x, y, z)
    m = re.fullmatch(r"Color\(([^)]*)\)", raw)
    if m:
        r, g, b, a = (float(p) for p in m.group(1).split(","))
        return ("Color", r, g, b, a)
    m = re.fullmatch(r'ExtResource\("([^"]+)"\)', raw)
    if m:
        return ("Resource", ext_ids.get(m.group(1), "?"))
    m = re.fullmatch(r'SubResource\("([^"]+)"\)', raw)
    if m:
        return ("SubResource", m.group(1))
    if raw.startswith("[") and raw.endswith("]"):
        inner = raw[1:-1].strip()
        if not inner:
            return []
        return [parse_value(p, ext_ids) for p in inner.split(", ")]
    return parse_scalar(raw)


def parse_tscn(path):
    """Return (nodes, resource_props): nodes maps path -> {name,type,props}."""
    text = path.read_text(encoding="utf-8")
    ext_ids = {}
    nodes = {}
    resource_props = {}
    section = None
    for line in text.splitlines():
        s = line.strip()
        m = re.match(r'\[ext_resource [^\]]*path="([^"]+)" id="([^"]+)"', s)
        if m:
            ext_ids[m.group(2)] = m.group(1)
            section = None
            continue
        m = re.match(r'\[node name="([^"]+)" type="([^"]+)"(?: parent="([^"]*)")?', s)
        if m:
            name, typ, parent = m.group(1), m.group(2), m.group(3)
            if parent is None:
                p = "."
            elif parent == ".":
                p = name
            else:
                p = parent + "/" + name
            nodes[p] = {"name": name, "type": typ, "props": {}}
            section = ("node", p)
            continue
        if s.startswith("[resource]"):
            section = ("resource", None)
            continue
        if s.startswith("["):
            section = None
            continue
        m = re.match(r"^([A-Za-z0-9_/]+) = (.+)$", s)
        if m and section:
            val = parse_value(m.group(2), ext_ids)
            if section[0] == "node":
                nodes[section[1]]["props"][m.group(1)] = val
            elif section[0] == "resource":
                resource_props[m.group(1)] = val
    return nodes, resource_props


def parse_project_godot(path):
    settings = {}
    section = ""
    for line in path.read_text(encoding="utf-8").splitlines():
        s = line.strip()
        m = re.match(r"\[([^\]]+)\]", s)
        if m:
            section = m.group(1)
            continue
        m = re.match(r"^([A-Za-z0-9_/]+)=(.*)$", s)
        if m and section:
            settings[section + "/" + m.group(1)] = parse_scalar(m.group(2))
    return settings


def disk_files(exts):
    out = []
    for p in sorted(PROJECT.rglob("*")):
        if not p.is_file():
            continue
        rel = p.relative_to(PROJECT)
        if any(part.startswith(".") for part in rel.parts):
            continue
        if p.suffix.lstrip(".") in exts:
            out.append("res://" + rel.as_posix())
    return sorted(out)


def normalize(v):
    """Session tagged encodings -> the tuples parse_value produces."""
    if isinstance(v, dict) and "$variant" in v:
        t = v["$variant"]
        if t == "Vector2":
            return ("Vector2", float(v["x"]), float(v["y"]))
        if t == "Vector3":
            return ("Vector3", float(v["x"]), float(v["y"]), float(v["z"]))
        if t == "Color":
            return ("Color", float(v["r"]), float(v["g"]), float(v["b"]), float(v["a"]))
        if t == "Resource":
            return ("Resource", v["path"])
        return ("tagged", t)
    if isinstance(v, list):
        return [normalize(i) for i in v]
    if isinstance(v, float) and v.is_integer():
        return v  # keep float; == against int holds in Python
    return v


def values_equal(a, b):
    return normalize(a) == b


# ---------------------------------------------------------------------
# Session client
# ---------------------------------------------------------------------

class Session:
    def __init__(self, endpoint):
        self.sock = socket.create_connection((endpoint["host"], endpoint["port"]), timeout=15)
        self.file = self.sock.makefile("r", encoding="utf-8", newline="\n")
        self.next_id = 0

    def send_frame(self, frame):
        self.sock.sendall((json.dumps(frame) + "\n").encode("utf-8"))

    def read_frame(self):
        line = self.file.readline()
        if line == "":
            return None
        return json.loads(line)

    def call(self, op, args=None):
        self.next_id += 1
        self.send_frame({"v": 1, "id": self.next_id, "op": op, "args": args or {}})
        return self.read_frame()

    def auth(self, token):
        return self.call("session.auth", {"token": token})

    def close(self):
        try:
            self.file.close()
            self.sock.close()
        except OSError:
            pass


def expect_refusal(endpoint, frame, want_code):
    """Send `frame` as the first frame; expect refusal + host close."""
    s = Session(endpoint)
    s.send_frame(frame)
    resp = s.read_frame()
    closed = False
    if resp is not None:
        try:
            s.sock.settimeout(5)
            closed = s.file.readline() == ""
        except OSError:
            closed = True
    s.close()
    return resp, closed


# ---------------------------------------------------------------------
# Battery
# ---------------------------------------------------------------------

def run_battery(endpoint):
    s = Session(endpoint)
    auth = s.auth(endpoint["token"])
    assert auth and auth.get("ok") is True, f"auth failed: {auth}"
    transcript = {}

    def rec(label, frame):
        transcript[label] = frame
        return frame

    rec("describe", s.call("session.describe"))
    rec("ping", s.call("session.ping"))
    rec("scenes.list", s.call("godot.scenes.list"))
    rec("scene.current", s.call("godot.scene.current"))
    rec("nodes.tree", s.call("godot.nodes.tree"))
    for p in [".", "PlantedSprite", "PlantedLabel", "PlantedTimer"]:
        rec("node.properties:" + p, s.call("godot.node.properties", {"path": p}))
    rec("resources.list", s.call("godot.resources.list"))
    for rp in ["res://data/planted_resource.tres", "res://data/planted_material.tres"]:
        rec("resource.properties:" + rp, s.call("godot.resource.properties", {"path": rp}))
    rec("project.settings.keys", s.call("godot.project.settings", {"keys": SETTING_KEYS}))
    rec("project.settings.prefix", s.call("godot.project.settings", {"prefix": "ardor_t1/"}))
    for mop in MUTATION_OPS:
        rec("mutation:" + mop, s.call(mop, {"path": "PlantedSprite", "property": "position", "value": [0, 0]}))
    s.close()
    return transcript


def result_of(frame):
    assert frame is not None, "no frame"
    assert frame.get("ok") is True, f"expected ok frame, got {frame}"
    return frame["result"]


def main():
    contract = json.loads(CONTRACT_PATH.read_text(encoding="utf-8"))
    frozen = contract.pop("freeze_sha256")
    digest = hashlib.sha256(canonical(contract).encode("utf-8")).hexdigest()
    if not gate("contract.freeze", digest == frozen, digest):
        return finish(1)
    contract_ops = sorted(o["name"] for o in contract["ops"])

    # endpoint: the live editor publishes it when the plugin starts
    deadline = time.time() + 150
    while not ENDPOINT_PATH.exists():
        if time.time() > deadline:
            gate("endpoint.appears", False, "no endpoint file after 150s")
            return finish(1)
        time.sleep(1)
    endpoint = json.loads(ENDPOINT_PATH.read_text(encoding="utf-8"))
    gate("endpoint.appears", True, f"127.0.0.1:{endpoint['port']}")
    gate(
        "endpoint.contract",
        endpoint.get("freeze_sha256") == frozen and endpoint.get("contract") == "estate-editor-session",
    )

    # --- refusal gates ------------------------------------------------
    resp, closed = expect_refusal(
        endpoint, {"v": 1, "id": 1, "op": "godot.scenes.list", "args": {}}, "unauthenticated"
    )
    gate(
        "refuse.noauth",
        resp is not None
        and resp.get("ok") is False
        and resp.get("error", {}).get("code") == "unauthenticated"
        and closed,
        f"resp={resp} closed={closed}",
    )
    resp, closed = expect_refusal(
        endpoint,
        {"v": 1, "id": 1, "op": "session.auth", "args": {"token": "wrong-token"}},
        "auth_failed",
    )
    gate(
        "refuse.wrongtoken",
        resp is not None
        and resp.get("ok") is False
        and resp.get("error", {}).get("code") == "auth_failed"
        and closed,
        f"resp={resp} closed={closed}",
    )

    # --- ground truth ---------------------------------------------------
    disk_settings = parse_project_godot(PROJECT / "project.godot")
    main_nodes, _ = parse_tscn(PROJECT / "main.tscn")
    _, planted_res_props = parse_tscn(PROJECT / "data" / "planted_resource.tres")
    _, material_props = parse_tscn(PROJECT / "data" / "planted_material.tres")
    disk_scenes = disk_files(["tscn"])
    disk_resources = disk_files(["tres", "res"])

    # --- battery run 1 --------------------------------------------------
    t1 = run_battery(endpoint)

    describe = result_of(t1["describe"])
    described_ops = sorted(o["name"] for o in describe["ops"])
    gate(
        "describe.surface",
        described_ops == contract_ops
        and describe.get("freeze_sha256") == frozen
        and describe.get("read_only") is True
        and describe.get("surface") == "godot-editor",
        f"ops={len(described_ops)}",
    )

    mut_ok = True
    for mop in MUTATION_OPS:
        f = t1["mutation:" + mop]
        if not (f and f.get("ok") is False and f.get("error", {}).get("code") == "unknown_op"):
            mut_ok = False
    gate(
        "mutation.construction",
        mut_ok and not any(m in described_ops for m in MUTATION_OPS),
        "all mutation ops unknown_op; none enumerated",
    )

    scenes = result_of(t1["scenes.list"])["scenes"]
    gate("scenes.list", scenes == disk_scenes, f"{scenes}")

    current = result_of(t1["scene.current"])
    gate(
        "scene.current",
        current.get("path") == "res://main.tscn" and current.get("root") == "PlantedRoot",
        f"{current}",
    )

    # tree comparison
    def flatten(tree_node, acc):
        acc[tree_node["path"]] = (tree_node["name"], tree_node["type"])
        for c in tree_node["children"]:
            flatten(c, acc)
        return acc

    live_flat = flatten(result_of(t1["nodes.tree"])["root"], {})
    disk_flat = {p: (n["name"], n["type"]) for p, n in main_nodes.items()}
    gate("nodes.tree", live_flat == disk_flat, f"live={sorted(live_flat)} disk={sorted(disk_flat)}")

    # planted node properties
    for node_path, gname in [
        (".", "node.properties.root"),
        ("PlantedSprite", "node.properties.sprite"),
        ("PlantedLabel", "node.properties.label"),
        ("PlantedTimer", "node.properties.timer"),
    ]:
        props = result_of(t1["node.properties:" + node_path])["properties"]
        disk_props = main_nodes[node_path]["props"]
        bad = {k: (props.get(k), v) for k, v in disk_props.items() if not values_equal(props.get(k), v)}
        gate(gname, not bad, f"checked={sorted(disk_props)} bad={bad}")

    # liveness: live objects carry properties the .tscn never stored
    timer_props = result_of(t1["node.properties:PlantedTimer"])["properties"]
    gate(
        "liveness.superset",
        set(timer_props) > set(main_nodes["PlantedTimer"]["props"]),
        f"live-only keys sample={sorted(set(timer_props) - set(main_nodes['PlantedTimer']['props']))[:5]}",
    )

    resources = result_of(t1["resources.list"])["resources"]
    live_res = sorted((r["path"], r["class"], r["script"]) for r in resources)
    gate(
        "resources.list",
        [r[0] for r in live_res] == disk_resources
        and ("res://data/planted_material.tres", "StandardMaterial3D", None) in live_res
        and ("res://data/planted_resource.tres", "Resource", "res://planted_resource.gd") in live_res,
        f"{live_res}",
    )

    for rp, disk_props, gname in [
        ("res://data/planted_resource.tres", planted_res_props, "resource.properties.scripted"),
        ("res://data/planted_material.tres", material_props, "resource.properties.material"),
    ]:
        props = result_of(t1["resource.properties:" + rp])["properties"]
        bad = {k: (props.get(k), v) for k, v in disk_props.items() if not values_equal(props.get(k), v)}
        gate(gname, not bad, f"checked={sorted(disk_props)} bad={bad}")

    settings = result_of(t1["project.settings.keys"])["settings"]
    bad = {k: (settings.get(k), disk_settings.get(k)) for k in SETTING_KEYS if not values_equal(settings.get(k), disk_settings.get(k))}
    gate("project.settings", not bad, f"bad={bad}")
    prefix_settings = result_of(t1["project.settings.prefix"])["settings"]
    gate(
        "project.settings.prefix",
        sorted(prefix_settings) == ["ardor_t1/planted/setting_code", "ardor_t1/planted/tick_target"],
        f"{sorted(prefix_settings)}",
    )

    # --- twin session ---------------------------------------------------
    t2 = run_battery(endpoint)
    canon1 = canonical(t1)
    canon2 = canonical(t2)
    gate(
        "twin.sessions",
        canon1 == canon2,
        f"sha256={hashlib.sha256(canon1.encode()).hexdigest()[:16]} bytes={len(canon1)}",
    )

    EVIDENCE.mkdir(exist_ok=True)
    (EVIDENCE / "battery-transcript.json").write_text(
        json.dumps({"run1": t1, "run2": t2}, indent=2, sort_keys=True) + "\n", encoding="utf-8"
    )
    failed = [n for n, ok in GATES if not ok]
    print(f"\n{len(GATES) - len(failed)}/{len(GATES)} gates passed" + (f"; FAILED: {failed}" if failed else ""))
    return finish(1 if failed else 0)


def finish(code):
    return code


if __name__ == "__main__":
    sys.exit(main())
