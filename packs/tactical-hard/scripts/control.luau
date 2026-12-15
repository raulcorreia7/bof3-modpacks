local DAMAGE_CAP = 19999
local HP_CAP = 2999
local MAX_REWARD = 9999999

mods.cap("damage", DAMAGE_CAP)
mods.cap("hp", HP_CAP)

local function setting(key, fallback)
    if mod and mod.settings then
        return mod.settings.get(key)
    end
    if mods.settings and mods.settings[key] ~= nil then
        return mods.settings[key]
    end
    return fallback
end

local function is_brutal()
    return setting("tier", "tactical") == "brutal"
end

local function scale_stat(value, pct, ceiling)
    if value <= 0 then
        return value
    end
    return math.clamp(math.floor((value * pct + 50) / 100), 1, ceiling)
end

mods.on("battle.start", function()
    local state = game.battle.state()
    if not state.active or state.enemy_count <= 0 then
        return
    end
    local hp_pct = setting("enemy_hp_pct", 130)
    local stat_pct = if is_brutal() then 120 else 110
    for i = 0, state.enemy_count - 1 do
        local slot = 3 + i
        local ok, enemy = pcall(game.battle.get, slot)
        if ok and enemy and enemy.hp > 0 and enemy.max_hp > 0 then
            local max_hp = scale_stat(enemy.max_hp, hp_pct, 65535)
            local hp = scale_stat(enemy.hp, hp_pct, max_hp)
            game.battle.patch(slot, {
                max_hp = max_hp,
                hp = hp,
                power = scale_stat(enemy.power, stat_pct, 999),
                intelligence = scale_stat(enemy.intelligence, stat_pct, 999),
                agility = scale_stat(enemy.agility, stat_pct, 999),
            })
        end
    end
    if state.boss ~= 0 then
        local label = if is_brutal() then "Brutal" else "Tactical"
        game.message("Tactical Hard | " .. label .. " boss encounter.")
    end
end)

mods.filter("battle.damage", function(value, attacker, target)
    if value <= 0 then
        return value
    end
    local brutal = is_brutal()
    if attacker >= 3 and target < 3 then
        local pct = if brutal then 135 else 120
        return math.clamp(math.floor((value * pct + 50) / 100), 1, DAMAGE_CAP)
    elseif attacker < 3 and target >= 3 then
        local pct = if brutal then 85 else 90
        return math.clamp(math.floor((value * pct + 50) / 100), 1, DAMAGE_CAP)
    end
    return value
end)

mods.filter("battle.crit_chance", function(value, battler, reprisal)
    local brutal = is_brutal()
    if battler >= 3 and reprisal == 0 then
        return math.clamp(value + (if brutal then 10 else 5), 0, 100)
    elseif battler < 3 and reprisal == 1 then
        return math.clamp(value + (if brutal then 12 else 8), 0, 100)
    end
    return math.clamp(value, 0, 100)
end)

mods.filter("battle.escape_chance", function(value, attempts)
    if attempts == 0 and value > 0 then
        local num = if is_brutal() then 2 else 3
        return math.clamp(math.floor((value * num) / 4), 0, 64)
    end
    return math.clamp(value, 0, 64)
end)

mods.filter("reward.zenny", function(value, source)
    if source ~= 0 or value <= 0 or not setting("tactical_rewards", true) then
        return value
    end
    local pct = if is_brutal() then 140 else 125
    return math.min(math.floor((value * pct + 50) / 100), MAX_REWARD)
end)

mods.filter("reward.exp", function(value, source)
    if source ~= 0 or value <= 0 or not setting("tactical_rewards", true) then
        return value
    end
    local win = game.victory()
    if win.fallen > 0 then
        return value
    end
    local pct = if is_brutal() then 125 else 115
    return math.min(math.floor((value * pct + 50) / 100), MAX_REWARD)
end)

mods.filter("battle.drop_chance", function(value)
    if value <= 0 or not setting("tactical_rewards", true) then
        return math.clamp(value, 0, 255)
    end
    local pct = if is_brutal() then 140 else 125
    return math.clamp(math.floor((value * pct + 50) / 100), 0, 255)
end)
