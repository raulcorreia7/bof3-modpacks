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
local permissions = table.freeze({restore_party = true, message = true, rewards = false})
for _, case in cases do
    local win = table.freeze({
        turns = case.turns, wounded = case.wounded, fallen = case.fallen, party_count = case.party,
        exp = 0, zenny = 0,
    })
    local game = table.freeze({victory = win})
    local result = plugin.on_victory(table.freeze({permissions = permissions, game = game}))
    if case.qualify then
        assert(result and result.restore_party and result.message == "Field Triage | Party recovery requested.")
    else
        assert(result == nil)
    end
end
assert(plugin.on_victory({permissions = permissions, game = {victory = nil}}) == nil)

local game = table.freeze({victory = {turns = 5, wounded = 2, fallen = 0, party_count = 3}})
assert(plugin.on_victory({permissions = {restore_party = false, message = true}, game = game}) == nil)
assert(plugin.on_victory({permissions = {message = true}, game = game}) == nil)
local silent = plugin.on_victory({permissions = {restore_party = true, message = false}, game = game})
assert(silent and silent.restore_party and silent.message == nil)
