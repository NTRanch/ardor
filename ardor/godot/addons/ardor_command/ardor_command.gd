@tool
extends EditorPlugin
## ardor_command — estate editor-command surface, Godot binding, T2.
##
## Implements the frozen contract `estate-editor-command/1`
## (freeze_sha256 in CONTRACT_FREEZE_SHA256 below; the contract file
## lives beside this addon at ardor/contracts/estate-editor-command-1.json
## and in the fixture at godot/t2/contract/command-contract.json).
##
## This is the mutation half of the estate editor-session family.
## The query half (addons/ardor_session, estate-editor-session/1)
## stays read-only by construction; HERE, every mutation is a named
## command on the command stack, per the estate editor command-stack
## standard: commands are named, data-carrying (targets, before and
## after values as plain encoded data — never closures, never live
## references), deterministic, and undoable. A batch executes as ONE
## composite stack entry. There is no direct-mutation op: an unknown
## op name is refused `unknown_op`, and a malformed command payload
## is refused by name before anything is applied.
##
## Canon gate: a batch that touches canon (any project.set_setting
## command, or a node at/under a root listed in the project setting
## `ardor_command/canon_roots`) requires a non-empty ruling_ref to
## execute, or it is refused `canon_gate_required`. Dry runs are
## never gated and never mutate.
##
## Transport: TCP on 127.0.0.1 only, newline-delimited JSON, first
## frame session.auth with the per-session token published in
## res://.ardor-session/command-endpoint.json (mode 0600) — the same
## core as estate-editor-session/1.
##
## Hand surface: the "Ardor Commands" bottom-panel dock lists the
## stack, and its Execute / Undo / Redo controls call the SAME
## internal execute/undo/redo functions the session ops call. A
## human gesture and an agent batch are indistinguishable on the
## stack, which is the point of the standard.

const CONTRACT_NAME := "estate-editor-command"
const CONTRACT_VERSION := 1
const CONTRACT_FREEZE_SHA256 := "25cf8206d410bf5e3e4a322f05d1e22eb5d72a636fdfc1ce130d177f87802593"
const SURFACE_ID := "godot-editor"
const PORT_BASE := 49236
const PORT_SPAN := 64
const ENDPOINT_DIR := "res://.ardor-session"
const ENDPOINT_FILE := "res://.ardor-session/command-endpoint.json"
const CANON_ROOTS_SETTING := "ardor_command/canon_roots"

## The command vocabulary: name -> exact argument key set.
const VOCABULARY := {
	"node.set_property": ["path", "property", "value"],
	"node.add_child": ["parent", "name", "type"],
	"node.remove": ["path"],
	"node.rename": ["path", "name"],
	"node.reparent": ["path", "new_parent"],
	"project.set_setting": ["key", "value"],
}

var _server: TCPServer = null
var _port: int = 0
var _token: String = ""
var _peers: Array[StreamPeerTCP] = []
var _buffers: Dictionary = {}
var _authed: Dictionary = {}

## The command stack: entries are plain data dictionaries
## {index, name, ruling_ref, commands: [command records]}.
## _cursor counts applied entries; entries at/after it are the
## redo tail.
var _stack: Array = []
var _cursor: int = 0
var _batch_seq: int = 0

## Dock controls (hand surface).
var _dock: VBoxContainer = null
var _dock_list: ItemList = null
var _dock_path: LineEdit = null
var _dock_property: LineEdit = null
var _dock_value: LineEdit = null
var _dock_status: Label = null


func _enter_tree() -> void:
	_token = Crypto.new().generate_random_bytes(32).hex_encode()
	_server = TCPServer.new()
	var p := PORT_BASE
	while p < PORT_BASE + PORT_SPAN:
		if _server.listen(p, "127.0.0.1") == OK:
			_port = p
			break
		p += 1
	if _port == 0:
		push_error("ardor_command: no loopback port available in span")
		return
	_write_endpoint()
	_build_dock()
	set_process(true)
	print("ardor_command: listening on 127.0.0.1:", _port, " (contract ", CONTRACT_NAME, "/", CONTRACT_VERSION, ")")


func _exit_tree() -> void:
	set_process(false)
	if _dock != null:
		remove_control_from_bottom_panel(_dock)
		_dock.queue_free()
		_dock = null
	for peer in _peers:
		peer.disconnect_from_host()
	_peers.clear()
	_buffers.clear()
	_authed.clear()
	if _server != null:
		_server.stop()
		_server = null
	if FileAccess.file_exists(ENDPOINT_FILE):
		DirAccess.remove_absolute(ProjectSettings.globalize_path(ENDPOINT_FILE))


func _process(_delta: float) -> void:
	if _server == null:
		return
	while _server.is_connection_available():
		var peer := _server.take_connection()
		_peers.append(peer)
		_buffers[peer] = ""
		_authed[peer] = false
	for peer in _peers.duplicate():
		if peer.get_status() != StreamPeerTCP.STATUS_CONNECTED:
			_drop(peer)
			continue
		peer.poll()
		var avail: int = peer.get_available_bytes()
		if avail <= 0:
			continue
		var got: Array = peer.get_data(avail)
		if got[0] != OK:
			continue
		var text: String = (got[1] as PackedByteArray).get_string_from_utf8()
		var buf: String = String(_buffers.get(peer, "")) + text
		while _peers.has(peer):
			var idx := buf.find("\n")
			if idx < 0:
				break
			var line := buf.substr(0, idx).strip_edges()
			buf = buf.substr(idx + 1)
			if line.length() > 0:
				_handle_line(peer, line)
		if _peers.has(peer):
			_buffers[peer] = buf


func _drop(peer: StreamPeerTCP) -> void:
	_peers.erase(peer)
	_buffers.erase(peer)
	_authed.erase(peer)
	peer.disconnect_from_host()


