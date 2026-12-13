--!strict
-- Enhanced v1 starts a fresh VM for every hook. Only messages leave this file.
type Victory = {
    read encounter: number,
    read battle_count: number,
    read turns: number,
    read wounded: number,
    read fallen: number,
}
type Context = {
    read seed: number,
    read game: {read area: number, read fast_forward: boolean, read victory: Victory?},
    read permissions: {read message: boolean},
}
type Output = {message: string}

local function say(ctx: Context, text: string?): Output?
    if not ctx.permissions.message or not text then
        return nil
    end
    return {message = "Teepo - " .. text}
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
    [77] = "Take the lighthouse one floor at a time. Check your supplies.",
    [82] = "Before you climb, keep a separate save to come back to.",
    [150] = "An oasis. Take your time here and check your water before leaving.",
    [189] = "Travel by night. Keep an eye on the stars and your water.",
    [193] = "Fill up on water before the desert. A wrong turn can cost us.",
}

local function enter(ctx: Context): Output?
    local area = ctx.game.area
    if area == 30 or area == 89 or area == 129 then
        if ctx.game.fast_forward then
            return say(ctx, "Slow down before you cast. Watch the line.")
        end
        return say(ctx, "Try changing the lure before you give up on a fishing spot.")
    end
    return say(ctx, places[area])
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
