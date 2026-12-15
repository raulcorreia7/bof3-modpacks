local NO_MASTER = 255

local function setting(key, fallback)
    if mod and mod.settings then
        return mod.settings.get(key)
    end
    if mods.settings and mods.settings[key] ~= nil then
        return mods.settings[key]
    end
    return fallback
end

mods.filter("party.level_up", function(value, character)
    if not setting("floor_growth", true) or value >= 1 then
        return value
    end
    if character < 0 or character >= 7 then
        return value
    end
    local ok, member = pcall(party.get, character)
    if ok and member and member.master ~= NO_MASTER then
        return 1
    end
    return value
end)

mods.filter("party.master_levels", function(value)
    if value <= 1 then
        return value
    end
    local pace = setting("lesson_pace", "faster")
    if pace == "brisk" then
        return math.max(1, math.floor((value + 1) / 2))
    elseif pace == "faster" then
        return math.max(1, value - 1)
    end
    return value
end)

mods.filter("party.master_teach_again", function(value)
    if setting("teach_all", true) then
        return 1
    end
    return value
end)

mods.filter("battle.learn_chance", function(value)
    local boost = setting("examine_boost", "2x")
    if boost == "4x" then
        return math.clamp(math.floor((value + 3) / 4), 1, 255)
    elseif boost == "2x" then
        return math.clamp(math.floor((value + 1) / 2), 1, 255)
    end
    return math.clamp(value, 1, 255)
end)

mods.on("party.skill_learned", function()
    if setting("notify", true) then
        game.message("Master Guard | New skill learned!")
    end
end)