func _write_endpoint() -> void:
	var abs_dir := ProjectSettings.globalize_path(ENDPOINT_DIR)
	DirAccess.make_dir_recursive_absolute(abs_dir)
	var info := {
		"host": "127.0.0.1",
		"port": _port,
		"token": _token,
		"contract": CONTRACT_NAME,
		"version": CONTRACT_VERSION,
		"freeze_sha256": CONTRACT_FREEZE_SHA256,
		"surface": SURFACE_ID,
		"project_path": ProjectSettings.globalize_path("res://"),
	}
	var f := FileAccess.open(ENDPOINT_FILE, FileAccess.WRITE)
	if f == null:
		push_error("ardor_command: cannot write endpoint file")
		return
	f.store_string(JSON.stringify(info))
	f.close()
	OS.execute("chmod", ["600", ProjectSettings.globalize_path(ENDPOINT_FILE)])


# ------------------------------------------------------------------
# Framing / auth / dispatch
# ------------------------------------------------------------------

func _handle_line(peer: StreamPeerTCP, line: String) -> void:
	var parsed: Variant = JSON.parse_string(line)
	if typeof(parsed) != TYPE_DICTIONARY:
		_send(peer, _error_frame(0, "bad_frame", "frame is not a JSON object"))
		return
	var req: Dictionary = parsed
	var id_val: Variant = req.get("id", 0)
	var op := String(req.get("op", ""))
	var args: Dictionary = {}
	if typeof(req.get("args", {})) == TYPE_DICTIONARY:
		args = req["args"]

	if not bool(_authed.get(peer, false)):
		if op == "session.auth":
			if String(args.get("token", "")) == _token:
				_authed[peer] = true
				_send(peer, _ok_frame(id_val, {"authenticated": true}))
			else:
				_send(peer, _error_frame(id_val, "auth_failed", "token rejected"))
				_drop(peer)
			return
		_send(peer, _error_frame(id_val, "unauthenticated", "first frame must be session.auth"))
		_drop(peer)
		return

	var outcome: Dictionary = _dispatch(op, args)
	if bool(outcome.get("ok", false)):
		_send(peer, _ok_frame(id_val, outcome["result"]))
	else:
		var err: Dictionary = outcome["error"]
		_send(peer, _error_frame(id_val, String(err["code"]), String(err["message"])))


## THE ENTIRE SURFACE. Every op this binding implements is a branch
## below; anything else falls to `unknown_op`. Note what is absent:
## there is no op that mutates the document except command.execute,
## and command.execute accepts only named commands from the
## vocabulary, as data.
func _dispatch(op: String, args: Dictionary) -> Dictionary:
	match op:
		"command.describe":
			return _ok(_describe())
		"command.execute":
			return _execute_batch_op(args)
		"command.undo":
			return _apply_undo()
		"command.redo":
			return _apply_redo()
		"command.stack":
			return _ok({"entries": _stack.duplicate(true), "cursor": _cursor, "size": _stack.size()})
		"command.record.export":
			return _record_export()
		"command.record.verify":
			return _record_verify(args)
		_:
			return _err("unknown_op", "no such operation: " + op)


func _describe() -> Dictionary:
	return {
		"contract": CONTRACT_NAME,
		"version": CONTRACT_VERSION,
		"freeze_sha256": CONTRACT_FREEZE_SHA256,
		"surface": SURFACE_ID,
		"engine": Engine.get_version_info()["string"],
		"read_only": false,
		"commands": [
			{"name": "node.set_property", "args": {"path": "string", "property": "string", "value": "encoded variant"}, "undo": "restores the captured before-value"},
			{"name": "node.add_child", "args": {"parent": "string", "name": "string", "type": "string"}, "undo": "removes the created node"},
			{"name": "node.remove", "args": {"path": "string"}, "undo": "rebuilds the captured subtree snapshot"},
			{"name": "node.rename", "args": {"path": "string", "name": "string"}, "undo": "restores the captured before-name"},
			{"name": "node.reparent", "args": {"path": "string", "new_parent": "string"}, "undo": "restores the captured parent and child index"},
			{"name": "project.set_setting", "args": {"key": "string", "value": "encoded variant"}, "undo": "restores the captured before-value"},
		],
		"ops": [
			{"name": "session.auth", "args": {"token": "string"}, "result": {"authenticated": "bool"}},
			{"name": "command.describe", "args": {}, "result": {"contract": "string", "version": "int", "freeze_sha256": "string", "surface": "string", "read_only": "bool", "commands": "array", "ops": "array"}},
			{"name": "command.execute", "args": {"commands": "array", "dry_run": "optional bool", "ruling_ref": "optional string"}, "result": {"applied": "bool", "entry": "object or null", "stack_size": "int", "cursor": "int"}},
			{"name": "command.undo", "args": {}, "result": {"entry": "object", "stack_size": "int", "cursor": "int"}},
			{"name": "command.redo", "args": {}, "result": {"entry": "object", "stack_size": "int", "cursor": "int"}},
			{"name": "command.stack", "args": {}, "result": {"entries": "array", "cursor": "int", "size": "int"}},
			{"name": "command.record.export", "args": {}, "result": {"record": "object", "sha256": "string"}},
			{"name": "command.record.verify", "args": {"record": "object", "sha256": "string"}, "result": {"verified": "bool", "entries": "int"}},
		],
	}


# ------------------------------------------------------------------
# Batch execution — the one mutation path
# ------------------------------------------------------------------

func _execute_batch_op(args: Dictionary) -> Dictionary:
	if not args.has("commands"):
		return _err("command_payload_invalid", "args.commands (array) is required")
	var commands: Variant = args["commands"]
	if typeof(commands) != TYPE_ARRAY:
		return _err("command_payload_invalid", "args.commands must be an array of command objects")
	var dry_run := false
	if args.has("dry_run"):
		if typeof(args["dry_run"]) != TYPE_BOOL:
			return _err("command_payload_invalid", "args.dry_run must be a bool")
		dry_run = bool(args["dry_run"])
	var ruling_ref := ""
	if args.has("ruling_ref"):
		if typeof(args["ruling_ref"]) != TYPE_STRING:
			return _err("command_payload_invalid", "args.ruling_ref must be a string")
		ruling_ref = String(args["ruling_ref"])
	return _execute_batch(commands, dry_run, ruling_ref)


