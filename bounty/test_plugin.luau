--!strict
local plugin = require("./scripts/plugin")
assert(plugin.api_version == 1)
local permissions: {rewards: boolean, message: boolean, consumable: boolean?} =
    {rewards = true, message = true, consumable = true}
assert(plugin.on_victory({seed = 0, permissions = permissions, game = {victory = nil}}) == nil)
local win = {
    exp = 7, zenny = 8, area = 0, encounter = 0, battle_count = 1,
    turns = 2, wounded = 0, fallen = 0, party_count = 3, enemy_count = 2,
}
local ctx = {seed = 0, permissions = permissions, game = {victory = win}}
assert(plugin.on_victory({seed = 0, permissions = {rewards = false, message = true}, game = ctx.game}) == nil)
local silent = plugin.on_victory({seed = 0, permissions = {rewards = true, message = false}, game = ctx.game})
assert(silent and silent.exp == 7 and silent.zenny == 8 and silent.message == nil)

-- A battle-start hook can show a goal without permission to adjust victory rewards.
local world: {battle_count: number, battle: {encounter: number}?} = {battle_count = 11}
local start = {seed = 0, permissions = {message = true, rewards = false}, game = {area = 0, world = world}}
assert(plugin.on_battle_start(start) == nil)
assert(plugin.on_battle_start({seed = 0, permissions = {message = true}, game = {area = 0}}) == nil)
world.battle_count = 12
for area, goal in {"Quick Capture | 1-3 turns, no KOs", "Clean Sweep | Everyone above half HP",
    "Hold the Line | 4+ turns, wounded ally, no KOs"} do
    start.game.area = area - 1
    local preview = plugin.on_battle_start(start)
    assert(preview and #preview.message <= 96 and preview.message:match("^[ -~]+$"))
    assert(preview.message:find(goal, 1, true) ~= nil)
end
world.battle_count, world.battle, start.game.area = 39, {encounter = 0}, 0
assert(assert(plugin.on_battle_start(start)).message:find("1 turn, no KOs", 1, true) ~= nil)
world.battle = {encounter = 1}
assert(assert(plugin.on_battle_start(start)).message:find("1-3 turns, no KOs", 1, true) ~= nil)
start.permissions.message = false
assert(plugin.on_battle_start(start) == nil)

local cases = {
    {-1, 0}, {0, 0}, {1, 1}, {350, 350}, {1000, 1000}, {1001, 1000},
    {9998999, 1000}, {9999000, 999}, {9999998, 1}, {9999999, 0}, {10000000, 0},
}
for _, x in cases do
    for _, y in cases do
        local trial = table.clone(win)
        trial.exp, trial.zenny = x[1], y[1]
        local out = plugin.on_victory({seed = 0, permissions = permissions, game = {victory = table.freeze(trial)}})
        if x[2] == 0 and y[2] == 0 then
            assert(out == nil)
        else
            assert(out and out.exp == x[2] and out.zenny == y[2])
            assert(out.message and #out.message <= 96 and out.message:match("^[ -~]+$"))
            assert(out.consumable == nil)
        end
    end
end

local function checkContract(brief: string, item: number?, exp: number?, zenny: number?)
    local out = plugin.on_victory(ctx)
    assert(out and out.exp == (exp or win.exp) and out.zenny == (zenny or win.zenny) and out.consumable == item)
    assert(out.message and #out.message <= 96 and out.message:match("^[ -~]+$"))
    assert(out.message:find(brief, 1, true) ~= nil)
end

win.battle_count, win.encounter = 11, 1
local early = plugin.on_victory(ctx)
assert(early and early.consumable == nil and early.message == "Bounty | +7 EXP, +8 Zenny")
win.battle_count, win.encounter = 12, 0
local minor = plugin.on_victory(ctx)
assert(minor and minor.consumable == nil and minor.message == early.message)

win.encounter = 1
checkContract("Quick Capture met", 4)
win.turns = 4
checkContract("Quick Capture | 1-3 turns, no KOs", nil)
win.encounter, win.enemy_count, win.turns = 0, 3, 3
checkContract("High-stakes Quick Capture | 1-2 turns, no KOs", nil)
win.turns = 2
checkContract("High-stakes Quick Capture met", 13, 8, 10)

win.enemy_count, win.exp, win.area = 2, 100, 1
checkContract("Clean Sweep met", 7)
win.fallen = 1
checkContract("Clean Sweep | Everyone above half HP", nil)

win.area, win.fallen, win.wounded, win.turns = 2, 0, 1, 4
checkContract("Hold the Line met", 3)
win.turns = 3
checkContract("Hold the Line | 4+ turns, wounded ally, no KOs", nil)
win.turns = 4
permissions.consumable = false
checkContract("Hold the Line met", nil)
permissions.consumable = nil
checkContract("Hold the Line met", nil)
permissions.consumable, permissions.message = true, false
local silentContract = plugin.on_victory(ctx)
assert(silentContract and silentContract.consumable == 3 and silentContract.message == nil)
permissions.message = true

-- Battle 24 upgrades Quick Capture only when the party is heavily outnumbered.
win.area, win.wounded, win.battle_count, win.enemy_count, win.party_count = 0, 0, 24, 6, 2
win.turns = 1
checkContract("High-stakes Quick Capture met", 13, 500, 40)
win.turns = 2
checkContract("High-stakes Quick Capture | 1 turn, no KOs", nil)
win.enemy_count, win.party_count = 3, 3
checkContract("Quick Capture met", 4)

-- At battle 39, progression alone is enough to upgrade the same contract.
win.battle_count, win.turns = 39, 1
checkContract("High-stakes Quick Capture met", 13, 200, 16)
checkContract("High-stakes Quick Capture met", 13, 200, 16)
win.turns = 2
checkContract("High-stakes Quick Capture | 1 turn, no KOs", nil)
win.turns = 1
permissions.consumable = nil
checkContract("High-stakes Quick Capture met", nil, 200, 16)

-- The same scripted hunt doubles its premium per extra enemy all the way to rank six.
win.battle_count, win.encounter, win.party_count = 12, 4, 2
for rank, payout in {{125, 10}, {150, 12}, {200, 16}, {300, 24}, {500, 40}, {900, 72}} do
    win.enemy_count = win.party_count + rank
    checkContract("High-stakes Quick Capture met", nil, payout[1], payout[2])
end
win.exp, win.zenny = 9999998, 600
checkContract("High-stakes Quick Capture met", nil, 1, 1000)

win.exp, win.zenny = 0, 0
assert(plugin.on_victory(ctx) == nil)

-- The base rate itself climbs later in the road, even without a contract.
win.exp, win.zenny, win.encounter, win.enemy_count = 7, 8, 0, 2
win.battle_count = 39
local plain = assert(plugin.on_victory(ctx))
assert(plain.exp == 7 and plain.zenny == 8)
win.battle_count = 40
plain = assert(plugin.on_victory(ctx))
assert(plain.exp == 10 and plain.zenny == 12)
win.battle_count = 80
plain = assert(plugin.on_victory(ctx))
assert(plain.exp == 14 and plain.zenny == 16)
