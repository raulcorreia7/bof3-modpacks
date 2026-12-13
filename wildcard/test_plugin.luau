--!strict
local plugin = require("./scripts/plugin")
assert(plugin.api_version == 1)
local win = {
    area = 0, turns = 5, wounded = 0, fallen = 0, exp = 100, zenny = 100,
    battle_count = 1, encounter = 0, party_count = 3, enemy_count = 2,
}
local permissions: {rewards: boolean, message: boolean, consumable: boolean?} =
    {rewards = true, message = true, consumable = true}
local ctx = {seed = 0, permissions = permissions, game = {area = 0, victory = win}}
assert(plugin.on_victory({seed = 0, permissions = permissions, game = {area = 0, victory = nil}}) == nil)

local function check(exp: number, cash: number, name: string, item: number?)
    local result = plugin.on_victory(ctx)
    assert(result and result.exp == exp and result.zenny == cash)
    assert(result.message and #result.message <= 96 and result.message:match("^[ -~]+$"))
    assert(result.message:find(name) ~= nil)
    assert(result.consumable == item)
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
assert(plugin.on_victory(ctx) == nil)
local hint = plugin.on_area_enter(ctx)
assert(hint and hint.message and hint.message:find("Die 1", 1, true) ~= nil)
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

-- The first qualifying outnumbered victory can raise the stake.
ctx.seed, win.area, ctx.game.area = 0, 0, 0
win.turns, win.exp, win.zenny = 6, 100, 100
win.enemy_count, win.battle_count = 4, 7
check(100, 100, "Lucky seven", nil)
win.enemy_count, win.battle_count = 3, 8
check(100, 100, "Lucky seven", nil)
win.enemy_count = 4
check(150, 150, "Lucky seven | Raised", 7)
permissions.consumable = false
check(150, 150, "Lucky seven | Raised", nil)
permissions.consumable = nil
check(150, 150, "Lucky seven | Raised", nil)
permissions.consumable = true

-- A wound can make a seven or save the Zenny stake at exactly eight.
win.wounded, win.turns = 1, 5
check(150, 150, "Lucky seven | Raised", nil)
win.turns = 6
check(35, 0, "Insurance | Raised", 3)
win.wounded, win.fallen, win.turns = 0, 1, 5
check(50, -20, "Scholar | Raised", nil)

win.fallen, win.turns = 0, 3
check(-20, 50, "Pickpocket | Raised", nil)
win.turns = 10
check(-50, -50, "Bust | Raised", nil)

-- Later raised hands get better jackpots and worse losses at the same odds.
win.battle_count, win.turns = 25, 6
check(210, 210, "Lucky seven | Raised", 7)
win.turns = 10
check(-65, -65, "Bust | Raised", nil)

-- This draw goes All in. A single extra turn takes both reward pools with it.
win.battle_count, win.turns = 24, 6
check(365, 365, "Lucky seven | All in", 13)
check(365, 365, "Lucky seven | All in", 13)
permissions.consumable = nil
check(365, 365, "Lucky seven | All in", nil)
permissions.consumable = true
win.turns = 7
check(-88, -88, "Bust | All in", nil)
win.enemy_count = 7
check(-90, -90, "Bust | All in", nil)
win.turns = 6
check(525, 525, "Lucky seven | All in", 13)
win.battle_count = 60
check(525, 525, "Lucky seven | All in", 13)
win.exp, win.zenny = 250, 9999998
check(1000, 1, "Lucky seven | All in", 13)
win.battle_count, win.exp, win.zenny = 24, 100, 100
win.enemy_count = 3
check(285, 285, "Lucky seven | All in", 13)

win.turns, win.exp, win.zenny = 6, 0, 0
assert(plugin.on_victory(ctx) == nil)