## Shared by the session op and the editor dock: the dock's Execute
## button lands here too, so a hand gesture and an agent batch take
## literally the same path onto the stack.
func _execute_batch(commands: Array, dry_run: bool, ruling_ref: String) -> Dictionary:
	var root := _edited_root()
	if root == null:
		return _err("no_scene", "no scene is open in the editor")

	# Phase 1: validate everything before anything is applied.
	var prepared: Array = []
	for i in commands.size():
		var cmd: Variant = commands[i]
		var v := _validate_command(cmd, i, root)
		if not bool(v.get("ok", false)):
			return v
		prepared.append(v["prepared"])

	var canon_touching := false
	for p in prepared:
		if bool(p["canon"]):
			canon_touching = true
			break

	if canon_touching and not dry_run and ruling_ref == "":
		return _err("canon_gate_required", "batch touches canon (project setting or a canon root) and carries no ruling_ref")

	var report: Array = []
	for p in prepared:
		report.append({
			"name": p["name"],
			"target": p["target"],
			"before": p["before_report"],
			"after": p["after_report"],
		})

	if dry_run:
		return _ok({
			"applied": false,
			"dry_run": true,
			"canon_touching": canon_touching,
			"gate_required": canon_touching,
			"commands": report,
			"entry": null,
			"stack_size": _stack.size(),
			"cursor": _cursor,
		})

	if prepared.is_empty():
		return _ok({
			"applied": false,
			"dry_run": false,
			"canon_touching": false,
			"gate_required": false,
			"commands": report,
			"entry": null,
			"stack_size": _stack.size(),
			"cursor": _cursor,
		})

	# Phase 2: apply in order, capturing the stack record per command.
	var records: Array = []
	for p in prepared:
		var rec := _apply_prepared(p, root)
		if rec.has("error"):
			# Roll back what this batch already applied, in reverse.
			for j in range(records.size() - 1, -1, -1):
				_apply_inverse(records[j], root)
			var e: Dictionary = rec["error"]
			return _err(String(e["code"]), String(e["message"]))
		records.append(rec)

	# A new batch truncates the redo tail, then becomes one entry.
	while _stack.size() > _cursor:
		_stack.pop_back()
	_batch_seq += 1
	var entry := {
		"index": _stack.size(),
		"name": "batch-%d" % _batch_seq,
		"ruling_ref": ruling_ref,
		"commands": records,
	}
	_stack.append(entry)
	_cursor = _stack.size()
	_refresh_dock()
	return _ok({
		"applied": true,
		"dry_run": false,
		"canon_touching": canon_touching,
		"gate_required": canon_touching,
		"commands": report,
		"entry": {"index": entry["index"], "name": entry["name"], "commands": _record_names(records)},
		"stack_size": _stack.size(),
		"cursor": _cursor,
	})


func _record_names(records: Array) -> Array:
	var out: Array = []
	for r in records:
		out.append(String(r["name"]))
	return out


# ------------------------------------------------------------------
# Undo / redo
# ------------------------------------------------------------------

func _apply_undo() -> Dictionary:
	if _cursor <= 0:
		return _err("nothing_to_undo", "the command stack cursor is at the bottom")
	var root := _edited_root()
	if root == null:
		return _err("no_scene", "no scene is open in the editor")
	var entry: Dictionary = _stack[_cursor - 1]
	var records: Array = entry["commands"]
	for j in range(records.size() - 1, -1, -1):
		var bad := _apply_inverse(records[j], root)
		if not bad.is_empty():
			return bad
	_cursor -= 1
	_refresh_dock()
	return _ok({
		"entry": {"index": entry["index"], "name": entry["name"], "commands": _record_names(records)},
		"stack_size": _stack.size(),
		"cursor": _cursor,
	})


func _apply_redo() -> Dictionary:
	if _cursor >= _stack.size():
		return _err("nothing_to_redo", "the command stack cursor is at the top")
	var root := _edited_root()
	if root == null:
		return _err("no_scene", "no scene is open in the editor")
	var entry: Dictionary = _stack[_cursor]
	var records: Array = entry["commands"]
	for rec in records:
		var bad := _apply_forward(rec, root)
		if not bad.is_empty():
			return bad
	_cursor += 1
	_refresh_dock()
	return _ok({
		"entry": {"index": entry["index"], "name": entry["name"], "commands": _record_names(records)},
		"stack_size": _stack.size(),
		"cursor": _cursor,
	})


# ------------------------------------------------------------------
# Validation (phase 1)
# ------------------------------------------------------------------

## Returns {ok: true, prepared: {...}} or an error outcome.
## A prepared command carries everything phase 2 and the report
## need, resolved against the CURRENT document state.
func _validate_command(cmd: Variant, idx: int, root: Node) -> Dictionary:
	var where := "commands[%d]" % idx
	if typeof(cmd) != TYPE_DICTIONARY:
		return _err("command_payload_invalid", where + ": command must be an object {name, args}")
	var c: Dictionary = cmd
	if not c.has("name") or typeof(c["name"]) != TYPE_STRING:
		return _err("command_payload_invalid", where + ": command.name (string) is required")
	var name := String(c["name"])
	if not VOCABULARY.has(name):
		return _err("unknown_command", where + ": unknown command '" + name + "'")
	for key in c.keys():
		if key != "name" and key != "args":
			return _err("command_payload_invalid", where + " (" + name + "): unknown key '" + String(key) + "'")
	if not c.has("args") or typeof(c["args"]) != TYPE_DICTIONARY:
		return _err("command_payload_invalid", where + " (" + name + "): command.args (object) is required")
	var a: Dictionary = c["args"]
	var want: Array = VOCABULARY[name]
	for key in a.keys():
		if not (String(key) in want):
			return _err("command_payload_invalid", where + " (" + name + "): unknown argument '" + String(key) + "'")
	for key in want:
		if not a.has(key):
			return _err("command_payload_invalid", where + " (" + name + "): missing argument '" + String(key) + "'")

	match name:
		"node.set_property":
			return _validate_set_property(a, where, root)
		"node.add_child":
			return _validate_add_child(a, where, root)
		"node.remove":
			return _validate_remove(a, where, root)
		"node.rename":
			return _validate_rename(a, where, root)
		"node.reparent":
			return _validate_reparent(a, where, root)
		"project.set_setting":
			return _validate_set_setting(a, where)
	return _err("internal", "unreachable: " + name)


