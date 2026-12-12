--!strict
local plugin = require("./scripts/plugin")
assert(plugin.api_version == 1)
local win = table.freeze({fallen = 0, exp = 0, zenny = 0})
local game = table.freeze({victory = win})
local old = {permissions = {message = true, restore_party = nil}, game = game}
assert(plugin.on_victory(old) == nil)
local permitted = table.freeze({restore_party = true, message = true})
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
