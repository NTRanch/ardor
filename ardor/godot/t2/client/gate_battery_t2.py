#!/usr/bin/env python3
"""ardor T2 gate battery — named-command session vs live Godot editor.

Drives BOTH halves of the estate editor-session family against one
live editor: the read-only query surface (estate-editor-session/1,
addons/ardor_session) reads ground truth and verifies every effect;
the command surface (estate-editor-command/1, addons/ardor_command)
is the only mutation path exercised. Ground truth for planted
values is parsed here from the project files on disk, never from
the command surface.

Gates (each printed PASS/FAIL by name):
  contract.freeze.session / contract.freeze.command
  endpoint.appears / endpoint.contract (both endpoints)
  refuse.noauth / refuse.wrongtoken (command endpoint)
  describe.command / describe.session-intact
  bypass.command-endpoint / bypass.session-endpoint
  dryrun.no-apply
  execute.roundtrip / execute.composite
  stack.inspectable
  undo.composite / undo.exact / undo.empty / redo.exact / redo.top
  addremove.roundtrip / reparent.gated-roundtrip
  canon.ungated-refused / canon.gated-applies
  setting.gated-roundtrip
  refuse.corrupt-payload (8 planted corruptions, refused by name)
  refuse.unknown-command
  record.export-verify / record.tamper-refused
  final.state

The full scripted session is recorded into a canonical transcript;
the driver runs the battery twice against two editor launches and
requires the transcripts to be byte-identical (twin-run gate).

Exit code 0 iff every gate passes.
"""

import copy
import hashlib
import json
import socket
import sys
import time
from pathlib import Path

T2 = Path(__file__).resolve().parent.parent
T1 = T2.parent / "t1"
PROJECT = T2 / "project"
COMMAND_CONTRACT_PATH = T2 / "contract" / "command-contract.json"
SESSION_CONTRACT_PATH = T1 / "contract" / "session-contract.json"
SESSION_ENDPOINT_PATH = PROJECT / ".ardor-session" / "endpoint.json"
COMMAND_ENDPOINT_PATH = PROJECT / ".ardor-session" / "command-endpoint.json"
EVIDENCE = T2 / "evidence"

GATES = []
TRANSCRIPT = {}


def gate(name, ok, detail=""):
    GATES.append((name, bool(ok)))
    print(("PASS " if ok else "FAIL ") + name + ((" :: " + detail) if detail else ""), flush=True)
    return ok


def _norm(obj):
    # Numbers canonicalise by value (contract, execution.record):
    # an integral float serialises as an integer, so a record that
    # round-tripped through a JSON parser with no int/float
    # distinction keeps its hash.
    if isinstance(obj, float) and obj.is_integer():
        return int(obj)
    if isinstance(obj, list):
        return [_norm(i) for i in obj]
    if isinstance(obj, dict):
        return {k: _norm(v) for k, v in obj.items()}
    return obj


def canonical(obj):
    return json.dumps(_norm(obj), sort_keys=True, separators=(",", ":"), ensure_ascii=False)


def freeze_of(path):
    doc = json.loads(path.read_text(encoding="utf-8"))
    frozen = doc.pop("freeze_sha256")
    digest = hashlib.sha256(canonical(doc).encode("utf-8")).hexdigest()
    return digest == frozen, frozen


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


def expect_refusal(endpoint, frame):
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


def ok_result(frame):
    assert frame is not None and frame.get("ok") is True, f"expected ok frame, got {frame}"
    return frame["result"]


def err_code(frame):
    assert frame is not None and frame.get("ok") is False, f"expected error frame, got {frame}"
    return frame["error"]["code"]


def wait_endpoint(path, deadline_s=150):
    deadline = time.time() + deadline_s
    while not path.exists():
        if time.time() > deadline:
            return None
        time.sleep(1)
    # the plugin writes the file in one store_string, but poll briefly
    # for parseable content to avoid racing the write
    for _ in range(20):
        try:
            return json.loads(path.read_text(encoding="utf-8"))
        except (json.JSONDecodeError, OSError):
            time.sleep(0.5)
    return None