func _req_string(a: Dictionary, key: String, where: String, name: String) -> Dictionary:
	if typeof(a[key]) != TYPE_STRING or String(a[key]) == "":
		return _err("command_payload_invalid", where + " (" + name + "): argument '" + key + "' must be a non-empty string")
	return {"ok": true, "value": String(a[key])}


func _resolve(root: Node, path: String) -> Node:
	if path == "" or path == ".":
		return root
	return root.get_node_or_null(path)


func _path_of(root: Node, node: Node) -> String:
	var p := String(root.get_path_to(node))
	return "." if p == "" else p


func _validate_set_property(a: Dictionary, where: String, root: Node) -> Dictionary:
	for key in ["path", "property"]:
		var r := _req_string(a, key, where, "node.set_property")
		if not bool(r.get("ok", false)):
			return r
	var node := _resolve(root, String(a["path"]))
	if node == null:
		return _err("not_found", where + " (node.set_property): no node at path: " + String(a["path"]))
	var property := String(a["property"])
	var found := false
	for prop in node.get_property_list():
		if String(prop["name"]) == property:
			found = true
			break
	if not found:
		return _err("command_payload_invalid", where + " (node.set_property): node at " + String(a["path"]) + " has no property '" + property + "'")
	var dec := _decode_variant(a["value"])
	if not bool(dec.get("ok", false)):
		return _err("command_payload_invalid", where + " (node.set_property): undecodable value: " + String(dec.get("message", "")))
	return {"ok": true, "prepared": {
		"name": "node.set_property",
		"args": {"path": String(a["path"]), "property": property, "value": a["value"]},
		"node": node,
		"decoded": dec["value"],
		"target": String(a["path"]),
		"canon": _path_is_canon(String(a["path"])),
		"before_report": _encode_variant(node.get(property)),
		"after_report": a["value"],
	}}


func _validate_add_child(a: Dictionary, where: String, root: Node) -> Dictionary:
	for key in ["parent", "name", "type"]:
		var r := _req_string(a, key, where, "node.add_child")
		if not bool(r.get("ok", false)):
			return r
	var bad_name := _check_node_name(String(a["name"]), where, "node.add_child")
	if not bad_name.is_empty():
		return bad_name
	var parent := _resolve(root, String(a["parent"]))
	if parent == null:
		return _err("not_found", where + " (node.add_child): no node at parent path: " + String(a["parent"]))
	var type := String(a["type"])
	if not ClassDB.class_exists(type) or not ClassDB.is_parent_class(type, "Node") or not ClassDB.can_instantiate(type):
		return _err("command_payload_invalid", where + " (node.add_child): '" + type + "' is not an instantiable Node class")
	if parent.get_node_or_null(String(a["name"])) != null:
		return _err("command_payload_invalid", where + " (node.add_child): parent already has a child named '" + String(a["name"]) + "'")
	var parent_path := _path_of(root, parent)
	var eff := String(a["name"]) if parent_path == "." else parent_path + "/" + String(a["name"])
	return {"ok": true, "prepared": {
		"name": "node.add_child",
		"args": {"parent": String(a["parent"]), "name": String(a["name"]), "type": type},
		"node": parent,
		"target": eff,
		"canon": _path_is_canon(parent_path) or _path_is_canon(eff),
		"before_report": null,
		"after_report": {"path": eff},
	}}


func _validate_remove(a: Dictionary, where: String, root: Node) -> Dictionary:
	var r := _req_string(a, "path", where, "node.remove")
	if not bool(r.get("ok", false)):
		return r
	var path := String(a["path"])
	if path == "" or path == ".":
		return _err("command_payload_invalid", where + " (node.remove): the scene root cannot be removed")
	var node := _resolve(root, path)
	if node == null:
		return _err("not_found", where + " (node.remove): no node at path: " + path)
	return {"ok": true, "prepared": {
		"name": "node.remove",
		"args": {"path": path},
		"node": node,
		"target": path,
		"canon": _path_is_canon(path),
		"before_report": {"parent": _path_of(root, node.get_parent()), "index": node.get_index()},
		"after_report": null,
	}}


func _validate_rename(a: Dictionary, where: String, root: Node) -> Dictionary:
	for key in ["path", "name"]:
		var r := _req_string(a, key, where, "node.rename")
		if not bool(r.get("ok", false)):
			return r
	var bad_name := _check_node_name(String(a["name"]), where, "node.rename")
	if not bad_name.is_empty():
		return bad_name
	var node := _resolve(root, String(a["path"]))
	if node == null:
		return _err("not_found", where + " (node.rename): no node at path: " + String(a["path"]))
	var parent := node.get_parent()
	if parent != null:
		var sibling := parent.get_node_or_null(String(a["name"]))
		if sibling != null and sibling != node:
			return _err("command_payload_invalid", where + " (node.rename): a sibling named '" + String(a["name"]) + "' already exists")
	var parent_path := "." if parent == null else _path_of(root, parent)
	var eff := String(a["name"]) if parent_path == "." else parent_path + "/" + String(a["name"])
	return {"ok": true, "prepared": {
		"name": "node.rename",
		"args": {"path": String(a["path"]), "name": String(a["name"])},
		"node": node,
		"target": String(a["path"]),
		"canon": _path_is_canon(String(a["path"])),
		"before_report": String(node.name),
		"after_report": {"path": eff},
	}}


func _validate_reparent(a: Dictionary, where: String, root: Node) -> Dictionary:
	for key in ["path", "new_parent"]:
		var r := _req_string(a, key, where, "node.reparent")
		if not bool(r.get("ok", false)):
			return r
	var path := String(a["path"])
	if path == "" or path == ".":
		return _err("command_payload_invalid", where + " (node.reparent): the scene root cannot be reparented")
	var node := _resolve(root, path)
	if node == null:
		return _err("not_found", where + " (node.reparent): no node at path: " + path)
	var new_parent := _resolve(root, String(a["new_parent"]))
	if new_parent == null:
		return _err("not_found", where + " (node.reparent): no node at new_parent path: " + String(a["new_parent"]))
	var walk: Node = new_parent
	while walk != null:
		if walk == node:
			return _err("command_payload_invalid", where + " (node.reparent): new_parent is the node itself or one of its descendants")
		walk = walk.get_parent()
	if new_parent.get_node_or_null(String(node.name)) != null:
		return _err("command_payload_invalid", where + " (node.reparent): new_parent already has a child named '" + String(node.name) + "'")
	var np_path := _path_of(root, new_parent)
	var eff := String(node.name) if np_path == "." else np_path + "/" + String(node.name)
	return {"ok": true, "prepared": {
		"name": "node.reparent",
		"args": {"path": path, "new_parent": String(a["new_parent"])},
		"node": node,
		"target": path,
		"canon": _path_is_canon(path) or _path_is_canon(np_path),
		"before_report": {"parent": _path_of(root, node.get_parent()), "index": node.get_index()},
		"after_report": {"path": eff},
	}}


