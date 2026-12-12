--!strict
local plugin = require("../scripts/plugin")
local win = {encounter = 0, battle_count = 1, turns = 2, wounded = 0, fallen = 0}
local ctx = {
    seed = 0,
    game = {area = 4, fast_forward = false, victory = nil :: typeof(win)?},
    permissions = {message = true},
}
local function message(result: {message: string}?): string
    assert(result)
    local text = result.message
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
ctx.game.area = 4
ctx.permissions.message = false
assert(plugin.on_session_start(ctx) == nil)
assert(plugin.on_area_enter(ctx) == nil)
assert(plugin.on_victory(ctx) == nil)
