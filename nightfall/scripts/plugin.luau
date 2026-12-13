--!strict
type Victory = {
    read area: number, read encounter: number, read battle_count: number, read turns: number,
    read party_count: number?, read enemy_count: number?,
    read exp: number, read zenny: number, read wounded: number, read fallen: number,
}
type Context = {
    read seed: number,
    read game: {read area: number, read victory: Victory?},
    read permissions: {
        read message: boolean, read rewards: boolean,
        read restore_party: boolean?, read consumable: boolean?, read cue: boolean?,
    },
}
type Cue = "confirm" | "cancel" | "move"
type Output = {
    message: string?, exp: number?, zenny: number?,
    restore_party: boolean?, consumable: number?, cue: Cue?,
}
type CommandContext = {
    read seed: number,
    read game: {read area: number, read world: {
        read battle_count: number, read scenario_id: number, read scenario_step: number,
        read party: {read [number]: {read hp: number}},
        read battle: {read encounter: number, read round: number,
            read enemies: {read [number]: {read hp: number, read max_hp: number}}?}?,
    }?},
    read permissions: {read fortify: boolean?, read message: boolean, read cue: boolean?},
}

local roads = {
    "Ash | Win by round 3: 2 Z for 6 EXP.",
    "Gilt | All above half HP: 2 EXP for 8 Z.",
    "Hollow | One wounded, none fallen: +8 EXP, +8 Z.",
}
local omens = {
    "Cinder Wake | Win by round 2: +8 EXP.",
    "Iron Choir | No falls: +10 Z.",
    "Thorn Veil | Survivor at half HP or less: +6 EXP, +6 Z.",
    "Drowned Bell | Win in rounds 3-5: +9 EXP.",
    "Glass Chapel | All above half HP: +12 Z.",
    "Long Vigil | Reach round 4: +7 EXP, +10 Z.",
}
local pacts = {"Swift Fang", "Hold Fast", "Red Thread", "Third Bell", "Dawn Guard", "Long Watch"}
local xp = {8, 5, 6, 9, 4, 7}
local gold = {4, 8, 6, 5, 12, 10}
local omenXP = {8, 0, 6, 9, 0, 7}
local omenGold = {0, 10, 6, 0, 12, 10}
local cap, deltaCap = 9999999, 1000
local eliteNames = {"Ravenous", "Armored", "Dire"}

local vows = {"", "Lone Wolf", "Duel", "Red Tide", "Unbroken", "Hourglass", "Pilgrim"}
local function vow(seed: number): number
    return seed % 21 // 3 + 1
end

local function shrine(seed: number, area: number): boolean
    return (seed + area * 7) % 9 == 0
end

local function speak(ctx: Context, line: string): Output?
    return if ctx.permissions.message then {message = line} else nil
end

local function start(ctx: Context): Output?
    local name = vows[vow(ctx.seed)]
    return speak(ctx, "Nightfall | " .. roads[ctx.seed % 3 + 1] .. (if name == "" then "" else " | " .. name))
end

local function omen(seed: number, area: number): number
    local roll = (seed * 37 + area * 71 + (area % 97) * (area % 97) % 97) % 997
    return if roll % 8 == 0 then 0 else roll % 6 + 1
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

local function fits(pool: number, delta: number): boolean
    return math.abs(delta) <= deltaCap and pool + delta >= 1 and pool + delta <= cap
end

local function bounded(pool: number, delta: number): number
    return math.clamp(delta, math.max(-deltaCap, 1 - pool), math.min(deltaCap, cap - pool))
end