func _validate_set_setting(a: Dictionary, where: String) -> Dictionary:
	var r := _req_string(a, "key", where, "project.set_setting")
	if not bool(r.get("ok", false)):
		return r
	var dec := _decode_variant(a["value"])
	if not bool(dec.get("ok", false)):
		return _err("command_payload_invalid", where + " (project.set_setting): undecodable value: " + String(dec.get("message", "")))
	var key := String(a["key"])
	var present := ProjectSettings.has_setting(key)
	return {"ok": true, "prepared": {
		"name": "project.set_setting",
		"args": {"key": key, "value": a["value"]},
		"node": null,
		"decoded": dec["value"],
		"target": key,
		"canon": true,
		"before_report": _encode_variant(ProjectSettings.get_setting(key, null)) if present else null,
		"after_report": a["value"],
		"_setting_present": present,
	}}


func _check_node_name(n: String, where: String, cmd: String) -> Dictionary:
	if n == "" or n == "." or n == ".." or n.contains("/") or n.contains("\\") or n.contains("%") or n.contains(":") or n.contains("@"):
		return _err("command_payload_invalid", where + " (" + cmd + "): invalid node name '" + n + "'")
	return {}


func _path_is_canon(path: String) -> bool:
	var roots: Variant = ProjectSettings.get_setting(CANON_ROOTS_SETTING, [])
	if typeof(roots) != TYPE_ARRAY:
		return false
	for r in roots:
		var root_path := String(r)
		if root_path == "." or root_path == "":
			return true
		if path == root_path or path.begins_with(root_path + "/"):
			return true
	return false


# ------------------------------------------------------------------
# Apply / inverse / forward (phase 2, undo, redo)
# ------------------------------------------------------------------

## Applies one prepared command and returns its stack record, or
## {error: {...}} if application unexpectedly fails.
func _apply_prepared(p: Dictionary, root: Node) -> Dictionary:
	var name := String(p["name"])
	var a: Dictionary = p["args"]
	match name:
		"node.set_property":
			var node: Node = p["node"]
			node.set(String(a["property"]), p["decoded"])
			var back: Variant = node.get(String(a["property"]))
			if not _variants_equal(back, p["decoded"]):
				return {"error": {"code": "batch_failed", "message": "set_property read-back mismatch at " + String(a["path"]) + "." + String(a["property"])}}
			return {"name": name, "args": a, "before": _encode_variant(p["before_raw"]) if p.has("before_raw") else p["before_report"], "after": a["value"]}
		"node.add_child":
			var parent: Node = p["node"]
			var node := ClassDB.instantiate(String(a["type"])) as Node
			node.name = String(a["name"])
			parent.add_child(node)
			node.owner = root
			return {"name": name, "args": a, "before": null, "after": {"path": String(p["after_report"]["path"])}}
		"node.remove":
			var node: Node = p["node"]
			var snapshot := _snapshot(node)
			var parent := node.get_parent()
			var rec := {"name": name, "args": a, "before": {"parent": _path_of(root, parent), "index": node.get_index(), "snapshot": snapshot}, "after": null}
			parent.remove_child(node)
			node.free()
			return rec
		"node.rename":
			var node: Node = p["node"]
			var before := String(node.name)
			node.name = String(a["name"])
			var parent_path := _path_of(root, node.get_parent())
			var eff := String(a["name"]) if parent_path == "." else parent_path + "/" + String(a["name"])
			return {"name": name, "args": a, "before": before, "after": {"path": eff}}
		"node.reparent":
			var node: Node = p["node"]
			var before := {"parent": _path_of(root, node.get_parent()), "index": node.get_index()}
			var new_parent := _resolve(root, String(a["new_parent"]))
			node.reparent(new_parent, false)
			var np_path := _path_of(root, new_parent)
			var eff := String(node.name) if np_path == "." else np_path + "/" + String(node.name)
			return {"name": name, "args": a, "before": before, "after": {"path": eff}}
		"project.set_setting":
			ProjectSettings.set_setting(String(a["key"]), p["decoded"])
			return {"name": name, "args": a, "before": {"present": bool(p["_setting_present"]), "value": p["before_report"]}, "after": a["value"]}
	return {"error": {"code": "internal", "message": "unreachable apply: " + name}}


## Applies the inverse of one stack record. Returns {} on success
## or an error outcome Dictionary.
func _apply_inverse(rec: Dictionary, root: Node) -> Dictionary:
	var name := String(rec["name"])
	var a: Dictionary = rec["args"]
	match name:
		"node.set_property":
			var node := _resolve(root, String(a["path"]))
			if node == null:
				return _err("batch_failed", "undo: node gone at " + String(a["path"]))
			var dec := _decode_variant(rec["before"])
			node.set(String(a["property"]), dec["value"])
		"node.add_child":
			var node := _resolve(root, String(rec["after"]["path"]))
			if node == null:
				return _err("batch_failed", "undo: created node gone at " + String(rec["after"]["path"]))
			var parent := node.get_parent()
			parent.remove_child(node)
			node.free()
		"node.remove":
			var parent := _resolve(root, String(rec["before"]["parent"]))
			if parent == null:
				return _err("batch_failed", "undo: parent gone at " + String(rec["before"]["parent"]))
			var node := _rebuild(rec["before"]["snapshot"], root)
			parent.add_child(node)
			parent.move_child(node, int(rec["before"]["index"]))
		"node.rename":
			var node := _resolve(root, String(rec["after"]["path"]))
			if node == null:
				return _err("batch_failed", "undo: renamed node gone at " + String(rec["after"]["path"]))
			node.name = String(rec["before"])
		"node.reparent":
			var node := _resolve(root, String(rec["after"]["path"]))
			if node == null:
				return _err("batch_failed", "undo: reparented node gone at " + String(rec["after"]["path"]))
			var parent := _resolve(root, String(rec["before"]["parent"]))
			if parent == null:
				return _err("batch_failed", "undo: original parent gone at " + String(rec["before"]["parent"]))
			node.reparent(parent, false)
			parent.move_child(node, int(rec["before"]["index"]))
		"project.set_setting":
			var before: Dictionary = rec["before"]
			if bool(before["present"]):
				var dec := _decode_variant(before["value"])
				ProjectSettings.set_setting(String(a["key"]), dec["value"])
			else:
				ProjectSettings.clear(String(a["key"]))
		_:
			return _err("internal", "unreachable inverse: " + name)
	return {}


