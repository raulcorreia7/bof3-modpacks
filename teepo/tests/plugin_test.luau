--!strict
local plugin = require("../scripts/plugin")
local win = {
    encounter = 0, battle_count = 1, turns = 2, wounded = 0, fallen = 0,
    exp = 20, zenny = 10, enemy_count = 2,
}
local ctx = {
    seed = 0,
    game = {area = 4, fast_forward = false, victory = nil :: typeof(win)?},
    permissions = {message = true, consumable = true :: boolean?, rewards = false},
}
local function message(result: {message: string?, consumable: number?}?): string
    assert(result)
    local text = assert(result.message)
    assert(#text <= 96 and text:match("^Teepo %- [ -~]+$"))
    for key in (result :: any) do
        assert(key == "message")
    end
    return text
end

assert(plugin.api_version == 1)
message(plugin.on_session_start(ctx))
assert(plugin.on_victory(ctx) == nil)
assert(message(plugin.on_area_enter(ctx)):find("mine") ~= nil)
ctx.game.area = 1
assert(message(plugin.on_area_enter(ctx)):find("grown up") ~= nil)
ctx.game.area = 30
local fish = message(plugin.on_area_enter(ctx))
ctx.game.fast_forward = true
assert(fish ~= message(plugin.on_area_enter(ctx)))
for area = 0, 255 do
    ctx.game.area = area
    local result = plugin.on_area_enter(ctx)
    if result then
        message(result)
    end
end
assert(plugin.on_area_enter(ctx) == nil)
ctx.game.victory = win
assert(plugin.on_victory(ctx) == nil)
win.turns = 6
assert(message(plugin.on_victory(ctx)):find("target") ~= nil)
win.encounter = 2
assert(message(plugin.on_victory(ctx)):find("Nue") ~= nil)
win.wounded = 1
assert(message(plugin.on_victory(ctx)):find("half HP") ~= nil)
win.wounded = 2
assert(message(plugin.on_victory(ctx)):find("More than one") ~= nil)
win.fallen = 1
assert(message(plugin.on_victory(ctx)):find("went down") ~= nil)
for _, encounter in {52, 55} do
    win.encounter = encounter
    assert(plugin.on_victory(ctx) == nil)
end
win.turns, win.encounter, win.wounded, win.fallen, win.battle_count = 2, 0, 0, 0, 3
local seen: {[string]: boolean} = {}
for _, seed in {0, 1, 2, 3, 4294967295} do
    ctx.seed = seed
    local text = message(plugin.on_victory(ctx))
    assert(text == message(plugin.on_victory(ctx)))
    seen[text] = true
end
local distinct = 0
for _ in seen do
    distinct += 1
end
assert(distinct == 4)

ctx.game.area, win.battle_count, win.enemy_count, win.turns = 77, 1, 3, 4
assert(message(plugin.on_area_enter(ctx)):find("3+ foes", 1, true) ~= nil)
local function supply(item: number, name: string)
    local result = assert(plugin.on_victory(ctx))
    local text = assert(result.message)
    assert(text:find(name, 1, true) and #text <= 96 and text:match("^Teepo %- [ -~]+$"))
    assert(result.consumable == item)
end
supply(4, "Vitamin")
win.turns = 5
assert(plugin.on_victory(ctx) == nil)
win.turns, win.enemy_count = 4, 2
assert(plugin.on_victory(ctx) == nil)
win.enemy_count, win.wounded = 3, 1
assert(message(plugin.on_victory(ctx)):find("half HP", 1, true) ~= nil)
win.wounded, win.fallen = 0, 1
assert(message(plugin.on_victory(ctx)):find("went down", 1, true) ~= nil)
win.fallen, win.encounter = 0, 2
assert(message(plugin.on_victory(ctx)):find("Nue", 1, true) ~= nil)
win.encounter, win.turns = 0, 2
for _, area in {106, 107} do
    ctx.game.area = area
    assert(message(plugin.on_area_enter(ctx)):find("2+ foes", 1, true) ~= nil)
    supply(13, "Panacea")
end
win.turns = 3
assert(plugin.on_victory(ctx) == nil)
win.turns, win.exp, win.zenny = 2, 0, 0
assert(plugin.on_victory(ctx) == nil)
win.zenny, ctx.permissions.message = 10, false
local silent = assert(plugin.on_victory(ctx))
assert(silent.consumable == 13 and silent.message == nil)
ctx.permissions.consumable = false
assert(plugin.on_victory(ctx) == nil)
ctx.permissions.consumable = nil
assert(plugin.on_victory(ctx) == nil)

ctx.game.area = 4
ctx.permissions.message = false
assert(plugin.on_session_start(ctx) == nil)
assert(plugin.on_area_enter(ctx) == nil)
assert(plugin.on_victory(ctx) == nil)

-- Scout cash can still be awarded after another pack claimed the one consumable.
ctx.game.area, ctx.seed, ctx.permissions.rewards = 106, 2, true
for rank, battle in {1, 20, 40, 60, 80} do
    win.battle_count = battle
    local result = assert(plugin.on_victory(ctx))
    assert(result.zenny == 2 ^ (rank - 1) and not result.consumable and not result.message)
end
win.battle_count, ctx.seed = 4294967295, 4
assert(assert(plugin.on_victory(ctx)).zenny == 48)
win.zenny = 9999998
assert(assert(plugin.on_victory(ctx)).zenny == 1)
win.zenny = 9999999
assert(plugin.on_victory(ctx) == nil)