local function commands(ctx: CommandContext): {fortify: number, message: string?, cue: Cue?}?
    local world = ctx.game.world
    if ctx.permissions.fortify ~= true or not world then return nil end
    local count, battle = world.battle_count, world.battle
    -- Keep the opening scripts at retail HP.
    if count < 1 or not battle or battle.round > 1 or (battle.encounter ~= 0 and count <= 2) then
        return nil
    end

    local living = 0
    for _, member in world.party do
        if member.hp > 0 then living += 1 end
    end
    if living == 0 then return nil end

    local story = 3 * world.scenario_id + world.scenario_step
    local encounter = battle.encounter
    local roll = (13 * ctx.seed + 17 * ctx.game.area + 7 * encounter + 11 * count + 5 * story) % 19
    if roll >= math.min(8, 2 + count // 24 + living - 1) then return nil end

    local variant = (ctx.seed + story + encounter + living) % 3 + 1
    local stage = math.min(4, (count + 3 * (living - 1) + (if encounter ~= 0 then 8 else 0)) // 24)
    local bonus = math.min(100, (4 + 4 * variant) * 2 ^ stage)
    return {
        fortify = bonus,
        message = if ctx.permissions.message then eliteNames[variant] .. " elite | +" .. bonus .. "% enemy HP" else nil,
        cue = if ctx.permissions.cue == true then "move" else nil,
    }
end

local function roundNotice(ctx: CommandContext): Output?
    local world = ctx.game.world
    local battle = world and world.battle
    local show, sound = ctx.permissions.message, ctx.permissions.cue
    if not battle or not battle.enemies or not (show or sound) then return nil end
    local late = battle.round == 5
    if not late and battle.round ~= 3 then return nil end

    for _, foe in battle.enemies do
        if foe.hp > 0 and foe.max_hp > 0
            and (if late then foe.hp * 2 >= foe.max_hp else foe.hp * 4 <= foe.max_hp) then
            local text = if late then "Foe still at 50% HP or more. Check your AP."
                else "Foe at 25% HP or less. Focus attacks."
            return {
                message = if show then text else nil,
                cue = if sound then (if late then "cancel" else "move") else nil,
            }
        end
    end
    return nil
end

local function victory(ctx: Context): Output?
    local v = ctx.game.victory
    if not v then return nil end
    local canXP = v.exp > 0 and v.exp <= cap
    local canGold = v.zenny > 0 and v.zenny <= cap
    if not canXP and not canGold then return nil end

    local count = v.battle_count
    local alive = v.fallen == 0
    local quick = v.turns >= 1 and v.turns <= 3
    local clean = alive and v.wounded == 0
    local edge = alive and v.wounded == 1
    local path = vow(ctx.seed)
    local roll = (ctx.seed * 13 + v.area * 17 + v.encounter * 7 + count * 11) % 19
    local event = if count >= 6 then roll else -1
    local paid = (if canXP then v.exp else 0) + (if canGold then v.zenny else 0)
    local heat = math.max(0, count + 2 * math.floor(math.sqrt(paid)) - 16) * (2 + roll % 5)
    local doubling = math.min(6, heat // 200)
    local fraction = if doubling < 6 then heat % 200 else 0
    local multiplier = 2 ^ doubling * (200 + fraction)
    local function scale(amount: number): number
        return amount * multiplier // 200
    end

    local spring = shrine(ctx.seed, v.area) or event == 0
    local refuge = spring or (path == 7 and v.turns >= 4)
    local heal = ctx.permissions.restore_party == true and refuge and alive and v.wounded > 0
    local goals = {
        v.turns == 1 or v.turns == 2, alive, v.wounded > 0,
        v.turns >= 3 and v.turns <= 5, clean, v.turns >= 4,
    }
    local pact = (ctx.seed + 5 * v.area + count) % 6 + 1
    local won = goals[pact]
    local pactXP, pactGold = scale(xp[pact]), scale(gold[pact])
    local exp = if won then pactXP else 0
    local cash = if won then pactGold else 0
    local function award(xp: number, gold: number)
        exp += scale(xp)
        cash += scale(gold)
    end
    local title = pacts[pact] .. (if won then " won" else " missed")
    local line = title
    local sign = omen(ctx.seed, v.area)
    local lantern, lanternZ = "", false
    if sign == 0 and won and canXP and canGold then
        local pot = exp + cash
        if clean and fits(v.zenny, pot) then
            exp, cash, lantern, lanternZ = 0, pot, " | Lantern Z", true
        elseif edge and fits(v.exp, pot) then
            exp, cash, lantern = pot, 0, " | Lantern EXP"
        elseif not clean and not edge then
            exp, cash, lantern = 0, 0, " | Lantern lost"
        end
        line ..= lantern
    end

    if alive and v.wounded > 0 then
        award(5 * v.wounded, 3)
        line ..= " | Last Light"
    end
    if sign > 0 and goals[sign] then
        award(omenXP[sign], omenGold[sign])
        line ..= " | Omen"
    end

    local extra = ""
    local item: number?
    local cue: Cue?
    if event == 1 and edge then
        exp += scale(16)
        extra, item = "Blood Rose", 4
    elseif event == 2 and v.turns == 3 then
        cash += scale(24)
        extra = "Tollgate"
    elseif event == 3 and clean then
        award(5, 10)
        extra = "Mirror"
    elseif event == 4 and alive and v.turns >= 5 then
        exp += scale(18)
        extra, item, cue = "Deep Vault", 7, "confirm"
    elseif event == 5 and won and sign ~= 0 then
        exp += pactXP
        cash += pactGold
        extra, item, cue = "Echo", 13, "confirm"
    elseif event == 6 and alive and v.turns == 1 then
        cash += scale(30)
        extra, item, cue = "Ambush", 10, "move"
    elseif event == 9 or (event == 10 and heat >= 100) or (event == 11 and heat >= 400) then
        local deadline = 3 - (ctx.seed + v.area + 2 * v.encounter + count) % 3
        if alive and v.turns >= 1 and v.turns <= deadline then
            award(12, 12)
            extra, cue = "Jackal won", "confirm"
        elseif canGold and v.zenny > 1 then
            cash -= math.min(scale(6), v.zenny - 1)
            extra, cue = "Jackal toll", "cancel"
        elseif canXP and v.exp > 1 then
            exp -= math.min(scale(6), v.exp - 1)
            extra, cue = "Jackal toll", "cancel"
        else
            extra = "Jackal missed"
        end
    end
    local met = {
        false, v.party_count == 1 and alive, v.enemy_count == 1 and quick,
        edge and quick, clean and won, v.turns == 3 and alive, alive and v.turns >= 4,
    }
    if met[path] then
        award(9, 6)
        extra ..= (if extra == "" then "" else " ") .. vows[path]
    end
    if heal then extra ..= (if extra == "" then "" else " ") .. "Heal" end
    if extra ~= "" then line ..= " | " .. extra end

    if v.encounter ~= 0 or (ctx.seed + v.area * 3 + count) % 5 == 0 then
        if quick and alive then
            award(12, 12)
            if lanternZ then item = item or 3 end
            line ..= " | Elite won"
        else
            line ..= " | Elite missed"
        end
    end

    local road = ctx.seed % 3
    if road == 2 and edge then
        award(8, 8)
        line ..= " | Hollow"
    end
    if canXP and canGold then
        local function trade(name: string, dx: number, dz: number)
            if fits(v.exp, exp + dx) and fits(v.zenny, cash + dz) then
                exp, cash, line = exp + dx, cash + dz, line .. " | " .. name
            end
        end
        local fee = scale(2)
        if road == 0 and quick and v.zenny > fee then
            trade("Ash", scale(6), -fee)
        elseif road == 1 and clean and v.exp > fee then
            trade("Gilt", -fee, scale(8))
        end
        if event == 7 and edge then
            trade("Blood Debt", scale(15), -scale(4))
        elseif event == 8 and clean then
            trade("Bone Mint", -scale(3), scale(18))
        end
    end
    local loot = if ctx.permissions.consumable == true and alive then item else nil
    local out: Output = {consumable = loot}
    if heal then out.restore_party = true end
    if ctx.permissions.cue == true then out.cue = cue end
    if not ctx.permissions.rewards then
        return if heal or loot or out.cue then out else nil
    end
    exp = if canXP then bounded(v.exp, exp) else 0
    cash = if canGold then bounded(v.zenny, cash) else 0
    out.exp, out.zenny = exp, cash
    if ctx.permissions.message then
        local delta = " | " .. signed(exp) .. " EXP " .. signed(cash) .. " Z"
        if #line + #delta > 96 then
            line = title .. lantern .. " | " .. extra
        end
        out.message = line .. delta
    end
    return out
end

return {
    api_version = 1, on_session_start = start, on_area_enter = enter,
    on_battle_commands = commands, on_battle_round = roundNotice, on_victory = victory,
}
