--!strict
local plugin = require("./scripts/plugin")
assert(plugin.api_version == 1)
local permissions = table.freeze({rewards = true, message = true})
assert(plugin.on_victory({permissions = permissions, game = {victory = nil}}) == nil)
local game = {victory = {exp = 7, zenny = 8}}
assert(plugin.on_victory({permissions = {rewards = false, message = true}, game = game}) == nil)
local silent = plugin.on_victory({permissions = {rewards = true, message = false}, game = game})
assert(silent and silent.exp == 7 and silent.zenny == 8 and silent.message == nil)

local cases = {
    {-1, 0}, {0, 0}, {1, 1}, {350, 350}, {1000, 1000}, {1001, 1000},
    {9998999, 1000}, {9999000, 999}, {9999998, 1}, {9999999, 0}, {10000000, 0},
}
for _, x in cases do
    for _, y in cases do
        local win = table.freeze({exp = x[1], zenny = y[1]})
        local out = plugin.on_victory({permissions = permissions, game = {victory = win}})
        if x[2] == 0 and y[2] == 0 then
            assert(out == nil)
        else
            assert(out and out.exp == x[2] and out.zenny == y[2])
            assert(out.message and #out.message <= 96 and out.message:match("^[ -~]+$"))
        end
    end
end