## Re-applies the forward effect of one stack record (redo).
func _apply_forward(rec: Dictionary, root: Node) -> Dictionary:
	var name := String(rec["name"])
	var a: Dictionary = rec["args"]
	match name:
		"node.set_property":
			var node := _resolve(root, String(a["path"]))
			if node == null:
				return _err("batch_failed", "redo: node gone at " + String(a["path"]))
			var dec := _decode_variant(a["value"])
			node.set(String(a["property"]), dec["value"])
		"node.add_child":
			var parent := _resolve(root, String(a["parent"]))
			if parent == null:
				return _err("batch_failed", "redo: parent gone at " + String(a["parent"]))
			var node := ClassDB.instantiate(String(a["type"])) as Node
			node.name = String(a["name"])
			parent.add_child(node)
			node.owner = root
		"node.remove":
			var node := _resolve(root, String(a["path"]))
			if node == null:
				return _err("batch_failed", "redo: node gone at " + String(a["path"]))
			var parent := node.get_parent()
			parent.remove_child(node)
			node.free()
		"node.rename":
			var node := _resolve(root, String(a["path"]))
			if node == null:
				return _err("batch_failed", "redo: node gone at " + String(a["path"]))
			node.name = String(a["name"])
		"node.reparent":
			var node := _resolve(root, String(a["path"]))
			if node == null:
				return _err("batch_failed", "redo: node gone at " + String(a["path"]))
			var new_parent := _resolve(root, String(a["new_parent"]))
			if new_parent == null:
				return _err("batch_failed", "redo: new parent gone at " + String(a["new_parent"]))
			node.reparent(new_parent, false)
		"project.set_setting":
			var dec := _decode_variant(a["value"])
			ProjectSettings.set_setting(String(a["key"]), dec["value"])
		_:
			return _err("internal", "unreachable forward: " + name)
	return {}


func _variants_equal(x: Variant, y: Variant) -> bool:
	if typeof(x) != typeof(y):
		# JSON round-trips can turn an int into a float and back;
		# numeric equality across int/float is the honest compare.
		if (typeof(x) == TYPE_INT or typeof(x) == TYPE_FLOAT) and (typeof(y) == TYPE_INT or typeof(y) == TYPE_FLOAT):
			return float(x) == float(y)
		return false
	return x == y


# ------------------------------------------------------------------
# Subtree snapshots (plain data, for node.remove undo)
# ------------------------------------------------------------------

func _snapshot(node: Node) -> Dictionary:
	var d := {
		"name": String(node.name),
		"type": node.get_class(),
		"properties": _stored_properties(node),
		"children": [],
	}
	for child in node.get_children():
		(d["children"] as Array).append(_snapshot(child))
	return d


func _rebuild(snap: Dictionary, root: Node) -> Node:
	var node := ClassDB.instantiate(String(snap["type"])) as Node
	node.name = String(snap["name"])
	var props: Dictionary = snap["properties"]
	var keys: Array = props.keys()
	keys.sort()
	for k in keys:
		var dec := _decode_variant(props[k])
		if bool(dec.get("ok", false)):
			node.set(String(k), dec["value"])
	for child_snap in snap["children"]:
		node.add_child(_rebuild(child_snap, root))
	node.owner = root
	for child in node.get_children():
		_set_owner_recursive(child, root)
	return node


func _set_owner_recursive(node: Node, root: Node) -> void:
	node.owner = root
	for child in node.get_children():
		_set_owner_recursive(child, root)


func _stored_properties(obj: Object) -> Dictionary:
	var out := {}
	var names: Array[String] = []
	for prop in obj.get_property_list():
		var usage := int(prop.get("usage", 0))
		if usage & PROPERTY_USAGE_STORAGE:
			names.append(String(prop["name"]))
	names.sort()
	for n in names:
		out[n] = _encode_variant(obj.get(n))
	return out


# ------------------------------------------------------------------
# Session record (the stack as a serialisable artefact)
# ------------------------------------------------------------------

func _record_export() -> Dictionary:
	var record := {
		"contract": CONTRACT_NAME,
		"version": CONTRACT_VERSION,
		"surface": SURFACE_ID,
		"entries": _stack.duplicate(true),
		"cursor": _cursor,
	}
	return _ok({"record": record, "sha256": _sha256_hex(_canonical_json(record))})


func _record_verify(args: Dictionary) -> Dictionary:
	if not args.has("record") or typeof(args["record"]) != TYPE_DICTIONARY:
		return _err("bad_args", "args.record (object) is required")
	if not args.has("sha256") or typeof(args["sha256"]) != TYPE_STRING:
		return _err("bad_args", "args.sha256 (string) is required")
	var record: Dictionary = args["record"]
	if String(record.get("contract", "")) != CONTRACT_NAME or not record.has("entries") or typeof(record["entries"]) != TYPE_ARRAY or not record.has("cursor"):
		return _err("bad_args", "record is not an estate-editor-command session record")
	var digest := _sha256_hex(_canonical_json(record))
	if digest != String(args["sha256"]):
		return _err("session_record_mismatch", "record sha256 mismatch: computed " + digest + ", supplied " + String(args["sha256"]))
	return _ok({"verified": true, "entries": (record["entries"] as Array).size()})


