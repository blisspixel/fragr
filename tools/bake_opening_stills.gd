extends SceneTree
## Run from the repo root: godot --headless --path client --script ../tools/bake_opening_stills.gd
## Rebuild the reference drawings for the illustrated ADDRESS and RECALL.
## Write to scratch so regeneration never overwrites production artwork.

const OUT: String = "res://../.agents/opening-references/"
const Opening = preload("res://scripts/m01_opening_art.gd")

func _initialize() -> void:
	if DirAccess.make_dir_recursive_absolute(ProjectSettings.globalize_path(OUT)) != OK:
		push_error("Could not create the opening reference directory")
		quit(1)
		return
	var stills: Dictionary[String, Image] = {
		"address.png": Opening.address(),
		"recall.png": Opening.recall(),
	}
	var failed: bool = false
	for file: String in stills:
		var path: String = OUT + file
		var result: Error = stills[file].save_png(path)
		if result != OK:
			printerr("bake_opening_stills: could not write %s (%s)" % [path, error_string(result)])
			failed = true
			continue
		print("bake_opening_stills: %s %dx%d sha256 %s" % [path, stills[file].get_width(), stills[file].get_height(), FileAccess.get_sha256(path)])
	quit(1 if failed else 0)