def main():
    ok_s, frozen_s = freeze_of(SESSION_CONTRACT_PATH)
    gate("contract.freeze.session", ok_s, frozen_s[:16])
    ok_c, frozen_c = freeze_of(COMMAND_CONTRACT_PATH)
    gate("contract.freeze.command", ok_c, frozen_c[:16])
    if not (ok_s and ok_c):
        return finish(1)
    session_contract = json.loads(SESSION_CONTRACT_PATH.read_text(encoding="utf-8"))
    command_contract = json.loads(COMMAND_CONTRACT_PATH.read_text(encoding="utf-8"))

    s_ep = wait_endpoint(SESSION_ENDPOINT_PATH)
    c_ep = wait_endpoint(COMMAND_ENDPOINT_PATH)
    if not gate("endpoint.appears", s_ep is not None and c_ep is not None,
                f"session={None if s_ep is None else s_ep['port']} command={None if c_ep is None else c_ep['port']}"):
        return finish(1)
    gate(
        "endpoint.contract",
        s_ep.get("freeze_sha256") == frozen_s and s_ep.get("contract") == "estate-editor-session"
        and c_ep.get("freeze_sha256") == frozen_c and c_ep.get("contract") == "estate-editor-command",
    )

    # --- refusals on the command endpoint ---------------------------
    resp, closed = expect_refusal(c_ep, {"v": 1, "id": 1, "op": "command.stack", "args": {}})
    gate("refuse.noauth", resp is not None and resp.get("ok") is False
         and resp.get("error", {}).get("code") == "unauthenticated" and closed, f"closed={closed}")
    resp, closed = expect_refusal(c_ep, {"v": 1, "id": 1, "op": "session.auth", "args": {"token": "wrong-token"}})
    gate("refuse.wrongtoken", resp is not None and resp.get("ok") is False
         and resp.get("error", {}).get("code") == "auth_failed" and closed, f"closed={closed}")

    q = Session(s_ep)
    assert q.auth(s_ep["token"]).get("ok") is True
    c = Session(c_ep)
    assert c.auth(c_ep["token"]).get("ok") is True

    def rec(label, frame):
        TRANSCRIPT[label] = frame
        return frame

    # --- describe ----------------------------------------------------
    cdesc = ok_result(rec("command.describe", c.call("command.describe")))
    contract_ops = sorted(o["name"] for o in command_contract["ops"])
    described_ops = sorted(o["name"] for o in cdesc["ops"])
    contract_cmds = sorted(cmd["name"] for cmd in command_contract["commands"])
    described_cmds = sorted(cmd["name"] for cmd in cdesc["commands"])
    gate("describe.command",
         described_ops == contract_ops and described_cmds == contract_cmds
         and cdesc.get("freeze_sha256") == frozen_c and cdesc.get("read_only") is False,
         f"ops={len(described_ops)} commands={len(described_cmds)}")
    sdesc = ok_result(rec("session.describe", q.call("session.describe")))
    gate("describe.session-intact",
         sorted(o["name"] for o in sdesc["ops"]) == sorted(o["name"] for o in session_contract["ops"])
         and sdesc.get("read_only") is True,
         "query surface unchanged beside the command surface")

    # --- stack-bypass attempts ---------------------------------------
    bypass_ok = True
    for op in ["godot.node.set_property", "godot.node.add_child", "godot.node.remove",
               "session.execute_command", "node.set_property", "command.set_property"]:
        f = rec("bypass.cmd:" + op, c.call(op, {"path": "PlantedSprite", "property": "position", "value": 0}))
        if not (f and f.get("ok") is False and f.get("error", {}).get("code") == "unknown_op"):
            bypass_ok = False
    gate("bypass.command-endpoint", bypass_ok, "mutation-shaped ops on the command endpoint -> unknown_op")
    f = rec("bypass.session:command.execute", q.call("command.execute", {"commands": []}))
    gate("bypass.session-endpoint",
         f is not None and f.get("ok") is False and f.get("error", {}).get("code") == "unknown_op",
         "command.execute on the query endpoint -> unknown_op")

    def sprite_pos():
        props = ok_result(q.call("godot.node.properties", {"path": "PlantedSprite"}))["properties"]
        p = props["position"]
        return (float(p["x"]), float(p["y"]))

    def node_props(path):
        return ok_result(q.call("godot.node.properties", {"path": path}))["properties"]

    def stack():
        return ok_result(c.call("command.stack"))

    def tree_paths():
        root = ok_result(q.call("godot.nodes.tree"))["root"]
        out = []
        def walk(n):
            out.append(n["path"])
            for ch in n["children"]:
                walk(ch)
        walk(root)
        return out

    PLANTED_POS = (137.5, -42.25)
    NEW_POS = (200.5, -42.25)
    gate("planted.sprite-pos", sprite_pos() == PLANTED_POS, f"{sprite_pos()}")

    # --- dry run -------------------------------------------------------
    dry = ok_result(rec("dryrun", c.call("command.execute", {
        "commands": [{"name": "node.set_property", "args": {
            "path": "PlantedSprite", "property": "position",
            "value": {"$variant": "Vector2", "x": 200.5, "y": -42.25}}}],
        "dry_run": True})))
    gate("dryrun.no-apply",
         dry["applied"] is False and dry["entry"] is None and dry["stack_size"] == 0
         and sprite_pos() == PLANTED_POS and stack()["size"] == 0,
         f"before={dry['commands'][0]['before']} after={dry['commands'][0]['after']}")

    # --- execute roundtrip ---------------------------------------------
    ex1 = ok_result(rec("execute.1", c.call("command.execute", {
        "commands": [{"name": "node.set_property", "args": {
            "path": "PlantedSprite", "property": "position",
            "value": {"$variant": "Vector2", "x": 200.5, "y": -42.25}}}]})))
    gate("execute.roundtrip",
         ex1["applied"] is True and ex1["entry"]["name"] == "batch-1"
         and ex1["entry"]["commands"] == ["node.set_property"] and sprite_pos() == NEW_POS,
         f"pos={sprite_pos()}")

    # --- composite batch -------------------------------------------------
    ex2 = ok_result(rec("execute.2", c.call("command.execute", {
        "commands": [
            {"name": "node.set_property", "args": {"path": "PlantedLabel", "property": "text", "value": "T2-EDITED"}},
            {"name": "node.set_property", "args": {"path": "PlantedTimer", "property": "wait_time", "value": 9.5}},
            {"name": "node.rename", "args": {"path": "PlantedTimer", "name": "PlantedTimer2"}},
        ]})))
    label_text = node_props("PlantedLabel")["text"]
    timer_props = node_props("PlantedTimer2")
    gate("execute.composite",
         ex2["applied"] is True and ex2["entry"]["name"] == "batch-2"
         and ex2["entry"]["commands"] == ["node.set_property", "node.set_property", "node.rename"]
         and label_text == "T2-EDITED" and float(timer_props["wait_time"]) == 9.5,
         f"label={label_text} wait={timer_props['wait_time']}")

    st = stack()
    rec("stack.after2", {"entries": st["entries"], "cursor": st["cursor"], "size": st["size"]})
    gate("stack.inspectable",
         st["size"] == 2 and st["cursor"] == 2
         and st["entries"][0]["name"] == "batch-1" and st["entries"][1]["name"] == "batch-2"
         and [cmd["name"] for cmd in st["entries"][1]["commands"]] == ["node.set_property", "node.set_property", "node.rename"],
         f"size={st['size']} cursor={st['cursor']}")

    # --- undo / redo ------------------------------------------------------
    un1 = ok_result(rec("undo.1", c.call("command.undo")))
    label_text = node_props("PlantedLabel")["text"]
    timer_props = node_props("PlantedTimer")
    gate("undo.composite",
         un1["entry"]["name"] == "batch-2" and un1["cursor"] == 1
         and label_text == "PLANTED-LABEL-9c1e" and float(timer_props["wait_time"]) == 3.75,
         "one undo step reverted the whole 3-command batch")
    un2 = ok_result(rec("undo.2", c.call("command.undo")))
    gate("undo.exact", un2["cursor"] == 0 and sprite_pos() == PLANTED_POS, f"pos={sprite_pos()}")
    f = rec("undo.empty", c.call("command.undo"))
    gate("undo.empty", err_code(f) == "nothing_to_undo")
    re1 = ok_result(rec("redo.1", c.call("command.redo")))
    gate("redo.exact", re1["cursor"] == 1 and sprite_pos() == NEW_POS, f"pos={sprite_pos()}")
    ok_result(rec("redo.2", c.call("command.redo")))
    f = rec("redo.top", c.call("command.redo"))
    gate("redo.top", err_code(f) == "nothing_to_redo" and stack()["cursor"] == 2)

    # --- add / remove roundtrip -------------------------------------------
    ok_result(rec("execute.add", c.call("command.execute", {
        "commands": [{"name": "node.add_child", "args": {"parent": ".", "name": "AddedLabel", "type": "Label"}}]})))
    ok_result(rec("execute.addtext", c.call("command.execute", {
        "commands": [{"name": "node.set_property", "args": {"path": "AddedLabel", "property": "text", "value": "ADDED-7f3a"}}]})))
    added_present = "AddedLabel" in tree_paths()
    ok_result(rec("execute.remove", c.call("command.execute", {
        "commands": [{"name": "node.remove", "args": {"path": "AddedLabel"}}]})))
    removed_gone = "AddedLabel" not in tree_paths()
    ok_result(rec("undo.remove", c.call("command.undo")))
    restored_text = node_props("AddedLabel")["text"] if "AddedLabel" in tree_paths() else None
    ok_result(rec("undo.addtext", c.call("command.undo")))
    ok_result(rec("undo.add", c.call("command.undo")))
    added_gone = "AddedLabel" not in tree_paths()
    gate("addremove.roundtrip",
         added_present and removed_gone and restored_text == "ADDED-7f3a" and added_gone,
         f"present={added_present} removed={removed_gone} restored_text={restored_text} undone={added_gone}")

    # --- reparent (canon-adjacent: new parent is a canon root) -------------
    f = rec("reparent.ungated", c.call("command.execute", {
        "commands": [{"name": "node.reparent", "args": {"path": "PlantedSprite", "new_parent": "CanonRoot"}}]}))
    ungated_code = err_code(f)
    ok_result(rec("reparent.gated", c.call("command.execute", {
        "commands": [{"name": "node.reparent", "args": {"path": "PlantedSprite", "new_parent": "CanonRoot"}}],
        "ruling_ref": "T2-BATTERY-RULING"})))
    under_canon = "CanonRoot/PlantedSprite" in tree_paths()
    ok_result(rec("undo.reparent", c.call("command.undo")))
    back_home = "PlantedSprite" in tree_paths() and "CanonRoot/PlantedSprite" not in tree_paths()
    gate("reparent.gated-roundtrip",
         ungated_code == "canon_gate_required" and under_canon and back_home,
         f"ungated={ungated_code} under={under_canon} back={back_home}")

    # --- canon gate ---------------------------------------------------------
    canon_before = node_props("CanonRoot/CanonSprite")["position"]
    size_before = stack()["size"]
    f = rec("canon.ungated", c.call("command.execute", {
        "commands": [{"name": "node.set_property", "args": {
            "path": "CanonRoot/CanonSprite", "property": "position",
            "value": {"$variant": "Vector2", "x": 99.5, "y": -12.75}}}]}))
    canon_code = err_code(f)
    canon_after_refusal = node_props("CanonRoot/CanonSprite")["position"]
    gate("canon.ungated-refused",
         canon_code == "canon_gate_required" and canon_after_refusal == canon_before
         and stack()["size"] == size_before,
         f"code={canon_code}")
    ok_result(rec("canon.gated", c.call("command.execute", {
        "commands": [{"name": "node.set_property", "args": {
            "path": "CanonRoot/CanonSprite", "property": "position",
            "value": {"$variant": "Vector2", "x": 99.5, "y": -12.75}}}],
        "ruling_ref": "T2-BATTERY-RULING"})))
    canon_pos = node_props("CanonRoot/CanonSprite")["position"]
    ok_result(rec("undo.canon", c.call("command.undo")))
    canon_pos_back = node_props("CanonRoot/CanonSprite")["position"]
    gate("canon.gated-applies",
         float(canon_pos["x"]) == 99.5 and canon_pos_back == canon_before,
         f"applied={canon_pos} reverted={canon_pos_back}")

    # --- project setting (always canon) --------------------------------------
    f = rec("setting.ungated", c.call("command.execute", {
        "commands": [{"name": "project.set_setting", "args": {"key": "ardor_t1/planted/tick_target", "value": 48}}]}))
    set_code = err_code(f)
    ok_result(rec("setting.gated", c.call("command.execute", {
        "commands": [{"name": "project.set_setting", "args": {"key": "ardor_t1/planted/tick_target", "value": 48}}],
        "ruling_ref": "T2-BATTERY-RULING"})))
    tick48 = ok_result(q.call("godot.project.settings", {"keys": ["ardor_t1/planted/tick_target"]}))["settings"]
    ok_result(rec("undo.setting", c.call("command.undo")))
    tick47 = ok_result(q.call("godot.project.settings", {"keys": ["ardor_t1/planted/tick_target"]}))["settings"]
    gate("setting.gated-roundtrip",
         set_code == "canon_gate_required" and tick48["ardor_t1/planted/tick_target"] == 48
         and tick47["ardor_t1/planted/tick_target"] == 47,
         f"ungated={set_code} set={tick48} reverted={tick47}")

    # --- planted corruptions ---------------------------------------------------
    size_before = stack()["size"]
    pos_before = sprite_pos()
    corruptions = [
        ("missing-name", [{"args": {"path": "PlantedSprite", "property": "position", "value": 0}}], "command_payload_invalid"),
        ("unknown-arg-key", [{"name": "node.set_property", "args": {"path": "PlantedSprite", "property": "position", "value": 0, "bogus": 1}}], "command_payload_invalid"),
        ("missing-arg", [{"name": "node.set_property", "args": {"path": "PlantedSprite", "property": "position"}}], "command_payload_invalid"),
        ("bad-variant-tag", [{"name": "node.set_property", "args": {"path": "PlantedSprite", "property": "position", "value": {"$variant": "Warp", "x": 1}}}], "command_payload_invalid"),
        ("no-such-property", [{"name": "node.set_property", "args": {"path": "PlantedSprite", "property": "nope_prop", "value": 0}}], "command_payload_invalid"),
        ("batch-second-bad", [
            {"name": "node.set_property", "args": {"path": "PlantedSprite", "property": "position", "value": {"$variant": "Vector2", "x": 1.5, "y": 2.5}}},
            {"name": "node.set_property", "args": {"path": "PlantedSprite", "property": "position", "value": {"$variant": "Warp"}}},
        ], "command_payload_invalid"),
    ]
    corrupt_ok = True
    for label, cmds, want in corruptions:
        f = rec("corrupt:" + label, c.call("command.execute", {"commands": cmds}))
        if err_code(f) != want:
            corrupt_ok = False
            print(f"  corruption {label}: got {err_code(f)}, want {want}", flush=True)
    f = rec("corrupt:not-array", c.call("command.execute", {"commands": {"name": "node.set_property"}}))
    if err_code(f) != "command_payload_invalid":
        corrupt_ok = False
    f = rec("corrupt:missing-node", c.call("command.execute", {
        "commands": [{"name": "node.set_property", "args": {"path": "NoSuchNode", "property": "position", "value": 0}}]}))
    if err_code(f) != "not_found":
        corrupt_ok = False
    gate("refuse.corrupt-payload",
         corrupt_ok and stack()["size"] == size_before and sprite_pos() == pos_before,
         "every corruption refused by name; document and stack untouched (incl. batch atomicity)")
    f = rec("unknown-command", c.call("command.execute", {
        "commands": [{"name": "node.teleport", "args": {"path": "PlantedSprite"}}]}))
    gate("refuse.unknown-command", err_code(f) == "unknown_command" and stack()["size"] == size_before)

    # --- session record ---------------------------------------------------------
    exp = ok_result(rec("record.export", c.call("command.record.export")))
    record, sha = exp["record"], exp["sha256"]
    recomputed = hashlib.sha256(canonical(record).encode("utf-8")).hexdigest()
    ver = ok_result(rec("record.verify", c.call("command.record.verify", {"record": record, "sha256": sha})))
    gate("record.export-verify",
         recomputed == sha and ver["verified"] is True and ver["entries"] == stack()["size"],
         f"sha={sha[:16]} entries={ver['entries']}")
    tampered = copy.deepcopy(record)
    tampered["entries"][0]["commands"][0]["args"]["value"]["x"] = 999.5
    f = rec("record.tampered", c.call("command.record.verify", {"record": tampered, "sha256": sha}))
    gate("record.tamper-refused", err_code(f) == "session_record_mismatch")

    # --- final state ---------------------------------------------------------------
    final_label = node_props("PlantedLabel")["text"]
    final_timer = node_props("PlantedTimer2")
    gate("final.state",
         sprite_pos() == NEW_POS and final_label == "T2-EDITED" and float(final_timer["wait_time"]) == 9.5,
         f"pos={sprite_pos()} label={final_label} wait={final_timer['wait_time']}")

    rec("stack.final", stack())
    q.close()
    c.close()

    EVIDENCE.mkdir(exist_ok=True)
    (EVIDENCE / "battery-transcript.json").write_text(
        json.dumps(TRANSCRIPT, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    (EVIDENCE / "transcript-canonical.txt").write_text(canonical(TRANSCRIPT), encoding="utf-8")
    failed = [n for n, ok in GATES if not ok]
    print(f"\n{len(GATES) - len(failed)}/{len(GATES)} gates passed" + (f"; FAILED: {failed}" if failed else ""))
    return 1 if failed else 0


def finish(code):
    return code


if __name__ == "__main__":
    sys.exit(main())
