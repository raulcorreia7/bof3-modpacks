--!strict
type Victory = {
    read area: number, read encounter: number, read battle_count: number,
    read turns: number, read wounded: number, read fallen: number,
    read party_count: number, read enemy_count: number,
    read exp: number, read zenny: number,
}
type Context = {
    read seed: number,
    read permissions: {read rewards: boolean, read message: boolean, read consumable: boolean?},
    read game: {read victory: Victory?},
}
type StartContext = {
    read seed: number,
    read permissions: {read message: boolean},
    read game: {read area: number, read world: {read battle_count: number, read battle: {read encounter: number}?}?},
}
type Output = {exp: number, zenny: number, message: string?, consumable: number?}

local healingHerb, vitamin, wisdomSeed, panacea = 3, 4, 7, 13
local firstContractBattle = 12
local maxRank = 6
local maxBonus = 1000
local maxReward = 9999999

local function bonus(pool: number, rate: number): number
    if pool <= 0 or pool >= maxReward then
        return 0
    end
    return math.min(maxBonus, maxReward - pool, math.floor(pool * rate / 100))
end

-- The base payout grows with the road fought: double rewards early, then
-- half again at battle 40 and double again at battle 80. The host still
-- caps the combined change at 1000 per pool.
local function baseRate(battleCount: number): number
    if battleCount >= 80 then
        return 200
    end
    if battleCount >= 40 then
        return 150
    end
    return 100
end

local function contractRank(battleCount: number, pressure: number): number
    local rank = (battleCount - firstContractBattle) // 8 + pressure
    return math.clamp(rank, 1, maxRank)
end

local function contractDraw(seed: number, area: number, encounter: number, battleCount: number): number
    return (17 * seed + 7 * area + 5 * encounter + 13 * battleCount) % 11
end

-- A draw below the rank, or within two of it, upgrades the contract. The
-- premium keeps doubling with rank instead of stopping at rank four.
local function stakes(battleCount: number, pressure: number, draw: number): (number, boolean, number)
    local rank = contractRank(battleCount, pressure)
    local highStakes = draw < rank + 2
    local difficulty = if highStakes then math.clamp(rank - 1, 1, 2) else 0
    local premium = if highStakes then 25 * 2 ^ (rank - 1) else 0
    return difficulty, highStakes, premium
end

local function hunt(seed: number, area: number, difficulty: number, win: Victory?): (string, string, number?)
    local assignment = (seed + area) % 3
    local noLosses = win ~= nil and win.fallen == 0
    if assignment == 0 then
        local limit = 3 - difficulty
        local goal = if limit == 1 then "1 turn, no KOs" else "1-" .. limit .. " turns, no KOs"
        local met = win ~= nil and noLosses and win.turns >= 1 and win.turns <= limit
        return "Quick Capture", goal, if met then vitamin else nil
    elseif assignment == 1 then
        local limit = 5 - difficulty
        local goal = if difficulty > 0 then "<= " .. limit .. " turns, all above half HP" else "Everyone above half HP"
        local met = win ~= nil and noLosses and win.wounded == 0 and (difficulty == 0 or win.turns <= limit)
        return "Clean Sweep", goal, if met then wisdomSeed else nil
    end
    local minimum = 4 + difficulty
    local met = win ~= nil and noLosses and win.wounded >= 1 and win.turns >= minimum
    return "Hold the Line", minimum .. "+ turns, wounded ally, no KOs", if met then healingHerb else nil
end

local function start(ctx: StartContext): {message: string}?
    local world = ctx.game.world
    if not ctx.permissions.message or not world or world.battle_count < firstContractBattle then
        return nil
    end
    local battle = world.battle
    local difficulty = 0
    if battle then
        local draw = contractDraw(ctx.seed, ctx.game.area, battle.encounter, world.battle_count)
        difficulty = stakes(world.battle_count, 0, draw)
    end
    local title, goal = hunt(ctx.seed, ctx.game.area, difficulty, nil)
    local warning = if difficulty < 2 then ". Pressure may tighten turns." else ""
    return {message = "Bounty hunt | " .. title .. " | " .. goal .. warning}
end

local function contract(seed: number, win: Victory): (string?, number?, number)
    local meaningful = win.encounter > 0 or win.enemy_count >= 3 or math.max(win.exp, win.zenny) >= 100
    if win.battle_count < firstContractBattle or not meaningful or (win.exp <= 0 and win.zenny <= 0) then
        return nil, nil, 0
    end

    local pressure = math.max(0, win.enemy_count - win.party_count)
    local draw = contractDraw(seed, win.area, win.encounter, win.battle_count)
    local difficulty, highStakes, premium = stakes(win.battle_count, pressure, draw)
    local title, goal, earned = hunt(seed, win.area, difficulty, win)
    if highStakes then
        title = "High-stakes " .. title
    end
    if earned then
        return title .. " met", if highStakes then panacea else earned, premium
    end
    return title .. " | " .. goal, nil, 0
end

local function victory(ctx: Context): Output?
    local win = ctx.game.victory
    if not win or not ctx.permissions.rewards then
        return nil
    end
    local brief, earned, premium = contract(ctx.seed, win)
    local rate = baseRate(win.battle_count) + premium
    local exp, cash = bonus(win.exp, rate), bonus(win.zenny, rate)
    local item = if ctx.permissions.consumable == true then earned else nil
    if exp == 0 and cash == 0 and item == nil then
        return nil
    end
    local output: Output = {exp = exp, zenny = cash, consumable = item}
    if ctx.permissions.message then
        local bonusLine = "Bounty | +" .. exp .. " EXP, +" .. cash .. " Zenny"
        output.message = if brief then bonusLine .. " | " .. brief else bonusLine
    end
    return output
end

return {api_version = 1, on_battle_start = start, on_victory = victory}
