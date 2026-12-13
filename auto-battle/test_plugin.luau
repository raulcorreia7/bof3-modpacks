--!strict
local plugin = require("./scripts/plugin")
assert(plugin.api_version == 1)
for key in (plugin :: any) do
    assert(key == "api_version" or key == "on_battle_start" or key == "on_battle_commands" or key == "on_victory")
end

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

local win = {
    encounter = 0, battle_count = 20, turns = 2, exp = 30, zenny = 30,
    party_count = 3, enemy_count = 3, wounded = 1, fallen = 0,
}
local ctx = {
    seed = 0,
    game = {victory = win :: typeof(win)?},
    permissions = {message = true, consumable = true :: boolean?, rewards = false},
}
local function supply(item: number, drill: string)
    local result = assert(plugin.on_victory(ctx))
    assert(result.consumable == item)
    local text = assert(result.message)
    assert(#text <= 96 and text:match("^[ -~]+$") and text:find(drill, 1, true))
    for key in (result :: any) do
        assert(key == "consumable" or key == "message")
    end
end

supply(10, "Break Ranks")
win.enemy_count, win.turns = 2, 3
assert(plugin.on_victory(ctx) == nil)
win.wounded = 0
supply(3, "Hold Ground")
win.battle_count = 15
assert(plugin.on_victory(ctx) == nil)
win.battle_count = 21
assert(plugin.on_victory(ctx) == nil)
win.battle_count, win.encounter = 25, 2
assert(plugin.on_victory(ctx) == nil)
win.encounter, win.fallen = 0, 1
assert(plugin.on_victory(ctx) == nil)
win.fallen, win.party_count = 0, 1
assert(plugin.on_victory(ctx) == nil)
win.party_count, win.exp, win.zenny = 3, 0, 0
assert(plugin.on_victory(ctx) == nil)
win.zenny, ctx.permissions.message = 30, false
local silent = assert(plugin.on_victory(ctx))
assert(silent.consumable == 3 and silent.message == nil)
ctx.permissions.consumable = false
assert(plugin.on_victory(ctx) == nil)
ctx.permissions.consumable = nil
assert(plugin.on_victory(ctx) == nil)
ctx.permissions.consumable, ctx.game.victory = true, nil
assert(plugin.on_victory(ctx) == nil)

ctx.game.victory, ctx.permissions.rewards = win, true
ctx.permissions.consumable = false
ctx.seed = 2
for rank, battle in {20, 35, 50, 65, 80} do
    win.battle_count = battle
    local result = assert(plugin.on_victory(ctx))
    assert(result.zenny == 2 ^ rank and not result.consumable and not result.message)
end
ctx.seed = 1
assert(assert(plugin.on_victory(ctx)).zenny == 64)
win.battle_count, ctx.seed = 4294967295, 4294967295
assert(assert(plugin.on_victory(ctx)).zenny == 32)
win.zenny = 9999998
assert(assert(plugin.on_victory(ctx)).zenny == 1)
win.zenny = 9999999
assert(plugin.on_victory(ctx) == nil)