## Canonical JSON: keys sorted, separators (',', ':'), UTF-8 —
## the same canonicalisation the frozen contracts specify.
func _canonical_json(v: Variant) -> String:
	match typeof(v):
		TYPE_NIL:
			return "null"
		TYPE_BOOL:
			return "true" if bool(v) else "false"
		TYPE_INT:
			return str(int(v))
		TYPE_FLOAT:
			var f := float(v)
			if f == floor(f) and abs(f) < 9007199254740992.0:
				return str(int(f))
			return JSON.stringify(f)
		TYPE_STRING:
			return JSON.stringify(String(v))
		TYPE_ARRAY:
			var parts: Array = []
			for item in v:
				parts.append(_canonical_json(item))
			return "[" + ",".join(PackedStringArray(parts)) + "]"
		TYPE_DICTIONARY:
			var d: Dictionary = v
			var keys: Array = d.keys()
			keys.sort()
			var parts: Array = []
			for k in keys:
				parts.append(JSON.stringify(String(k)) + ":" + _canonical_json(d[k]))
			return "{" + ",".join(PackedStringArray(parts)) + "}"
		_:
			return JSON.stringify(_encode_variant(v))


func _sha256_hex(text: String) -> String:
	var ctx := HashingContext.new()
	ctx.start(HashingContext.HASH_SHA256)
	ctx.update(text.to_utf8_buffer())
	return ctx.finish().hex_encode()


# ------------------------------------------------------------------
# Variant encoding / decoding (contract: tagged objects)
# ------------------------------------------------------------------

func _encode_variant(v: Variant) -> Variant:
	match typeof(v):
		TYPE_NIL, TYPE_BOOL, TYPE_INT, TYPE_FLOAT, TYPE_STRING:
			return v
		TYPE_STRING_NAME, TYPE_NODE_PATH:
			return String(v)
		TYPE_VECTOR2:
			var t: Vector2 = v
			return {"$variant": "Vector2", "x": t.x, "y": t.y}
		TYPE_VECTOR2I:
			var t: Vector2i = v
			return {"$variant": "Vector2i", "x": t.x, "y": t.y}
		TYPE_VECTOR3:
			var t: Vector3 = v
			return {"$variant": "Vector3", "x": t.x, "y": t.y, "z": t.z}
		TYPE_VECTOR3I:
			var t: Vector3i = v
			return {"$variant": "Vector3i", "x": t.x, "y": t.y, "z": t.z}
		TYPE_COLOR:
			var t: Color = v
			return {"$variant": "Color", "r": t.r, "g": t.g, "b": t.b, "a": t.a}
		TYPE_RECT2:
			var t: Rect2 = v
			return {"$variant": "Rect2", "position": _encode_variant(t.position), "size": _encode_variant(t.size)}
		TYPE_ARRAY, TYPE_PACKED_BYTE_ARRAY, TYPE_PACKED_INT32_ARRAY, TYPE_PACKED_INT64_ARRAY, TYPE_PACKED_FLOAT32_ARRAY, TYPE_PACKED_FLOAT64_ARRAY, TYPE_PACKED_STRING_ARRAY, TYPE_PACKED_VECTOR2_ARRAY, TYPE_PACKED_VECTOR3_ARRAY, TYPE_PACKED_COLOR_ARRAY:
			var arr: Array = []
			for item in Array(v):
				arr.append(_encode_variant(item))
			return arr
		TYPE_DICTIONARY:
			var d := {}
			var src: Dictionary = v
			var ks: Array = src.keys()
			ks.sort()
			for k in ks:
				d[String(k)] = _encode_variant(src[k])
			return d
		TYPE_OBJECT:
			var obj := v as Object
			if obj is Resource:
				return {"$variant": "Resource", "path": (obj as Resource).resource_path, "class": obj.get_class()}
			return {"$variant": "Object", "class": obj.get_class()}
		_:
			return {"$variant": "unsupported", "type": typeof(v)}


## Inverse of _encode_variant for client-supplied values.
## Returns {ok: true, value} or {ok: false, message}.
func _decode_variant(v: Variant) -> Dictionary:
	match typeof(v):
		TYPE_NIL, TYPE_BOOL, TYPE_INT, TYPE_FLOAT, TYPE_STRING:
			return {"ok": true, "value": v}
		TYPE_ARRAY:
			var out: Array = []
			for item in v:
				var d := _decode_variant(item)
				if not bool(d.get("ok", false)):
					return d
				out.append(d["value"])
			return {"ok": true, "value": out}
		TYPE_DICTIONARY:
			var d: Dictionary = v
			if d.has("$variant"):
				return _decode_tagged(d)
			var out := {}
			for k in d.keys():
				var sub := _decode_variant(d[k])
				if not bool(sub.get("ok", false)):
					return sub
				out[String(k)] = sub["value"]
			return {"ok": true, "value": out}
	return {"ok": false, "message": "unsupported JSON value type " + str(typeof(v))}


func _num(d: Dictionary, key: String) -> Dictionary:
	if not d.has(key) or (typeof(d[key]) != TYPE_INT and typeof(d[key]) != TYPE_FLOAT):
		return {"ok": false, "message": "tagged value missing numeric component '" + key + "'"}
	return {"ok": true, "value": float(d[key])}


