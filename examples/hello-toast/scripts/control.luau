--!strict
-- Minimal Enhanced script mod example.

mods.on("battle.start", function(): boolean?
    ui.toast("Hello from example mod!")
    return nil
end)

return {}
