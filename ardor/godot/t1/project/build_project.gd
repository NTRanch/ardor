extends SceneTree
## One-shot builder for the throwaway T1 project. Run headless:
##   godot --headless --path <project> --script res://build_project.gd
## Creates main.tscn, secondary.tscn and the two data resources with
## the planted values the gate battery verifies against the live
## editor session. All planted floats are exact binary fractions so
## on-disk text, live values and client comparisons agree exactly.

func _init() -> void:
	var failures := 0

	# --- main scene -------------------------------------------------
	var root_script: GDScript = load("res://planted_root.gd")
	var root := Node2D.new()
	root.name = "PlantedRoot"
	root.set_script(root_script)
	root.set("planted_code", "PLANTED-CODE-42")
	root.set("planted_count", 1234)
	root.set("planted_ratio", 0.625)

	var sprite := Sprite2D.new()
	sprite.name = "PlantedSprite"
	sprite.position = Vector2(137.5, -42.25)
	sprite.scale = Vector2(1.5, 0.5)
	sprite.modulate = Color(0.25, 0.5, 0.75, 1.0)
	root.add_child(sprite)
	sprite.owner = root

	var label := Label.new()
	label.name = "PlantedLabel"
	label.text = "PLANTED-LABEL-9c1e"
	label.position = Vector2(10, 20)
	root.add_child(label)
	label.owner = root

	var timer := Timer.new()
	timer.name = "PlantedTimer"
	timer.wait_time = 3.75
	timer.one_shot = true
	root.add_child(timer)
	timer.owner = root

	var packed := PackedScene.new()
	if packed.pack(root) != OK:
		push_error("build_project: pack(main) failed")
		failures += 1
	elif ResourceSaver.save(packed, "res://main.tscn") != OK:
		push_error("build_project: save(main.tscn) failed")
		failures += 1
	root.free()

	# --- secondary scene --------------------------------------------
	var sroot := Node3D.new()
	sroot.name = "SecondaryRoot"
	var mesh_instance := MeshInstance3D.new()
	mesh_instance.name = "SecondaryMesh"
	var box := BoxMesh.new()
	box.size = Vector3(1.25, 2.5, 3.75)
	mesh_instance.mesh = box
	sroot.add_child(mesh_instance)
	mesh_instance.owner = sroot

	var spacked := PackedScene.new()
	if spacked.pack(sroot) != OK:
		push_error("build_project: pack(secondary) failed")
		failures += 1
	elif ResourceSaver.save(spacked, "res://secondary.tscn") != OK:
		push_error("build_project: save(secondary.tscn) failed")
		failures += 1
	sroot.free()

	# --- scripted resource ------------------------------------------
	var res_script: GDScript = load("res://planted_resource.gd")
	var res: Resource = res_script.new()
	res.set("planted_id", "PLANTED-RES-5b7d")
	res.set("planted_weight", 2.5)
	res.set("planted_tags", ["alpha", "beta"])
	if ResourceSaver.save(res, "res://data/planted_resource.tres") != OK:
		push_error("build_project: save(planted_resource.tres) failed")
		failures += 1

	# --- material resource ------------------------------------------
	var mat := StandardMaterial3D.new()
	mat.albedo_color = Color(0.125, 0.375, 0.625, 1.0)
	if ResourceSaver.save(mat, "res://data/planted_material.tres") != OK:
		push_error("build_project: save(planted_material.tres) failed")
		failures += 1

	if failures > 0:
		quit(1)
		return
	print("build_project: OK")
	quit(0)
