extends SceneTree

## Regenerate client/i18n/messages.pot from the canonical English .po catalogs.
## Run: godot --headless --path client --script ../tools/update_pot.gd

func _initialize() -> void:
	var rendered: String = PoCatalog.render_pot()
	if rendered.is_empty():
		push_error("update_pot: failed to render messages.pot")
		quit(1)
		return
	var file: FileAccess = FileAccess.open("res://i18n/messages.pot", FileAccess.WRITE)
	if file == null:
		push_error("update_pot: failed to open res://i18n/messages.pot for writing")
		quit(1)
		return
	file.store_string(rendered)
	file.close()
	print("update_pot: wrote res://i18n/messages.pot (%d bytes)" % rendered.to_utf8_buffer().size())
	quit(0)
