--!strict
-- Portable v1 module with no retained state.
type Victory = {
    read area: number, read encounter: number, read battle_count: number, read turns: number,
    read party_count: number?, read enemy_count: number?,
    read exp: number, read zenny: number, read wounded: number, read fallen: number,
}
type Context = {
    read seed: number,
    read game: {read area: number, read victory: Victory?},
    read permissions: {read message: boolean, read rewards: boolean, read restore_party: boolean?},
}
type Output = {message: string?, exp: number?, zenny: number?, restore_party: boolean?}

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

local vows = {"", "Lone Wolf", "Duel", "Red Tide", "Unbroken", "Hourglass", "Pilgrim"}
local function vow(seed: number): number
    return (seed % 21 - seed % 3) / 3 + 1
end

local function shrine(seed: number, area: number): boolean
    return (seed + area * 7) % 9 == 0
end

local function speak(ctx: Context, line: string): Output?
    if ctx.permissions.message then
        return {message = line}
    end
    return nil
end

local function start(ctx: Context): Output?
    local name = vows[vow(ctx.seed)]
    return speak(ctx, "Nightfall | " .. roads[ctx.seed % 3 + 1] .. (if name == "" then "" else " | " .. name))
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
    local tag = if shrine(ctx.seed, ctx.game.area) then " | Moonwell" else ""
    if sign == 0 then
        return speak(ctx, "Black Lantern | No falls. Clean pact = Z, 1 wounded = EXP, else lose bonus." .. tag)
    end
    return speak(ctx, omens[sign] .. tag)
end

local function signed(n: number): string
    return (if n < 0 then "" else "+") .. n
end

local function victory(ctx: Context): Output?
    local v = ctx.game.victory
    if not v then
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
    local path = vow(ctx.seed)
    local tier = (v.battle_count - v.battle_count % 12) / 12
    if tier > 8 then tier = 8 end
    local roll = (ctx.seed * 13 + v.area * 17 + v.encounter * 7 + v.battle_count * 11) % 19
    local spring = shrine(ctx.seed, v.area) or (v.battle_count >= 6 and roll == 0)
    local refuge = spring or (path == 7 and v.turns >= 4)
    local heal = ctx.permissions.restore_party == true and refuge and alive and v.wounded > 0
    if not ctx.permissions.rewards then
        if heal then return {restore_party = true} end
        return nil
    end
    local goals = {
        v.turns == 1 or v.turns == 2, alive, v.wounded > 0,
        v.turns >= 3 and v.turns <= 5, clean, v.turns >= 4,
    }
    local pact = (ctx.seed + 5 * v.area + v.battle_count) % 6 + 1
    local won = goals[pact]
    local exp = if won then xp[pact] else 0
    local cash = if won then gold[pact] else 0
    local title = pacts[pact] .. (if won then " won" else " missed")
    local line = title
    local sign = omen(ctx.seed, v.area)
    local lantern = ""
    if sign == 0 and won and canXP and canGold then
        local pot = exp + cash
        if clean and v.zenny + pot <= 9999999 then
            exp, cash, lantern = 0, pot, " | Lantern Z"
        elseif edge and v.exp + pot <= 9999999 then
            exp, cash, lantern = pot, 0, " | Lantern EXP"
        elseif not clean and not edge then
            exp, cash, lantern = 0, 0, " | Lantern lost"
        end
        line ..= lantern
    end

    if alive and v.wounded > 0 then
        exp += 5 * v.wounded
        cash += 3
        line ..= " | Last Light"
    end
    if sign > 0 and goals[sign] then
        exp += omenXP[sign]
        cash += omenGold[sign]
        line ..= " | Omen"
    end

    local extra = ""
    if v.battle_count >= 6 then
        if roll == 1 and edge then
            exp += 16 + tier
            extra = "Blood Rose"
        elseif roll == 2 and v.turns == 3 then
            cash += 24 + tier
            extra = "Tollgate"
        elseif roll == 3 and clean then
            cash += 10 + tier
            exp += 5
            extra = "Mirror"
        elseif roll == 4 and alive and v.turns >= 5 then
            exp += 18 + tier
            extra = "Deep Vault"
        elseif roll == 5 and won and sign ~= 0 then
            exp += xp[pact]
            cash += gold[pact]
            extra = "Echo"
        elseif roll == 6 and alive and v.turns == 1 then
            cash += 30
            extra = "Ambush"
        end
    end
    local met = {
        false, v.party_count == 1 and alive, v.enemy_count == 1 and quick,
        edge and quick, clean and won, v.turns == 3 and alive, alive and v.turns >= 4,
    }
    if met[path] then
        exp += 9 + tier
        cash += 6 + tier
        extra ..= (if extra == "" then "" else " ") .. vows[path]
    end
    if heal then extra ..= (if extra == "" then "" else " ") .. "Heal" end
    if extra ~= "" then line ..= " | " .. extra end

    -- Scripted encounters and one in five field rolls carry an elite bounty.
    if v.encounter ~= 0 or (ctx.seed + v.area * 3 + v.battle_count) % 5 == 0 then
        if quick and alive then
            exp += 12 + tier * 3
            cash += 12 + tier * 4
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
    if v.battle_count >= 6 and canXP and canGold then
        if roll == 7 and edge and v.zenny + cash > 4 and v.exp + exp + 15 <= 9999999 then
            exp += 15
            cash -= 4
            line ..= " | Blood Debt"
        elseif roll == 8 and clean and v.exp + exp > 3 and v.zenny + cash + 18 <= 9999999 then
            exp -= 3
            cash += 18
            line ..= " | Bone Mint"
        end
    end
    if not canXP then exp = 0 elseif exp + v.exp > 9999999 then exp = 9999999 - v.exp end
    if not canGold then cash = 0 elseif cash + v.zenny > 9999999 then cash = 9999999 - v.zenny end
    local out: Output = {exp = exp, zenny = cash}
    if heal then out.restore_party = true end
    if ctx.permissions.message then
        local delta = " | " .. signed(exp) .. " EXP " .. signed(cash) .. " Z"
        if #line + #delta > 96 then
            line = title .. lantern .. " | " .. extra
        end
        out.message = line .. delta
    end
    return out
end

return {api_version = 1, on_session_start = start, on_area_enter = enter, on_victory = victory}
