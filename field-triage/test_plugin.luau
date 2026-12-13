--!strict
local plugin = require("./scripts/plugin")
assert(plugin.api_version == 1)

type Case = {turns: number, wounded: number, fallen: number, party: number?, qualify: boolean}
local cases: {Case} = {
    {turns = 1, wounded = 0, fallen = 1, party = 2, qualify = true},
    {turns = 1, wounded = 0, fallen = 1, qualify = true},
    {turns = 3, wounded = 3, fallen = 0, party = 3, qualify = false},
    {turns = 4, wounded = 1, fallen = 0, party = 3, qualify = false},
    {turns = 4, wounded = 2, fallen = 0, party = 3, qualify = true},
    {turns = 4, wounded = 1, fallen = 0, party = 2, qualify = true},
    {turns = 4, wounded = 1, fallen = 0, party = 1, qualify = true},
    {turns = 4, wounded = 0, fallen = 0, party = 0, qualify = false},
    {turns = 5, wounded = 3, fallen = 0, qualify = false},
    {turns = 8, wounded = 0, fallen = 0, party = 3, qualify = false},
}
local permissions = table.freeze({restore_party = true, message = true, consumable = nil, rewards = false})
for _, case in cases do
    local win = table.freeze({
        turns = case.turns, wounded = case.wounded, fallen = case.fallen, party_count = case.party,
        exp = 0, zenny = 0, battle_count = nil,
    })
    local game = table.freeze({victory = win})
    local result = plugin.on_victory(table.freeze({seed = 0, permissions = permissions, game = game}))
    if case.qualify then
        assert(result and result.restore_party and result.message == "Field Triage | Party recovery requested.")
    else
        assert(result == nil)
    end
end
assert(plugin.on_victory({permissions = permissions, game = {victory = nil}}) == nil)

local game = table.freeze({victory = {turns = 5, wounded = 2, fallen = 0, party_count = 3, battle_count = 8}})
assert(plugin.on_victory({permissions = {restore_party = false, message = true}, game = game}) == nil)
assert(plugin.on_victory({permissions = {message = true}, game = game}) == nil)
local silent = plugin.on_victory({permissions = {restore_party = true, message = false}, game = game})
assert(silent and silent.restore_party and silent.message == nil)

local function rescue(battles: number, hurt: number, permit: boolean?, turns: number, fallen: number, seed: number?)
    return plugin.on_victory({
        seed = seed, permissions = {restore_party = true, message = true, consumable = permit},
        game = {victory = {
            battle_count = battles, turns = turns, party_count = 3, wounded = hurt, fallen = fallen,
        }},
    })
end
local function check_rolls(battles: number, hurt: number, hits: number, vitamins: number)
    local count, upgrades = 0, 0
    for seed = 0, 15 do
        local result = rescue(battles, hurt, true, 3, 0, seed)
        if result then
            assert(result.restore_party == nil and (result.consumable == 3 or result.consumable == 4))
            count += 1
            if result.consumable == 4 then upgrades += 1 end
        end
    end
    assert(count == hits and upgrades == vitamins)
end
check_rolls(7, 3, 0, 0)
check_rolls(8, 3, 1, 0)
check_rolls(16, 3, 2, 0)
check_rolls(24, 3, 4, 0)
check_rolls(32, 3, 8, 2)
check_rolls(32, 2, 6, 0)
check_rolls(32, 1, 0, 0)
check_rolls(4294967295, 3, 8, 2)
local herb = rescue(8, 3, true, 3, 0, 8)
assert(herb and herb.consumable == 3 and herb.message == "Field Triage | Healing Herb requested.")
assert(rescue(8, 3, true, 3, 0, 9) == nil)
assert(rescue(8, 3, true, 2, 0, 8) == nil)
assert(rescue(8, 3, false, 3, 0, 8) == nil)
assert(rescue(8, 3, nil, 3, 0, 8) == nil)
local casualty = rescue(24, 2, true, 3, 1, 0)
assert(casualty and casualty.restore_party and casualty.consumable == nil)
local prolonged = rescue(24, 2, true, 4, 0, 0)
assert(prolonged and prolonged.restore_party and prolonged.consumable == nil)
