@tool
extends EditorPlugin
## ardor_session — estate editor-session surface, Godot binding, T1.
##
## Implements the frozen contract `estate-editor-session/1`
## (freeze_sha256 in CONTRACT_FREEZE_SHA256 below; the contract file
## lives in the spike workdir, t1/contract/session-contract.json).
##
## T1 is READ-ONLY BY CONSTRUCTION: the dispatch table in _dispatch()
## contains only the query ops enumerated by the contract. There is
## no mutation operation, no command execution path, and no code path
## that writes the edited document — a mutation attempt is refused
## with `unknown_op` because no such op exists in the surface.
##
## Transport: TCP on 127.0.0.1 only, newline-delimited JSON. The
## first frame on a connection must be session.auth carrying the
## per-session token published in res://.ardor-session/endpoint.json
## (mode 0600). Queries execute against the live editor document via
## EditorInterface, never against files on disk.

const CONTRACT_NAME := "estate-editor-session"
const CONTRACT_VERSION := 1
const CONTRACT_FREEZE_SHA256 := "6c87751ab1f7f1a2843d2d778c3d146755155e6de422453924854a1f4dc5d50b"
const SURFACE_ID := "godot-editor"
const PORT_BASE := 49171
const PORT_SPAN := 64
const ENDPOINT_DIR := "res://.ardor-session"
const ENDPOINT_FILE := "res://.ardor-session/endpoint.json"

var _server: TCPServer = null
var _port: int = 0
var _token: String = ""
var _peers: Array[StreamPeerTCP] = []
var _buffers: Dictionary = {}
var _authed: Dictionary = {}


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
		push_error("ardor_session: no loopback port available in span")
		return
	_write_endpoint()
	set_process(true)
	print("ardor_session: listening on 127.0.0.1:", _port, " (contract ", CONTRACT_NAME, "/", CONTRACT_VERSION, ")")


func _exit_tree() -> void:
	set_process(false)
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
		push_error("ardor_session: cannot write endpoint file")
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
## below; anything else falls to `unknown_op`. T1 adds no mutation
## branch, by design and by contract.
func _dispatch(op: String, args: Dictionary) -> Dictionary:
	match op:
		"session.describe":
			return _ok(_describe())
		"session.ping":
			return _ok({"pong": true})
		"godot.scenes.list":
			return _ok({"scenes": _list_files(["tscn"])})
		"godot.scene.current":
			return _scene_current()
		"godot.nodes.tree":
			return _nodes_tree()
		"godot.node.properties":
			return _node_properties(args)
		"godot.resources.list":
			return _ok({"resources": _resources_list()})
		"godot.resource.properties":
			return _resource_properties(args)
		"godot.project.settings":
			return _ok({"settings": _project_settings(args)})
		_:
			return _err("unknown_op", "no such operation: " + op)


func _describe() -> Dictionary:
	return {
		"contract": CONTRACT_NAME,
		"version": CONTRACT_VERSION,
		"freeze_sha256": CONTRACT_FREEZE_SHA256,
		"surface": SURFACE_ID,
		"engine": Engine.get_version_info()["string"],
		"read_only": true,
		"ops": [
			{"name": "session.auth", "args": {"token": "string"}, "result": {"authenticated": "bool"}},
			{"name": "session.describe", "args": {}, "result": {"contract": "string", "version": "int", "freeze_sha256": "string", "surface": "string", "read_only": "bool", "ops": "array"}},
			{"name": "session.ping", "args": {}, "result": {"pong": "bool"}},
			{"name": "godot.scenes.list", "args": {}, "result": {"scenes": "array of res:// paths"}},
			{"name": "godot.scene.current", "args": {}, "result": {"path": "res:// path", "root": "string"}},
			{"name": "godot.nodes.tree", "args": {}, "result": {"root": "recursive node object"}},
			{"name": "godot.node.properties", "args": {"path": "string"}, "result": {"path": "string", "type": "string", "properties": "object"}},
			{"name": "godot.resources.list", "args": {}, "result": {"resources": "array of {path, class, script}"}},
			{"name": "godot.resource.properties", "args": {"path": "string"}, "result": {"path": "string", "class": "string", "properties": "object"}},
			{"name": "godot.project.settings", "args": {"keys": "optional array", "prefix": "optional string"}, "result": {"settings": "object"}},
		],
	}


