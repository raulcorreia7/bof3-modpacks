local WISDOM_SEED = 7
local MAX_STAKE = 1000
local MAX_REWARD = 9999999

local function stake(pool, percent)
    if percent == 0 or pool <= 0 or pool > MAX_REWARD then
        return pool
    end
    local magnitude = math.clamp(math.floor(pool * math.abs(percent) / 100), 1, MAX_STAKE)
    if percent < 0 then
        return math.max(1, pool - magnitude)
    end
    return math.min(MAX_REWARD, pool + magnitude)
end

mods.on("field.area_enter", function(area)
    local roll = mods.rng(1, 6)
    mods.storage.die = roll
    game.message("Wildcard | Die " .. roll .. " + turns + wounds + 2 per KO. Hit 7.")
end)

local function rates()
    local win = game.victory()
    local die = mods.storage.die or 3
    local score = die + win.turns + win.wounded + 2 * win.fallen
    if score == 7 then
        return 100, 100, score, "Lucky seven"
    elseif score > 10 then
        return -25, -25, score, "Bust"
    elseif score > 7 then
        return 25, -10, score, "Scholar"
    end
    return -10, 25, score, "Pickpocket"
end

mods.filter("reward.exp", function(value, source)
    if source ~= 0 then
        return value
    end
    local exp_rate = rates()
    return stake(value, exp_rate)
end)

mods.filter("reward.zenny", function(value, source)
    if source ~= 0 then
        return value
    end
    local _, zenny_rate = rates()
    return stake(value, zenny_rate)
end)

mods.on("battle.end", function(result)
    if result ~= 1 then
        return
    end
    local win = game.victory()
    local _, _, score, face = rates()
    if score == 7 and win.wounded == 0 and win.fallen == 0 then
        inventory.grant(0, WISDOM_SEED, 1)
    end
    game.message("Wildcard | " .. score .. " " .. face)
end)
