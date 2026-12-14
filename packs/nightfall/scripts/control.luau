local HEALING_HERB = 3
local MAX_REWARD = 9999999

local omens = {
    "Cinder Wake | Win by round 2: +8 EXP.",
    "Iron Choir | No falls: +10 Z.",
    "Thorn Veil | Survivor at half HP or less: +6 EXP, +6 Z.",
    "Drowned Bell | Win in rounds 3-5: +9 EXP.",
    "Glass Chapel | All above half HP: +12 Z.",
    "Long Vigil | Reach round 4: +7 EXP, +10 Z.",
}

mods.on("field.area_enter", function(area)
    local sign = mods.rng(1, #omens)
    mods.storage.omen = sign
    local shrine = mods.rng(1, 9) == 1
    mods.storage.shrine = shrine
    game.message("Nightfall | " .. omens[sign] .. (if shrine then " | Moonwell" else ""))
    if shrine then
        party.restore(100, 100)
        game.cue("confirm")
    end
end)

mods.filter("reward.exp", function(value, source)
    if source ~= 0 or value <= 0 then
        return value
    end
    local win = game.victory()
    local road = mods.settings.road or "ash"
    local bonus = 0
    if road == "ash" and win.turns <= 3 then
        bonus += 6
    elseif road == "hollow" and win.fallen == 0 and win.wounded == 1 then
        bonus += 8
    end
    local sign = mods.storage.omen or 1
    if sign == 1 and win.turns <= 2 then
        bonus += 8
    elseif sign == 3 and win.wounded >= 1 then
        bonus += 6
    elseif sign == 4 and win.turns >= 3 and win.turns <= 5 then
        bonus += 9
    elseif sign == 6 and win.turns >= 4 then
        bonus += 7
    end
    return math.min(MAX_REWARD, value + bonus)
end)

mods.filter("reward.zenny", function(value, source)
    if source ~= 0 or value <= 0 then
        return value
    end
    local win = game.victory()
    local road = mods.settings.road or "ash"
    local bonus = 0
    if road == "gilt" and win.wounded == 0 and win.fallen == 0 then
        bonus += 8
    elseif road == "hollow" and win.fallen == 0 and win.wounded == 1 then
        bonus += 8
    end
    local sign = mods.storage.omen or 1
    if sign == 2 and win.fallen == 0 then
        bonus += 10
    elseif sign == 3 and win.wounded >= 1 then
        bonus += 6
    elseif sign == 5 and win.wounded == 0 and win.fallen == 0 then
        bonus += 12
    elseif sign == 6 and win.turns >= 4 then
        bonus += 10
    end
    return math.min(MAX_REWARD, value + bonus)
end)

mods.on("battle.end", function(result)
    if result ~= 1 then
        return
    end
    local win = game.victory()
    if win.fallen == 0 and win.turns <= 2 then
        inventory.grant(0, HEALING_HERB, 1)
        game.cue("confirm")
    end
end)