func _decode_tagged(d: Dictionary) -> Dictionary:
	var tag := String(d.get("$variant", ""))
	match tag:
		"Vector2", "Vector2i":
			var x := _num(d, "x")
			if not bool(x.get("ok", false)):
				return x
			var y := _num(d, "y")
			if not bool(y.get("ok", false)):
				return y
			if tag == "Vector2":
				return {"ok": true, "value": Vector2(x["value"], y["value"])}
			return {"ok": true, "value": Vector2i(int(x["value"]), int(y["value"]))}
		"Vector3", "Vector3i":
			var x := _num(d, "x")
			if not bool(x.get("ok", false)):
				return x
			var y := _num(d, "y")
			if not bool(y.get("ok", false)):
				return y
			var z := _num(d, "z")
			if not bool(z.get("ok", false)):
				return z
			if tag == "Vector3":
				return {"ok": true, "value": Vector3(x["value"], y["value"], z["value"])}
			return {"ok": true, "value": Vector3i(int(x["value"]), int(y["value"]), int(z["value"]))}
		"Color":
			var comps := {}
			for key in ["r", "g", "b", "a"]:
				var c := _num(d, key)
				if not bool(c.get("ok", false)):
					return c
				comps[key] = c["value"]
			return {"ok": true, "value": Color(comps["r"], comps["g"], comps["b"], comps["a"])}
		"Rect2":
			if not d.has("position") or not d.has("size"):
				return {"ok": false, "message": "Rect2 requires position and size"}
			var pos := _decode_variant(d["position"])
			if not bool(pos.get("ok", false)):
				return pos
			var siz := _decode_variant(d["size"])
			if not bool(siz.get("ok", false)):
				return siz
			if typeof(pos["value"]) != TYPE_VECTOR2 or typeof(siz["value"]) != TYPE_VECTOR2:
				return {"ok": false, "message": "Rect2 position/size must be Vector2"}
			return {"ok": true, "value": Rect2(pos["value"], siz["value"])}
		"Resource":
			var path := String(d.get("path", ""))
			if not path.begins_with("res://") or not ResourceLoader.exists(path):
				return {"ok": false, "message": "Resource path does not exist: " + path}
			var res := ResourceLoader.load(path)
			if res == null:
				return {"ok": false, "message": "Resource failed to load: " + path}
			return {"ok": true, "value": res}
	return {"ok": false, "message": "unknown $variant tag '" + tag + "'"}


# ------------------------------------------------------------------
# Editor dock — the hand surface
# ------------------------------------------------------------------

func _build_dock() -> void:
	_dock = VBoxContainer.new()
	_dock.name = "Ardor Commands"

	var title := Label.new()
	title.text = "Ardor command stack — every edit below is a named command through the same execute path the session surface uses."
	_dock.add_child(title)

	_dock_list = ItemList.new()
	_dock_list.custom_minimum_size = Vector2(0, 110)
	_dock.add_child(_dock_list)

	var row := HBoxContainer.new()
	_dock_path = LineEdit.new()
	_dock_path.text = "PlantedSprite"
	_dock_path.placeholder_text = "node path"
	_dock_path.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.add_child(_dock_path)
	_dock_property = LineEdit.new()
	_dock_property.text = "position"
	_dock_property.placeholder_text = "property"
	row.add_child(_dock_property)
	_dock_value = LineEdit.new()
	_dock_value.text = "{\"$variant\":\"Vector2\",\"x\":200.0,\"y\":-42.25}"
	_dock_value.placeholder_text = "value (session variant encoding, JSON)"
	_dock_value.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.add_child(_dock_value)
	var exec_btn := Button.new()
	exec_btn.text = "Execute node.set_property"
	exec_btn.pressed.connect(_dock_execute)
	row.add_child(exec_btn)
	_dock.add_child(row)

	var row2 := HBoxContainer.new()
	var undo_btn := Button.new()
	undo_btn.text = "Undo"
	undo_btn.pressed.connect(_dock_undo)
	row2.add_child(undo_btn)
	var redo_btn := Button.new()
	redo_btn.text = "Redo"
	redo_btn.pressed.connect(_dock_redo)
	row2.add_child(redo_btn)
	_dock_status = Label.new()
	_dock_status.text = "stack: 0 entries"
	row2.add_child(_dock_status)
	_dock.add_child(row2)

	add_control_to_bottom_panel(_dock, "Ardor Commands")
	_refresh_dock()


func _refresh_dock() -> void:
	if _dock_list == null:
		return
	_dock_list.clear()
	for i in _stack.size():
		var entry: Dictionary = _stack[i]
		var marker := "> " if i < _cursor else "  "
		_dock_list.add_item(marker + String(entry["name"]) + " — " + ", ".join(PackedStringArray(_record_names(entry["commands"]))))
	if _dock_status != null:
		_dock_status.text = "stack: %d entries, cursor %d" % [_stack.size(), _cursor]


func _dock_execute() -> void:
	var parsed: Variant = JSON.parse_string(_dock_value.text)
	if parsed == null and _dock_value.text.strip_edges() != "null":
		_dock_status.text = "value is not valid JSON (session variant encoding expected)"
		return
	var batch := [{"name": "node.set_property", "args": {"path": _dock_path.text, "property": _dock_property.text, "value": parsed}}]
	var outcome := _execute_batch(batch, false, "")
	if bool(outcome.get("ok", false)):
		_dock_status.text = "executed: pushed " + String(outcome["result"]["entry"]["name"])
	else:
		_dock_status.text = "refused: " + String(outcome["error"]["code"]) + " — " + String(outcome["error"]["message"])
	_refresh_dock()


func _dock_undo() -> void:
	var outcome := _apply_undo()
	if bool(outcome.get("ok", false)):
		_dock_status.text = "undid " + String(outcome["result"]["entry"]["name"])
	else:
		_dock_status.text = "refused: " + String(outcome["error"]["code"])
	_refresh_dock()


func _dock_redo() -> void:
	var outcome := _apply_redo()
	if bool(outcome.get("ok", false)):
		_dock_status.text = "redid " + String(outcome["result"]["entry"]["name"])
	else:
		_dock_status.text = "refused: " + String(outcome["error"]["code"])
	_refresh_dock()


# ------------------------------------------------------------------
# Frames / helpers
# ------------------------------------------------------------------

func _edited_root() -> Node:
	return get_editor_interface().get_edited_scene_root()


func _ok(result: Variant) -> Dictionary:
	return {"ok": true, "result": result}


func _err(code: String, message: String) -> Dictionary:
	return {"ok": false, "error": {"code": code, "message": message}}


func _ok_frame(id_val: Variant, result: Variant) -> Dictionary:
	return {"v": CONTRACT_VERSION, "id": id_val, "ok": true, "result": result}


func _error_frame(id_val: Variant, code: String, message: String) -> Dictionary:
	return {"v": CONTRACT_VERSION, "id": id_val, "ok": false, "error": {"code": code, "message": message}}


func _send(peer: StreamPeerTCP, frame: Dictionary) -> void:
	peer.put_data((JSON.stringify(frame) + "\n").to_utf8_buffer())
