--!strict
local plugin = require("./scripts/plugin")
local bounty = require("../bounty/scripts/plugin")
local triage = require("../field-triage/scripts/plugin")
assert(plugin.api_version == 1)

type Case = {pool: number, party: number?, fallen: number, extra: number?}
local cases: {Case} = {
    {pool = -1, party = 3, fallen = 0},
    {pool = 0, party = 3, fallen = 0},
    {pool = 1, party = 3, fallen = 0},
    {pool = 2, party = 2, fallen = 0, extra = 1},
    {pool = 2, party = 3, fallen = 0, extra = 2},
    {pool = 30, party = 3, fallen = 0, extra = 28},
    {pool = 30, party = 2, fallen = 0, extra = 15},
    {pool = 100, party = 3, fallen = 1, extra = 49},
    {pool = 100, party = 3, fallen = 2},
    {pool = 100, party = 1, fallen = 0},
    {pool = 100, fallen = 0},
    {pool = 1000, party = 3, fallen = 0, extra = 999},
    {pool = 1002, party = 3, fallen = 0, extra = 1000},
    {pool = 1003, party = 3, fallen = 0, extra = 1000},
    {pool = 9999998, party = 2, fallen = 0, extra = 1},
    {pool = 9999998, party = 3, fallen = 0},
    {pool = 9999999, party = 3, fallen = 0},
}
local permissions = table.freeze({rewards = true, message = true, restore_party = true, consumable = nil})
for _, case in cases do
    local win = table.freeze({
        exp = case.pool, fallen = case.fallen, party_count = case.party,
        battle_count = nil, enemy_count = nil,
    })
    local game = table.freeze({victory = win})
    local result = plugin.on_victory(table.freeze({seed = 0, permissions = permissions, game = game}))
    if case.extra then
        assert(result and result.exp == case.extra, "EXP pool " .. case.pool)
        assert(result.message == "Shared Training | +" .. case.extra .. " EXP to share.")
    else
        assert(result == nil, "Unexpected bonus on EXP pool " .. case.pool)
    end
end
assert(plugin.on_victory({permissions = permissions, game = {victory = nil}}) == nil)

-- Each active pack reads the same frozen victory. Only Shared Training and Bounty ask for EXP.
local win = table.freeze({
    exp = 30, zenny = 12, fallen = 0, party_count = 3, wounded = 2, turns = 4,
    battle_count = 20, enemy_count = 3, area = 1, encounter = 0,
})
local game = table.freeze({victory = win})
local ctx = table.freeze({seed = 42, permissions = permissions, game = game})
local training_result, bounty_result, triage_result =
    plugin.on_victory(ctx), bounty.on_victory(ctx), triage.on_victory(ctx)
assert(training_result and training_result.exp == 28)
assert(bounty_result and bounty_result.exp == 30 and bounty_result.zenny == 12)
assert(triage_result and triage_result.restore_party == true)
assert(ctx.game.victory.exp == 30 and ctx.game.victory.zenny == 12)
assert(plugin.on_victory({permissions = {rewards = false, message = true}, game = game}) == nil)
local silent = plugin.on_victory({permissions = {rewards = true, message = false}, game = game})
assert(silent and silent.exp == 28 and silent.message == nil)

local function check(seed: number, battles: number, enemies: number, fallen: number, rate: number, extra: number)
    local result = plugin.on_victory({
        seed = seed, permissions = permissions,
        game = {victory = {
            battle_count = battles, exp = 30, party_count = 3, enemy_count = enemies, fallen = fallen,
        }},
    })
    assert(result and result.exp == extra)
    assert(result.message == "Shared Training " .. rate .. "% | +" .. extra .. " EXP to share.")
end
check(5, 0, 3, 0, 30, 16)
check(0, 0, 3, 0, 35, 19)
check(5, 5, 3, 0, 31, 19)
check(1, 10, 3, 0, 33, 19)
check(1, 10, 4, 0, 38, 22)
check(1, 10, 4, 1, 33, 9)
check(5, 15, 3, 0, 37, 22)
check(5, 20, 3, 0, 45, 25)
check(0, 20, 3, 0, 50, 28)
check(5, 4294967295, 4, 0, 50, 28)
