--!strict
type Victory = {
    read area: number, read turns: number, read wounded: number, read fallen: number,
    read exp: number, read zenny: number, read battle_count: number, read encounter: number,
    read party_count: number, read enemy_count: number,
}
type Context = {
    read seed: number,
    read game: {read area: number, read victory: Victory?},
    read permissions: {read rewards: boolean, read message: boolean, read consumable: boolean?},
}
type Output = {message: string?, exp: number?, zenny: number?, consumable: number?}

local healingHerb, wisdomSeed, panacea = 3, 7, 13
local firstRaisedBattle = 8
local maxExponent = 4
local maxStake = 1000
local maxReward = 9999999
local maxLossRate = 90

local function die(seed: number, area: number): number
    return ((seed % 65521 * 37 + area * 71 + area * area * 18) % 65521) % 6 + 1
end

local function enter(ctx: Context): Output?
    if not ctx.permissions.message then
        return nil
    end
    local roll = die(ctx.seed, ctx.game.area)
    return {message = "Wildcard | Die " .. roll .. " + turns + wounds + 2 per KO. Hit 7. Stakes rise from battle 8."}
end

local function stake(pool: number, percent: number): number
    if percent == 0 or pool <= 0 or pool > maxReward then
        return 0
    end
    local product = pool * (if percent < 0 then -percent else percent)
    local magnitude = (product - product % 100) / 100
    if magnitude < 1 then
        magnitude = 1
    elseif magnitude > maxStake then
        magnitude = maxStake
    end
    if percent < 0 then
        return if magnitude >= pool then 1 - pool else -magnitude
    end
    return math.min(magnitude, maxReward - pool)
end

local function signed(n: number): string
    return (if n < 0 then "" else "+") .. n
end

local function escalation(heat: number): number
    return 2 ^ math.clamp(heat, 0, maxExponent) - 1
end

local function allInHand(score: number, heat: number, clean: boolean): (string, number, number, number?)
    local growth = escalation(heat)
    if score == 7 then
        local rate = 225 + 20 * growth
        return "Lucky seven", rate, rate, if clean then panacea else nil
    end
    local penalty = math.min(maxLossRate, 60 + 4 * growth)
    return "Bust", -penalty, -penalty, nil
end

local function hand(score: number, win: Victory, raised: boolean, heat: number): (string, number, number, number?)
    local extra = if raised then 20 * escalation(heat - 1) else 0
    local loss = if raised then math.min(65, 20 + extra // 4) else 10
    if score == 7 then
        local item = if raised and win.wounded == 0 and win.fallen == 0 then wisdomSeed else nil
        local rate = if raised then 150 + extra else 100
        return "Lucky seven", rate, rate, item
    elseif score == 8 and raised and win.wounded == 1 and win.fallen == 0 then
        return "Insurance", 35 + extra, 0, healingHerb
    elseif score > 10 then
        local rate = if raised then -math.min(maxLossRate, 50 + extra // 4) else -25
        return "Bust", rate, rate, nil
    elseif score > 7 then
        return "Scholar", if raised then 50 + extra else 25, -loss, nil
    end
    return "Pickpocket", -loss, if raised then 50 + extra else 25, nil
end

local function resolveHand(seed: number, win: Victory, score: number): (string, string, number, number, number?)
    local pressure = math.max(0, win.enemy_count - win.party_count)
    local stage = math.clamp((win.battle_count - firstRaisedBattle) // 8, 0, 6)
    local heat = stage + math.min(4, pressure)
    local draw = (17 * seed + 31 * win.area + 13 * win.encounter + 19 * win.battle_count) % 12
    if win.battle_count >= firstRaisedBattle and draw < 1 + stage // 2 + math.min(2, pressure) then
        local face, exp, cash, item = allInHand(score, heat, win.wounded == 0 and win.fallen == 0)
        return face, " | All in", exp, cash, item
    end
    local raised = win.battle_count >= firstRaisedBattle and pressure > 0
    local face, exp, cash, item = hand(score, win, raised, heat)
    return face, if raised then " | Raised" else "", exp, cash, item
end

local function victory(ctx: Context): Output?
    local win = ctx.game.victory
    if not win or not ctx.permissions.rewards or (win.exp <= 0 and win.zenny <= 0) then
        return nil
    end
    local score = die(ctx.seed, win.area) + win.turns + win.wounded + 2 * win.fallen
    local face, stakes, expRate, cashRate, earned = resolveHand(ctx.seed, win, score)
    local item = if ctx.permissions.consumable == true then earned else nil
    local exp, cash = stake(win.exp, expRate), stake(win.zenny, cashRate)
    if exp == 0 and cash == 0 and item == nil then
        return nil
    end
    local out: Output = {exp = exp, zenny = cash, consumable = item}
    if ctx.permissions.message then
        out.message = "Wildcard | " .. score .. " " .. face .. stakes
            .. " | " .. signed(exp) .. " EXP, " .. signed(cash) .. " Zenny"
    end
    return out
end

return {api_version = 1, on_area_enter = enter, on_victory = victory}
