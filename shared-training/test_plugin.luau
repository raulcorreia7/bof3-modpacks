--!strict
local plugin = require("./scripts/plugin")
local bounty = require("../bounty/scripts/plugin")
local secondWind = require("../second-wind/scripts/plugin")
assert(plugin.api_version == 1)

type Case = {pool: number, party: number?, fallen: number, extra: number?}
local cases: {Case} = {
    {pool = -1, party = 3, fallen = 0},
    {pool = 0, party = 3, fallen = 0},
    {pool = 1, party = 3, fallen = 0},
    {pool = 2, party = 2, fallen = 0, extra = 2},
    {pool = 2, party = 3, fallen = 0, extra = 4},
    {pool = 30, party = 3, fallen = 0, extra = 60},
    {pool = 30, party = 2, fallen = 0, extra = 30},
    {pool = 100, party = 3, fallen = 1, extra = 100},
    {pool = 100, party = 3, fallen = 2},
    {pool = 100, party = 1, fallen = 0},
    {pool = 100, fallen = 0},
    {pool = 1000, party = 3, fallen = 0, extra = 1000},
    {pool = 1002, party = 3, fallen = 0, extra = 1000},
    {pool = 9999998, party = 2, fallen = 0, extra = 1},
    {pool = 9999998, party = 3, fallen = 0},
    {pool = 9999999, party = 3, fallen = 0},
}
local permissions = table.freeze({rewards = true, message = true, restore_party = true, consumable = nil})
for _, case in cases do
    local win = table.freeze({
        exp = case.pool, fallen = case.fallen, party_count = case.party,
    })
    local game = table.freeze({victory = win})
    local result = plugin.on_victory(table.freeze({permissions = permissions, game = game}))
    if case.extra then
        assert(result and result.exp == case.extra, "EXP pool " .. case.pool)
        for key in (result :: any) do
            assert(key == "exp")
        end
    else
        assert(result == nil, "Unexpected bonus on EXP pool " .. case.pool)
    end
end
assert(plugin.on_victory({permissions = permissions, game = {victory = nil}}) == nil)
assert(plugin.on_victory({permissions = {rewards = false}, game = {victory = {exp = 30, fallen = 0, party_count = 3}}}) == nil)

-- Each active pack reads the same frozen victory.
local win = table.freeze({
    exp = 30, zenny = 12, fallen = 0, party_count = 3, wounded = 2, turns = 4,
    battle_count = 20, enemy_count = 3, area = 1, encounter = 0,
})
local game = table.freeze({victory = win})
local ctx = table.freeze({seed = 42, permissions = permissions, game = game})
local training_result, bounty_result, wind_result =
    plugin.on_victory(ctx), bounty.on_victory(ctx), secondWind.on_victory(ctx)
assert(training_result and training_result.exp == 60)
assert(bounty_result and bounty_result.exp == 30 and bounty_result.zenny == 12)
assert(wind_result and wind_result.restore_party == true)
assert(ctx.game.victory.exp == 30 and ctx.game.victory.zenny == 12)

-- The equal share does not depend on the battle counter or the seed.
for _, battles in {0, 20, 4294967295} do
    local result = plugin.on_victory({
        permissions = permissions,
        game = {victory = {battle_count = battles, exp = 30, party_count = 3, fallen = 0}},
    })
    assert(result and result.exp == 60)
end
