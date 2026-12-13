--!strict
-- Enhanced v1 starts a fresh VM for every hook.
type Victory = {
    read encounter: number,
    read battle_count: number,
    read turns: number,
    read wounded: number,
    read fallen: number,
    read exp: number,
    read zenny: number,
    read enemy_count: number,
}
type Context = {
    read seed: number,
    read game: {read area: number, read fast_forward: boolean, read victory: Victory?},
    read permissions: {read message: boolean, read consumable: boolean?, read rewards: boolean},
}
type Output = {message: string?, consumable: number?, zenny: number?}

local function say(ctx: Context, text: string?, item: number?): Output?
    if ctx.permissions.message and text then
        return {message = "Teepo - " .. text, consumable = item}
    end
    return if item then {consumable = item} else nil
end

local function start(ctx: Context): Output?
    return say(ctx, "I'll keep watch. You lead.")
end

-- Area IDs from area/map.h. A return visit alone cannot tell us the party's age.
local places: {[number]: string} = {
    [1] = "Back in Dauna, all grown up. Check your gear before you go deeper.",
    [3] = "Bunyan's place. Think about who could use a master before they level up.",
    [4] = "The mine's a maze. Look back at each turn so you know the way out.",
    [7] = "Stock up in McNeil. A few spare Herbs beat a long walk back.",
    [23] = "On Mt. Glaus, leave enough AP for the trip back down.",
    [26] = "At the manor, watch the patrols before you move.",
    [27] = "Check the side rooms. A grand entrance is rarely the only way in.",
    [56] = "These halls look alike. Pick a landmark before you take the next turn.",
    [82] = "Before you climb, keep a separate save to come back to.",
    [150] = "An oasis. Take your time here and check your water before leaving.",
    [189] = "Travel by night. Keep an eye on the stars and your water.",
    [193] = "Fill up on water before the desert. A wrong turn can cost us.",
}

type Patrol = {hint: string, foes: number, rounds: number, item: number, reward: string}
local lighthouse: Patrol = {
    hint = "Lighthouse drill: beat 3+ foes within 4 rounds. Keep everyone above half HP.",
    foes = 3, rounds = 4, item = 4, reward = "Good lighthouse sweep. A Vitamin, if you have room.",
}
local tidalCaves: Patrol = {
    hint = "Tidal Caves drill: beat 2+ foes within 2 rounds. Keep everyone above half HP.",
    foes = 2, rounds = 2, item = 13, reward = "We cleared them before the tide. A Panacea, if you have room.",
}
local patrols: {[number]: Patrol?} = {[77] = lighthouse, [106] = tidalCaves, [107] = tidalCaves}

local function supplies(ctx: Context, win: Victory, patrol: Patrol): Output?
    local tier = math.min(4, math.floor(win.battle_count / 20))
    local base = 1 + (ctx.seed + ctx.game.area + win.enemy_count) % 3
    local bonus = 0
    if ctx.permissions.rewards and win.zenny > 0 then
        bonus = math.clamp(9999999 - win.zenny, 0, base * 2 ^ tier)
    end
    local item = if ctx.permissions.consumable then patrol.item else nil
    if bonus == 0 and not item then
        return nil
    end
    local line = if item then patrol.reward else "Good work on that scout drill."
    if bonus > 0 then line ..= " | +" .. bonus .. " Z" end
    local result = say(ctx, line, item) or {} :: Output
    result.zenny = if bonus > 0 then bonus else nil
    return result
end

local function enter(ctx: Context): Output?
    local area = ctx.game.area
    if area == 30 or area == 89 or area == 129 then
        if ctx.game.fast_forward then
            return say(ctx, "Slow down before you cast. Watch the line.")
        end
        return say(ctx, "Try changing the lure before you give up on a fishing spot.")
    end
    local patrol = patrols[area]
    return say(ctx, if patrol then patrol.hint else places[area])
end

local tips = {
    "Try Examine on an enemy with a skill you want to learn.",
    "Check the formation. Who do you want taking the next hit?",
    "Keep some AP in reserve. We can finish a weak foe with a normal attack.",
    "Check the spoils. Did we find anything worth equipping?",
}

local function victory(ctx: Context): Output?
    local win = ctx.game.victory
    -- Stay quiet after Dragon Lord and Myria. No party or story flags are exposed.
    if not win or win.encounter == 52 or win.encounter == 55 then
        return nil
    end
    if win.fallen > 0 then
        return say(ctx, "Someone went down. Check their max HP and find a place to rest.")
    end
    if win.wounded > 1 then
        return say(ctx, "More than one of us is hurting. Heal up before we move.")
    end
    if win.wounded == 1 then
        return say(ctx, "One ally's at half HP or less. Patch them up before the next fight.")
    end
    if win.encounter == 2 then
        return say(ctx, "Don't spend all your AP chasing the Nue. Check your recovery items.")
    end
    if win.encounter ~= 0 then
        return nil
    end
    local patrol = patrols[ctx.game.area]
    if patrol and (win.exp > 0 or win.zenny > 0)
        and win.enemy_count >= patrol.foes and win.turns >= 1 and win.turns <= patrol.rounds
    then
        local result = supplies(ctx, win, patrol)
        if result then return result end
    end
    if win.turns >= 6 then
        return say(ctx, "That took a while. Focus on one target to cut down incoming attacks.")
    end
    -- Keep routine victories quiet most of the time. This works across save restores.
    if win.battle_count % 3 ~= 0 then
        return nil
    end
    local index = (ctx.seed + win.battle_count + ctx.game.area) % #tips + 1
    return say(ctx, tips[index])
end

return {
    api_version = 1,
    on_session_start = start,
    on_area_enter = enter,
    on_victory = victory,
}
