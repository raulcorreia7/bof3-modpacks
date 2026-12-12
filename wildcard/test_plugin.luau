--!strict
local plugin = require("./scripts/plugin")
assert(plugin.api_version == 1)
local win = {area = 0, turns = 5, wounded = 0, fallen = 0, exp = 100, zenny = 100}
local permissions = {rewards = true, message = true}
local ctx = {seed = 0, permissions = permissions, game = {area = 0, victory = win}}
assert(plugin.on_victory({seed = 0, permissions = permissions, game = {area = 0, victory = nil}}) == nil)

local function check(exp: number, cash: number, name: string)
    local result = plugin.on_victory(ctx)
    assert(result and result.exp == exp and result.zenny == cash)
    assert(result.message and #result.message <= 96 and result.message:match("^[ -~]+$"))
    assert(result.message:find(name) ~= nil)
end

-- Seed 0 in area 0 shows one pip. A wounded ally can tip six into seven.
check(-10, 25, "Pickpocket")
win.wounded = 1
check(100, 100, "Lucky seven")
win.wounded, win.fallen = 0, 1
check(25, -10, "Scholar")
win.fallen, win.turns = 0, 9
check(25, -10, "Scholar")
win.turns = 10
check(-25, -25, "Bust")
win.exp, win.zenny = 1, 1000000
check(0, -1000, "Bust")
win.turns, win.exp, win.zenny = 6, 9999998, 1000000
check(1, 1000, "Lucky seven")
win.exp, win.zenny = 0, -8
assert(plugin.on_victory(ctx) == nil)
win.exp, win.zenny = 15, 23
permissions.message = false
local silent = plugin.on_victory(ctx)
assert(silent and not silent.message and silent.exp == 15 and silent.zenny == 23)
assert(plugin.on_area_enter(ctx) == nil)
permissions.message, permissions.rewards = true, false
assert(plugin.on_victory(ctx) == nil and plugin.on_area_enter(ctx) == nil)
permissions.rewards = true

local faces: {[number]: boolean} = {}
for _, seed in {0, 42, 4294967295} do
    ctx.seed = seed
    for area = 0, 255 do
        ctx.game.area, win.area = area, area
        local entry = plugin.on_area_enter(ctx)
        assert(entry and entry.message and #entry.message <= 96)
        local roll = tonumber(entry.message:match("Die (%d)"))
        assert(roll and roll >= 1 and roll <= 6)
        faces[roll] = true
        win.turns = 7 - roll
        check(15, 23, "Lucky seven")
        check(15, 23, "Lucky seven")
    end
end
for n = 1, 6 do
    assert(faces[n])
end
