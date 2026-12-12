--!strict
local plugin = require("./scripts/plugin")
assert(plugin.api_version == 1)
for key in (plugin :: any) do
    assert(key == "api_version" or key == "on_battle_commands")
end

local function context(allowed: boolean)
    return table.freeze({permissions = table.freeze({auto_battle = allowed})})
end

-- The host grants permission once, then withholds it after manual cancellation.
assert(plugin.on_battle_commands(context(false)) == nil)
local request = plugin.on_battle_commands(context(true))
assert(request and request.auto_battle == true)
for key in (request :: any) do
    assert(key == "auto_battle")
end
assert(plugin.on_battle_commands(context(false)) == nil)
local nextBattle = plugin.on_battle_commands(context(true))
assert(nextBattle and nextBattle.auto_battle == true)
