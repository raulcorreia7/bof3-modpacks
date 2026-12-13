--!strict
local plugin = require("./scripts/plugin")
assert(plugin.api_version == 1)
local win = table.freeze({fallen = 0, exp = 0, zenny = 0, wounded = 0, turns = 2, enemy_count = 3, battle_count = 10})
local game = table.freeze({victory = win})
local old = {seed = 0, permissions = {message = true, restore_party = nil, consumable = nil}, game = game}
assert(plugin.on_victory(old) == nil)
local permitted = table.freeze({restore_party = true, message = true, consumable = nil})
assert(plugin.on_victory({permissions = permitted, game = {victory = nil}}) == nil)
assert(plugin.on_victory({permissions = {restore_party = false, message = true}, game = game}) == nil)
local response = plugin.on_victory({permissions = permitted, game = game})
assert(response and response.restore_party and response.message and #response.message <= 96)
for key in (response :: any) do
    assert(key == "restore_party" or key == "message")
end
local silent = plugin.on_victory({
    permissions = {restore_party = true, message = false},
    game = {victory = {fallen = 1}},
})
assert(silent and silent.restore_party and silent.message == nil)

type Fight = {turns: number?, enemies: number?, hurt: number?, fallen: number?}
local function supply(battles: number, fight: Fight, permit: boolean?, seed: number): number?
    local result = plugin.on_victory({
        seed = seed, permissions = {restore_party = true, message = false, consumable = permit},
        game = {victory = {
            battle_count = battles, turns = fight.turns or 2, enemy_count = fight.enemies or 2,
            wounded = fight.hurt or 0, fallen = fight.fallen or 0,
        }},
    })
    assert(result and result.restore_party and result.message == nil)
    return result.consumable
end

local function check_rolls(battles: number, hits: number, panaceas: number)
    local count, upgrades = 0, 0
    for seed = 0, 47 do
        local item = supply(battles, {}, true, seed)
        if item then
            assert(item == 10 or item == 13)
            count += 1
            if item == 13 then upgrades += 1 end
        end
    end
    assert(count == hits and upgrades == panaceas)
end
check_rolls(9, 0, 0)
check_rolls(10, 1, 0)
check_rolls(20, 2, 0)
check_rolls(30, 4, 1)
check_rolls(40, 8, 2)
check_rolls(4294967295, 8, 2)
assert(supply(40, {turns = 1, enemies = 3}, true, 24) == 13)
assert(supply(40, {}, true, 25) == nil)
assert(supply(40, {turns = 3}, true, 24) == nil)
assert(supply(40, {enemies = 1}, true, 24) == nil)
assert(supply(40, {hurt = 1}, true, 24) == nil)
assert(supply(40, {fallen = 1}, true, 24) == nil)
assert(supply(40, {}, false, 24) == nil)
assert(supply(40, {}, nil, 24) == nil)
