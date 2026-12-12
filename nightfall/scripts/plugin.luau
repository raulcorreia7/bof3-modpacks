--!strict
-- Portable v1 module. No libraries, retained state or native Expedition hooks.
type Victory = {
    read area: number, read encounter: number, read battle_count: number, read turns: number,
    read exp: number, read zenny: number, read wounded: number, read fallen: number,
}
type Context = {
    read seed: number,
    read game: {read area: number, read victory: Victory?},
    read permissions: {read message: boolean, read rewards: boolean},
}
type Output = {message: string?, exp: number?, zenny: number?}

local roads = {
    "Ash | Trade 2 Z for 6 EXP on a win within 3 rounds.",
    "Gilt | Trade 2 EXP for 8 Z with everyone above half HP.",
    "Hollow | One wounded and none fallen earn +8 EXP and +8 Z.",
}
local omens = {
    "Cinder Wake | Win within 2 rounds for +8 EXP.",
    "Iron Choir | No fallen allies for +10 Z.",
    "Thorn Veil | Leave a survivor at half HP or less for +6 EXP and +6 Z.",
    "Drowned Bell | Win in rounds 3-5 for +9 EXP.",
    "Glass Chapel | Everyone above half HP for +12 Z.",
    "Long Vigil | Survive to round 4 for +7 EXP and +10 Z.",
}
local pacts = {"Swift Fang", "Hold Fast", "Red Thread", "Third Bell", "Dawn Guard", "Long Watch"}
local xp = {8, 5, 6, 9, 4, 7}
local gold = {4, 8, 6, 5, 12, 10}
local omenXP = {8, 0, 6, 9, 0, 7}
local omenGold = {0, 10, 6, 0, 12, 10}

local function speak(ctx: Context, line: string): Output?
    if ctx.permissions.message then
        return {message = line}
    end
    return nil
end

local function start(ctx: Context): Output?
    return speak(ctx, "Nightfall | " .. roads[ctx.seed % 3 + 1])
end

local function omen(seed: number, area: number): number
    local roll = (seed * 37 + area * 71 + (area % 97) * (area % 97) % 97) % 997
    if roll % 8 == 0 then
        return 0
    end
    return roll % 6 + 1
end

local function enter(ctx: Context): Output?
    local sign = omen(ctx.seed, ctx.game.area)
    if sign == 0 then
        return speak(ctx, "Black Lantern | Win within 3 rounds with one wounded and none fallen for +15 EXP and +25 Z.")
    end
    return speak(ctx, omens[sign])
end

local function signed(n: number): string
    return (if n < 0 then "" else "+") .. n
end

local function victory(ctx: Context): Output?
    local v = ctx.game.victory
    if not v or not ctx.permissions.rewards then
        return nil
    end
    local canXP = v.exp > 0 and v.exp <= 9999999
    local canGold = v.zenny > 0 and v.zenny <= 9999999
    if not canXP and not canGold then
        return nil
    end

    local alive = v.fallen == 0
    local quick = v.turns >= 1 and v.turns <= 3
    local clean = alive and v.wounded == 0
    local edge = alive and v.wounded == 1
    local goals = {
        v.turns == 1 or v.turns == 2, alive, v.wounded > 0,
        v.turns >= 3 and v.turns <= 5, clean, v.turns >= 4,
    }
    local pact = (ctx.seed + 5 * v.area + v.battle_count) % 6 + 1
    local won = goals[pact]
    local exp = if won then xp[pact] else 0
    local cash = if won then gold[pact] else 0
    local line = pacts[pact] .. (if won then " won" else " missed")

    if alive and v.wounded > 0 then
        exp += 5 * v.wounded
        cash += 3
        line ..= " | Last Light"
    end
    local sign = omen(ctx.seed, v.area)
    if sign == 0 and quick and edge then
        exp += 15
        cash += 25
        line ..= " | Lantern"
    elseif sign > 0 and goals[sign] then
        exp += omenXP[sign]
        cash += omenGold[sign]
        line ..= " | Omen"
    end

    -- Scripted encounters and one in five field rolls carry an elite bounty.
    if v.encounter ~= 0 or (ctx.seed + v.area * 3 + v.battle_count) % 5 == 0 then
        if quick and alive then
            exp += 12
            cash += 12
            line ..= " | Elite won"
        else
            line ..= " | Elite missed"
        end
    end

    -- Never tax a missing pool, the last point, or a trade with no room for its gain.
    local road = ctx.seed % 3
    if road == 0 and quick and canXP and canGold and v.zenny > 2 and v.exp + exp + 6 <= 9999999 then
        exp += 6
        cash -= 2
        line ..= " | Ash"
    elseif road == 1 and clean and canXP and canGold and v.exp > 2 and v.zenny + cash + 8 <= 9999999 then
        exp -= 2
        cash += 8
        line ..= " | Gilt"
    elseif road == 2 and edge then
        exp += 8
        cash += 8
        line ..= " | Hollow"
    end
    if not canXP then exp = 0 elseif exp + v.exp > 9999999 then exp = 9999999 - v.exp end
    if not canGold then cash = 0 elseif cash + v.zenny > 9999999 then cash = 9999999 - v.zenny end
    local out: Output = {exp = exp, zenny = cash}
    if ctx.permissions.message then
        out.message = line .. " | " .. signed(exp) .. " EXP " .. signed(cash) .. " Z"
    end
    return out
end

return {api_version = 1, on_session_start = start, on_area_enter = enter, on_victory = victory}
