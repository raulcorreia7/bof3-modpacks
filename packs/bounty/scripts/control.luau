local HEALING_HERB = 3
local VITAMIN = 4
local WISDOM_SEED = 7
local PANACEA = 13
local FIRST_BATTLE = 12
local MAX_BONUS = 1000
local MAX_REWARD = 9999999

local function base_rate(battles)
    if battles >= 80 then
        return 200
    elseif battles >= 40 then
        return 150
    end
    return 100
end

local function scale_pool(pool, rate)
    if pool <= 0 or pool >= MAX_REWARD then
        return pool
    end
    local extra = math.min(MAX_BONUS, MAX_REWARD - pool, math.floor(pool * rate / 100))
    return pool + extra
end

mods.on("field.area_enter", function(area)
    mods.storage.area = area
end)

mods.on("battle.before", function(encounter)
    mods.storage.encounter = encounter
    local assignment = mods.rng(0, 2)
    mods.storage.assignment = assignment
    local titles = { [0] = "Quick Capture", [1] = "Clean Sweep", [2] = "Hold the Line" }
    game.message("Bounty hunt | " .. titles[assignment])
end)

mods.filter("reward.exp", function(value, source)
    if source ~= 0 then
        return value
    end
    local win = game.victory()
    if win.battle_count < FIRST_BATTLE then
        return value
    end
    return scale_pool(value, base_rate(win.battle_count))
end)

mods.filter("reward.zenny", function(value, source)
    if source ~= 0 then
        return value
    end
    local win = game.victory()
    if win.battle_count < FIRST_BATTLE then
        return value
    end
    return scale_pool(value, base_rate(win.battle_count))
end)

mods.on("battle.end", function(result)
    if result ~= 1 then
        return
    end
    local win = game.victory()
    if win.battle_count < FIRST_BATTLE or win.fallen > 0 then
        return
    end
    local assignment = mods.storage.assignment or 0
    if assignment == 0 and win.turns >= 1 and win.turns <= 3 then
        inventory.grant(0, VITAMIN, 1)
        game.message("Bounty | Quick Capture met")
    elseif assignment == 1 and win.wounded == 0 then
        inventory.grant(0, WISDOM_SEED, 1)
        game.message("Bounty | Clean Sweep met")
    elseif assignment == 2 and win.wounded >= 1 and win.turns >= 4 then
        inventory.grant(0, if win.enemy_count >= 3 then PANACEA else HEALING_HERB, 1)
        game.message("Bounty | Hold the Line met")
    end
end)
