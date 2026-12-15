local MAX_CHAIN, MAX_REWARD = 5, 9999999

local function num(key)
    local v = mods.storage[key]
    return if type(v) == "number" then v else 0
end

local function notify_on()
    if mod and mod.settings then return mod.settings.get("notify") end
    return if mods.settings and mods.settings.notify ~= nil then mods.settings.notify else true
end

local function scale_reward(value, source)
    local chain = num("chain")
    if source ~= 0 or value <= 0 or chain <= 0 then return value end
    return math.min(math.floor((value * (100 + chain * 10) + 50) / 100), MAX_REWARD)
end

mods.on("game.new_game", function()
    mods.storage.chain, mods.storage.drop_pity = 0, 0
    mods.storage.steal_pity, mods.storage.learn_pity = 0, 0
end)
mods.on("party.rest", function()
    if num("chain") > 0 and notify_on() then game.message("Battle Chain | Reset after rest.") end
    mods.storage.chain = 0
end)
mods.on("party.skill_learned", function() mods.storage.learn_pity = 0 end)
mods.on("battle.end", function(result)
    if result == 1 then
        local chain = math.min(MAX_CHAIN, num("chain") + 1)
        mods.storage.chain = chain
        if notify_on() and (chain == 1 or chain == 3 or chain == MAX_CHAIN) then
            game.message("Battle Chain | Streak " .. chain .. " (1." .. chain .. "x).")
        end
    else
        mods.storage.chain = 0
    end
end)

mods.filter("reward.exp", scale_reward)
mods.filter("reward.zenny", scale_reward)
mods.filter("reward.item_count", function(value, source)
    if value > 0 and source == 0 then mods.storage.drop_pity = 0
    elseif value > 0 and source == 11 then mods.storage.steal_pity = 0 end
    return value
end)
mods.filter("battle.drop_chance", function(value)
    if value <= 0 then return 0 end
    local pity = num("drop_pity")
    mods.storage.drop_pity = math.min(10, pity + 1)
    local pct = 100 + num("chain") * 10 + pity * 20
    return math.clamp(math.floor((value * pct + 50) / 100) + pity * 4, 0, 255)
end)
mods.filter("battle.steal_chance", function(value)
    if value <= 0 then return 0 end
    local pity = num("steal_pity")
    mods.storage.steal_pity = math.min(8, pity + 1)
    return math.clamp(math.floor((value * (100 + pity * 20) + 50) / 100) + pity * 12, 0, 256)
end)
mods.filter("battle.learn_chance", function(value)
    if value <= 1 then return 1 end
    local pity = num("learn_pity")
    mods.storage.learn_pity = math.min(8, pity + 1)
    return math.clamp(math.floor((value * 100) / (100 + pity * 35)) - math.floor(pity / 2), 1, 255)
end)