# ------------------------------------------------------------------
# Query implementations (all read live editor state)
# ------------------------------------------------------------------

func _edited_root() -> Node:
	return get_editor_interface().get_edited_scene_root()


func _scene_current() -> Dictionary:
	var root := _edited_root()
	if root == null:
		return _err("no_scene", "no scene is open in the editor")
	return _ok({"path": root.scene_file_path, "root": String(root.name)})


func _nodes_tree() -> Dictionary:
	var root := _edited_root()
	if root == null:
		return _err("no_scene", "no scene is open in the editor")
	return _ok({"root": _tree_dict(root, root)})


func _tree_dict(node: Node, root: Node) -> Dictionary:
	var p := String(root.get_path_to(node))
	if p == "":
		p = "."
	var d := {
		"name": String(node.name),
		"type": node.get_class(),
		"path": p,
		"children": [],
	}
	for child in node.get_children():
		(d["children"] as Array).append(_tree_dict(child, root))
	return d


func _node_properties(args: Dictionary) -> Dictionary:
	var root := _edited_root()
	if root == null:
		return _err("no_scene", "no scene is open in the editor")
	if not args.has("path") or typeof(args["path"]) != TYPE_STRING:
		return _err("bad_args", "args.path (string) is required")
	var path := String(args["path"])
	var node: Node = null
	if path == "" or path == ".":
		node = root
	else:
		node = root.get_node_or_null(path)
	if node == null:
		return _err("not_found", "no node at path: " + path)
	return _ok({
		"path": path,
		"type": node.get_class(),
		"properties": _stored_properties(node),
	})


func _resources_list() -> Array:
	var out: Array = []
	for path in _list_files(["tres", "res"]):
		var res := ResourceLoader.load(path)
		if res == null:
			out.append({"path": path, "class": "", "script": null})
			continue
		var script_path: Variant = null
		var scr := res.get_script()
		if scr != null:
			script_path = (scr as Resource).resource_path
		out.append({"path": path, "class": res.get_class(), "script": script_path})
	return out


func _resource_properties(args: Dictionary) -> Dictionary:
	if not args.has("path") or typeof(args["path"]) != TYPE_STRING:
		return _err("bad_args", "args.path (string) is required")
	var path := String(args["path"])
	if not path.begins_with("res://") or not (path.ends_with(".tres") or path.ends_with(".res")):
		return _err("bad_args", "path must be a res:// .tres/.res path")
	if not FileAccess.file_exists(path):
		return _err("not_found", "no resource file at: " + path)
	var res := ResourceLoader.load(path)
	if res == null:
		return _err("not_found", "resource failed to load: " + path)
	return _ok({
		"path": path,
		"class": res.get_class(),
		"properties": _stored_properties(res),
	})


func _project_settings(args: Dictionary) -> Dictionary:
	var out := {}
	var keys: Variant = args.get("keys", null)
	if typeof(keys) == TYPE_ARRAY:
		for k in keys:
			var ks := String(k)
			out[ks] = _encode_variant(ProjectSettings.get_setting(ks, null))
		return out
	var prefix := String(args.get("prefix", ""))
	var names: Array[String] = []
	for prop in ProjectSettings.get_property_list():
		var n := String(prop["name"])
		if prefix == "" or n.begins_with(prefix):
			names.append(n)
	names.sort()
	for n in names:
		out[n] = _encode_variant(ProjectSettings.get_setting(n))
	return out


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


func _list_files(exts: Array) -> Array:
	var out: Array[String] = []
	_walk("res://", exts, out)
	out.sort()
	return Array(out)


func _walk(dir_path: String, exts: Array, out: Array[String]) -> void:
	var dir := DirAccess.open(dir_path)
	if dir == null:
		return
	dir.include_hidden = false
	dir.list_dir_begin()
	var entry := dir.get_next()
	while entry != "":
		var path := dir_path.path_join(entry)
		if dir.current_is_dir():
			if entry != ".godot" and entry != ".ardor-session":
				_walk(path, exts, out)
		elif entry.get_extension() in exts:
			out.append(path)
		entry = dir.get_next()
	dir.list_dir_end()


# ------------------------------------------------------------------
# Variant encoding (contract: tagged objects for non-JSON types)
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


# ------------------------------------------------------------------
# Frames
# ------------------------------------------------------------------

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
