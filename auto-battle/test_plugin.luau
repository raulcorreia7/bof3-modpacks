--!strict
local plugin = require("./scripts/plugin")
assert(plugin.api_version == 1)
for key in (plugin :: any) do
    assert(key == "api_version" or key == "on_battle_start" or key == "on_battle_commands")
end
assert((plugin :: any).on_victory == nil)

local world = {battle_count = 0, party = {{hp = 21, max_hp = 100}}}
local start = {game = {world = world}, permissions = {message = true, cue = true}}
assert(plugin.on_battle_start(start) == nil)
world.battle_count = 5
assert(assert(plugin.on_battle_start(start)).cue == "cancel")
world.battle_count, world.party[1].hp = 200, 41
assert(plugin.on_battle_start(start) == nil)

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
