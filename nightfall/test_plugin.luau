--!strict
-- CLI-only checks. The pack ships scripts/plugin.luau, not this file.
local plugin = require("./scripts/plugin")
assert(plugin.api_version == 1)

local function context(seed: number, area: number, count: number, turns: number,
    wounded: number, fallen: number, exp: number, cash: number, encounter: number,
    message: boolean, rewards: boolean)
    local win = table.freeze({
        area = area, battle_count = count, turns = turns, wounded = wounded,
        fallen = fallen, exp = exp, zenny = cash, encounter = encounter,
    })
    return table.freeze({
        seed = seed,
        game = table.freeze({area = area, victory = win}),
        permissions = table.freeze({message = message, rewards = rewards}),
    })
end

local function valid(text: string?): string
    assert(text and #text >= 1 and #text <= 96 and not string.find(text, "[^ -~]"))
    return text
end

local function payout(seed: number, area: number, count: number, turns: number,
    wounded: number, fallen: number, exp: number, cash: number, encounter: number)
    local ctx = context(seed, area, count, turns, wounded, fallen, exp, cash, encounter, true, true)
    local out = assert(plugin.on_victory(ctx))
    local repeatWin = assert(plugin.on_victory(ctx))
    local x, z = assert(out.exp), assert(out.zenny)
    assert(x == repeatWin.exp and z == repeatWin.zenny and out.message == repeatWin.message)
    assert(x % 1 == 0 and z % 1 == 0 and math.abs(x) <= 1000 and math.abs(z) <= 1000)
    if exp <= 0 or exp > 9999999 then assert(x == 0) else assert(exp+x >= 1 and exp+x <= 9999999) end
    if cash <= 0 or cash > 9999999 then assert(z == 0) else assert(cash+z >= 1 and cash+z <= 9999999) end
    return x, z, valid(out.message)
end

local muted = context(42, 0, 1, 1, 0, 0, 20, 20, 0, false, true)
assert(plugin.on_session_start(muted) == nil and plugin.on_area_enter(muted) == nil)
assert(assert(plugin.on_victory(muted)).message == nil)
local denied = context(42, 0, 1, 1, 0, 0, 20, 20, 0, true, false)
assert(plugin.on_victory(denied) == nil)
assert(plugin.on_victory(context(42, 0, 1, 1, 1, 0, 0, -1, 0, true, true)) == nil)
assert(plugin.on_victory({seed=42, game={area=1}, permissions={message=true, rewards=true}}) == nil)

-- Zero seed and area select the Lantern. Count one offers Hold Fast, no field elite.
local x, z, text = payout(0, 0, 1, 2, 1, 0, 20, 20, 0)
assert(x == 5 + 5 + 15 + 6 and z == 8 + 3 + 25 - 2)
assert(string.find(text, "Last Light") and string.find(text, "Lantern"))
local eliteX, eliteZ = payout(0, 0, 1, 2, 1, 0, 20, 20, 1)
assert(eliteX == x + 12 and eliteZ == z + 12)
local poorX, poorZ = payout(0, 0, 1, 2, 1, 0, 20, 2, 0)
assert(poorX == x - 6 and poorZ == z + 2)
local giltX, giltZ = payout(1, 0, 1, 6, 0, 0, 20, 20, 0)
local safeX, safeZ = payout(1, 0, 1, 6, 0, 0, 2, 20, 0)
assert(giltX == safeX - 2 and giltZ == safeZ + 8)
local _, _, hollow = payout(2, 0, 1, 1, 1, 0, 20, 20, 0)
assert(string.find(hollow, "Hollow") ~= nil)
payout(42, 2, 3, 1, 0, 0, 9999999, 8, 0)
payout(43, 2, 3, 1, 0, 0, 8, 9999999, 0)
payout(4294967295, 255, 4294967295, 1, 3, 0, 10000000, 5, 0)

local titles = {"Swift Fang", "Hold Fast", "Red Thread", "Third Bell", "Dawn Guard", "Long Watch"}
local signs: {[string]: boolean} = {}
for seed = 0, 8 do
    for area = 0, 31 do
        local ctx = context(seed, area, 1, 1, 0, 0, 5, 5, 0, true, false)
        valid(assert(plugin.on_session_start(ctx)).message)
        local entry = assert(plugin.on_area_enter(ctx))
        assert(not entry.exp and not entry.zenny)
        signs[valid(entry.message)] = true
        for count = 1, 6 do
            for turns = 1, 6 do
                for wounded = 0, 3 do
                    local _, _, line = payout(seed, area, count, turns, wounded, 0, 20, 20, count % 2)
                    assert(string.find(line, titles[(seed + 5 * area + count) % 6 + 1], 1, true) == 1)
                end
            end
        end
    end
end
local seen = 0
for _ in signs do seen += 1 end
assert(seen == 7)
print("Nightfall portable v1 passed")
