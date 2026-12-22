--!strict
-- Minimal Enhanced script mod example.

mods.on("battle.start", function()
	ui.toast("Hello from example mod!")
end)

return {}
