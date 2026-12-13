--!strict
-- CLI-only checks. The pack ships scripts/plugin.luau, not this file.
local plugin = require("./scripts/plugin")
assert(plugin.api_version == 1)

local function context(seed: number, area: number, count: number, turns: number,
    wounded: number, fallen: number, exp: number, cash: number, encounter: number,
    message: boolean, rewards: boolean, heal: boolean?, party: number?, foes: number?, loot: boolean?, cue: boolean?)
    local win = table.freeze({
        party_count = party, enemy_count = foes,
        area = area, battle_count = count, turns = turns, wounded = wounded,
        fallen = fallen, exp = exp, zenny = cash, encounter = encounter,
    })
    return table.freeze({
        seed = seed,
        game = table.freeze({area = area, victory = win}),
        permissions = table.freeze({
            message = message, rewards = rewards, restore_party = heal, consumable = loot, cue = cue,
        }),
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
assert(plugin.on_victory({seed=42, game={area=1},
    permissions={message=true, rewards=true, restore_party=false, consumable=true, cue=true}}) == nil)

-- Zero seed and area select the Lantern. Count one offers Hold Fast, no field elite.
local x, z, text = payout(0, 0, 1, 2, 1, 0, 20, 20, 0)
assert(x == 5 + 8 + 5 + 6 and z == 3 - 2)
assert(string.find(text, "Last Light") and string.find(text, "Lantern EXP"))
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

-- Stay past round three to isolate the wager from the Ash road.
local cleanX, cleanZ, cleanLine = payout(0, 0, 1, 4, 0, 0, 20, 20, 0)
assert(cleanX == 0 and cleanZ == 5 + 8 and string.find(cleanLine, "Lantern Z"))
local edgeX, edgeZ = payout(0, 0, 1, 4, 1, 0, 20, 20, 0)
assert(edgeX - 5 == cleanZ and edgeZ == 3)
local lostX, lostZ, lostLine = payout(0, 0, 1, 4, 2, 0, 20, 20, 0)
assert(lostX == 10 and lostZ == 3 and string.find(lostLine, "Lantern lost"))
local fallenX, fallenZ, fallenLine = payout(0, 0, 6, 1, 0, 1, 20, 20, 0)
assert(fallenX == 6 and fallenZ == -8 and string.find(fallenLine, "Lantern lost"))
local cappedX, cappedZ = payout(0, 0, 1, 4, 0, 0, 20, 9999990, 0)
assert(cappedX == 320 and cappedZ == 9)
local emptyX, emptyZ = payout(0, 0, 1, 4, 0, 0, 20, 0, 0)
assert(emptyX == 5 and emptyZ == 0)
local echoX, echoZ, echoLine = payout(0, 0, 16, 4, 0, 0, 20, 20, 0)
assert(echoX == 0 and echoZ == 17 and not string.find(echoLine, "Echo"))

local titles = {"Swift Fang", "Hold Fast", "Red Thread", "Third Bell", "Dawn Guard", "Long Watch"}
local signs: {[string]: boolean} = {}
for seed = 0, 8 do
    for area = 0, 31 do
        local ctx = context(seed, area, 1, 1, 0, 0, 5, 5, 0, true, false)
        valid(assert(plugin.on_session_start(ctx)).message)
        local entry = assert(plugin.on_area_enter(ctx))
        assert(not entry.exp and not entry.zenny)
        signs[(string.gsub(valid(entry.message), " | Moonwell$", ""))] = true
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

-- US Dauna exterior route. The scripted opening has no payout, the next victory is paid.
assert(plugin.on_victory(context(42, 24, 1, 1, 0, 0, 0, 0, 1, true, true)) == nil)
local routeX, routeZ, routeLine = payout(42, 24, 2, 1, 0, 0, 9, 40, 4)
assert(routeX == 18 and routeZ == 22)
assert(string.find(routeLine, "Elite won | Ash | +18 EXP +22 Z", 1, true) ~= nil)

-- The seed-2 Dauna win at VBlank 11768 meets both clean Lantern and Elite goals.
local function dauna(turns: number, loot: boolean?, rewards: boolean, exp: number, cash: number)
    return context(2, 24, 2, turns, 0, 0, exp, cash, 4, true, rewards, nil, nil, nil, loot)
end
for turns = 1, 3 do
    local win = dauna(turns, true, true, 9, 40)
    local paid = assert(plugin.on_victory(win))
    assert(paid.consumable == 3 and assert(plugin.on_victory(win)).consumable == 3)
    assert(paid.exp == 12 and paid.zenny == 28 and not paid.restore_party)
    assert(paid.message == "Dawn Guard won | Lantern Z | Elite won | +12 EXP +28 Z")
    assert(not assert(plugin.on_session_start(win)).consumable)
    assert(not assert(plugin.on_area_enter(win)).consumable)
end
local oldHost = dauna(1, nil, true, 9, 40)
assert(oldHost.permissions.consumable == nil)
local disabled = assert(plugin.on_victory(dauna(1, false, true, 9, 40)))
local original = assert(plugin.on_victory(oldHost))
assert(not disabled.consumable and not original.consumable)
assert(disabled.exp == 12 and disabled.zenny == 28 and disabled.message == original.message)
local itemOnly = assert(plugin.on_victory(dauna(1, true, false, 9, 40)))
assert(itemOnly.consumable == 3 and not itemOnly.message and not itemOnly.exp and not itemOnly.zenny)
assert(not assert(plugin.on_victory(dauna(4, true, true, 9, 40))).consumable)
assert(plugin.on_victory(dauna(1, true, true, 0, 0)) == nil)
local overlap = assert(plugin.on_victory(context(
    2, 24, 38, 1, 0, 0, 9, 40, 4, true, true, nil, nil, nil, true)))
assert(overlap.consumable == 10 and string.find(valid(overlap.message), "Ambush", 1, true))

local function event(count: number, turns: number, wounded: number, label: string,
    expectedX: number, expectedZ: number, item: number?, cue: string?)
    local result = assert(plugin.on_victory(context(
        42, 24, count, turns, wounded, 0, 100, 100, 4, true, true, true, 3, 2, true, true)))
    local line = valid(result.message)
    assert(string.find(line, label, 1, true) ~= nil, line)
    assert(result.exp == expectedX and result.zenny == expectedZ, line)
    assert((result.restore_party == true) == (label == "Heal"))
    assert(result.consumable == item, line)
    assert(result.cue == cue, line)
end
event(23, 4, 1, "Heal", 15, 17)
event(11, 2, 1, "Blood Rose", 51, 18, 4)
event(18, 3, 0, "Tollgate", 28, 73)
event(6, 2, 0, "Mirror", 43, 51)
event(13, 5, 0, "Deep Vault", 39, 35, 7, "confirm")
event(20, 2, 1, "Echo", 42, 30, 13, "confirm")
event(8, 1, 0, "Ambush", 22, 67, 10, "move")
event(15, 4, 1, "Blood Debt", 43, 5)
event(22, 5, 0, "Bone Mint", 2, 77)

-- Counts 114 apart retain the same pact and roll. The stakes still grow beyond battle 96.
event(12, 2, 0, "Elite won", 36, 37)
event(126, 2, 0, "Elite won", 182, 182)
event(240, 2, 0, "Elite won", 864, 865)
local richerX, richerZ = payout(42, 24, 126, 2, 0, 0, 900, 100, 4)
assert(richerX > 182 and richerZ > 182)
local areaX, areaZ = payout(42, 66, 12, 2, 0, 0, 100, 100, 4)
local encounterX, encounterZ = payout(42, 24, 12, 2, 0, 0, 100, 100, 7)
assert(areaX > 36 and areaZ > 37 and encounterX > 36 and encounterZ > 37)
for _, count in {348, 462} do
    local capped, coins = payout(1, 0, count, 6, 0, 0, 100, 0, 0)
    assert(capped == 64 * (5 + 5) and coins == 0) -- Hold Fast and Mirror stay below the host delta cap.
end
local transportX, transportZ = payout(42, 24, 354, 2, 0, 0, 100, 100, 4)
assert(transportX == 1000 and transportZ == 1000)

local function jackal(turns: number, exp: number, cash: number, cue: boolean?)
    return plugin.on_victory(context(
        0, 0, 6, turns, 0, 0, exp, cash, 0, true, true, nil, nil, nil, nil, cue))
end
local wonJackal = assert(jackal(1, 20, 20, true))
assert(wonJackal.exp == 18 and wonJackal.zenny == 22 and wonJackal.cue == "confirm")
local lostJackal = assert(jackal(4, 20, 20, true))
assert(lostJackal.exp == 0 and lostJackal.zenny == -6 and lostJackal.cue == "cancel")
assert(assert(jackal(4, 20, 0, false)).exp == -6)
assert(not assert(jackal(4, 20, 0, false)).cue and not assert(jackal(4, 20, 20, nil)).cue)
local scarce = assert(jackal(4, 20, 1, true))
assert(scarce.exp == -6 and scarce.zenny == 0 and scarce.cue == "cancel")
local lastPoint = assert(jackal(4, 1, 0, true))
assert(lastPoint.exp == 0 and not lastPoint.cue)
assert(jackal(4, 0, 0, true) == nil)
local cueOnly = assert(plugin.on_victory(context(
    0, 0, 6, 4, 0, 0, 20, 20, 0, true, false, nil, nil, nil, nil, true)))
assert(cueOnly.cue == "cancel" and not cueOnly.message and not cueOnly.exp and not cueOnly.zenny)
for _, count in {17, 24} do
    local _, _, early = payout(42, 24, count, 6, 0, 0, 20, 20, 4)
    local _, _, late = payout(42, 24, count + 114, 6, 0, 0, 20, 20, 4)
    assert(not string.find(early, "Jackal", 1, true) and string.find(late, "Jackal toll", 1, true))
end

local fallenEcho = assert(plugin.on_victory(context(
    42, 24, 20, 2, 1, 1, 100, 100, 4, true, true, nil, nil, nil, true)))
assert(not fallenEcho.consumable and string.find(valid(fallenEcho.message), "Echo", 1, true))

local function commands(count: number, encounter: number, round: number,
    allow: boolean?, cue: boolean?, message: boolean, step: number?, hp: number?, seed: number?)
    return plugin.on_battle_commands({
        seed = seed or 16,
        game = {area = 24, world = {
            battle_count = count, scenario_id = 0, scenario_step = step or 0,
            party = {{hp = hp or 40}}, battle = {encounter = encounter, round = round},
        }},
        permissions = {fortify = allow, cue = cue, message = message},
    })
end

local firstElite = assert(commands(1, 0, 1, true, true, true))
assert(firstElite.fortify == 16 and firstElite.cue == "move")
assert(valid(firstElite.message) == "Dire elite | +16% enemy HP")
for _, waypoint in {{39, 32}, {58, 64}, {77, 100}, {96, 100}, {4294967291, 100}} do
    local elite = assert(commands(waypoint[1], 0, 0, true, nil, false))
    assert(elite.fortify == waypoint[2] and not elite.cue and not elite.message)
end
assert(not commands(1, 0, 1, nil, true, true))
assert(not commands(1, 0, 1, false, true, true))
assert(not commands(1, 0, 2, true, true, true))
assert(not commands(1, 0, 1, true, true, true, 1))
assert(not commands(1, 0, 1, true, true, true, 0, 0))
assert(not commands(1, 0, 1, true, true, true, 0, 40, 17))
assert(not commands(2, 4, 1, true, true, true, 0, 40, 2))
assert(not plugin.on_battle_commands({seed = 16, game = {area = 24, world = nil},
    permissions = {fortify = true, cue = true, message = true}}))

type Foe = {read hp: number, read max_hp: number}
local function roundNotice(round: number, foes: {read [number]: Foe}?,
    message: boolean, cue: boolean?, encounter: number?)
    return plugin.on_battle_round({
        seed = 16,
        game = {area = 24, world = {
            battle_count = 1, scenario_id = 0, scenario_step = 0, party = {{hp = 40}},
            battle = {encounter = encounter or 0, round = round, enemies = foes},
        }},
        permissions = {fortify = false, cue = cue, message = message},
    })
end

local quarter = {{hp = 0, max_hp = 100}, {hp = 25, max_hp = 100}}
local focus = assert(roundNotice(3, quarter, true, true))
assert(string.find(valid(focus.message), "25%% HP") and focus.cue == "move")
local half = {{hp = 50, max_hp = 100}}
local scripted = assert(roundNotice(5, half, true, true, 4))
assert(string.find(valid(scripted.message), "50%% HP") and scripted.cue == "cancel")
assert(not scripted.exp and not scripted.zenny and not scripted.restore_party and not scripted.consumable)
assert(not roundNotice(3, {{hp = 26, max_hp = 100}}, true, true))
assert(not roundNotice(5, {{hp = 49, max_hp = 100}}, true, true, 4))
assert(not roundNotice(3, {{hp = 0, max_hp = 100}, {hp = 1, max_hp = 0}}, true, true))
assert(not roundNotice(5, nil, true, true))
for _, round in {0, 1, 2, 4, 6} do
    assert(not roundNotice(round, quarter, true, true))
end
assert(not roundNotice(3, quarter, false, false))
assert(not assert(roundNotice(3, quarter, true, nil)).cue)
local soundOnly = assert(roundNotice(5, half, false, true, 4))
assert(soundOnly.cue == "cancel" and not soundOnly.message)

local function roster(seed: number, party: number?, foes: number?, turns: number)
    return assert(plugin.on_victory(context(
        seed, 24, 2, turns, 0, 0, 100, 100, 4, true, true, false, party, foes)))
end
for _, seed in {45, 48} do
    local normal = roster(seed, 3, 2, 2)
    local unknown = roster(seed, nil, nil, 2)
    local lone = roster(seed, 1, 2, 2)
    local duel = roster(seed, 3, 1, 2)
    local winner = if seed == 45 then lone else duel
    local other = if seed == 45 then duel else lone
    assert(normal.exp == other.exp and unknown.exp == normal.exp)
    local exp, cash = if seed == 45 then 11 else 12, if seed == 45 then 7 else 8
    assert(winner.exp == assert(normal.exp) + exp and winner.zenny == assert(normal.zenny) + cash)
end
assert(roster(48, 3, 1, 4).exp == roster(48, 3, 2, 4).exp)
local function hasVow(seed: number, turns: number, wounded: number, name: string): boolean
    local out = assert(plugin.on_victory(context(
        seed, 24, 2, turns, wounded, 0, 50, 40, 4, true, true, true, 3, 2)))
    return string.find(valid(out.message), name, 1, true) ~= nil
end
assert(hasVow(51, 2, 1, "Red Tide") and not hasVow(51, 4, 1, "Red Tide"))
assert(hasVow(54, 2, 0, "Unbroken") == false)
assert(hasVow(55, 3, 0, "Unbroken"))
assert(hasVow(57, 3, 0, "Hourglass") and not hasVow(57, 4, 0, "Hourglass"))
assert(hasVow(60, 4, 1, "Pilgrim") and hasVow(60, 4, 1, "Heal"))

-- Moonwell healing is separately permissioned. Never request it for a fallen or healthy party.
local function shrine(allow: boolean?, wounded: number, fallen: number, rewards: boolean)
    return plugin.on_victory(context(
        42, 3, 2, 1, wounded, fallen, 10, 10, 1, false, rewards, allow, 3, 2))
end
local gift = assert(shrine(true, 1, 0, false))
assert(gift.restore_party and not gift.message and not gift.exp and not gift.zenny)
assert(not shrine(false, 1, 0, false))
assert(assert(shrine(nil, 1, 0, true)).restore_party == nil)
assert(assert(shrine(true, 1, 1, true)).restore_party == nil)
assert(assert(shrine(true, 0, 0, true)).restore_party == nil)
assert(assert(shrine(true, 1, 0, true)).restore_party)
-- Cover all roads, vows and event rolls with scarce and capped pools.
for seed = 42, 62 do
    for count = 96, 114 do
        for turns = 1, 6 do
            for wounded = 0, 1 do
                for _, pool in {1, 3, 5, 9999998} do
                    local ctx = context(seed, 3, count, turns, wounded, 0,
                        pool, pool, 4, true, true, true, 1, 1)
                    local out = assert(plugin.on_victory(ctx))
                    local exp, coins = assert(out.exp), assert(out.zenny)
                    assert(pool + exp >= 1 and pool + exp <= 9999999)
                    assert(pool + coins >= 1 and pool + coins <= 9999999)
                    assert(math.abs(exp) <= 1000 and math.abs(coins) <= 1000)
                    assert(exp % 1 == 0 and coins % 1 == 0)
                    assert(not out.restore_party or wounded == 1)
                    valid(out.message)
                end
            end
        end
    end
end
print("Nightfall portable v1 passed")
