local AFFIXES = {
    {name = "Vanguard", hint = "Armored", hp = 145, pwr = 115, def = 125, int = 100, agl = 100, exp = 150, zen = 140, dr = 1, sr = 0, crit = 6, rep = 8},
    {name = "Blazing", hint = "Weak Frost", hp = 130, pwr = 115, def = 105, int = 120, agl = 105, exp = 145, zen = 135, dr = 1, sr = 0, res = "fire", weak = "frost"},
    {name = "Glacial", hint = "Weak Fire", hp = 140, pwr = 105, def = 120, int = 115, agl = 100, exp = 145, zen = 135, dr = 1, sr = 0, res = "frost", weak = "fire"},
    {name = "Volt", hint = "Weak Earth", hp = 125, pwr = 110, def = 100, int = 120, agl = 115, exp = 150, zen = 140, dr = 1, sr = 0, res = "electric", weak = "earth"},
    {name = "Golden Hoarder", hint = "+Zenny/Loot", hp = 135, pwr = 100, def = 115, int = 100, agl = 105, exp = 160, zen = 250, dr = 2, sr = 2},
}
local elite_slot, pending_slot, spawn_count, rolled = -1, -1, 0, false

local function setting(key, fallback)
    if mod and mod.settings then return mod.settings.get(key) end
    return if mods.settings and mods.settings[key] ~= nil then mods.settings[key] else fallback
end

local function scale(value, pct, ceiling)
    if value <= 0 then return value end
    return math.clamp(math.floor((value * pct + 50) / 100), 1, ceiling)
end

local function max_party_agl(party_count)
    local best = 0
    for s = 0, math.min(party_count, 3) - 1 do
        local ok, ally = pcall(game.battle.get, s)
        if ok and ally and ally.agility > best then best = ally.agility end
    end
    if best > 0 then return best end
    local ok_ids, ids = pcall(party.lineup)
    if ok_ids and ids then
        for _, id in ids do
            local ok, m = pcall(party.get, id)
            if ok and m and m.agility > best then best = m.agility end
        end
    end
    return best
end

local function reset() elite_slot, pending_slot, spawn_count, rolled = -1, -1, 0, false end

local function promote(enemy_slot)
    local slot = 3 + enemy_slot
    local ok, enemy = pcall(game.battle.get, slot)
    if not ok or not enemy or enemy.hp <= 0 or enemy.max_hp <= 0 then return false end
    local state = game.battle.state()
    if state.boss ~= 0 or state.formation ~= 0 then return false end

    local affix = AFFIXES[mods.rng(1, #AFFIXES)]
    local party_agl = max_party_agl(state.party_count)
    local agl_cap = if party_agl > 0 then math.floor((party_agl * 144) / 100) else 999
    local agl = enemy.agility
    if affix.agl > 100 then agl = math.max(agl, math.min(scale(agl, affix.agl, 999), agl_cap)) end

    local max_hp = scale(enemy.max_hp, affix.hp, 65535)
    local patch = {
        max_hp = max_hp, hp = scale(enemy.hp, affix.hp, max_hp),
        power = scale(enemy.power, affix.pwr, 999), defense = scale(enemy.defense, affix.def, 999),
        intelligence = scale(enemy.intelligence, affix.int, 999), agility = agl,
        exp = scale(enemy.exp, affix.exp, 65535), zenny = scale(enemy.zenny, affix.zen, 65535),
    }
    if affix.crit then patch.critical = math.clamp(enemy.critical + affix.crit, 0, 100) end
    if affix.rep then patch.reprisal = math.clamp(enemy.reprisal + affix.rep, 0, 100) end
    if affix.res then patch[affix.res] = math.max(enemy[affix.res], 5) end
    if affix.weak then patch[affix.weak] = math.min(enemy[affix.weak], 1) end
    if enemy.drop > 0 and enemy.drop_rate > 0 and affix.dr > 0 then
        patch.drop_rate = math.min(7, enemy.drop_rate + affix.dr)
    end
    if enemy.steal > 0 and enemy.steal_rate > 0 and affix.sr > 0 then
        patch.steal_rate = math.min(7, enemy.steal_rate + affix.sr)
    end

    game.battle.patch(slot, patch)
    elite_slot = slot
    if setting("notify", true) then
        game.message("Elite | " .. affix.name .. " #" .. (enemy_slot + 1) .. " (" .. affix.hint .. ").")
    end
    return true
end

mods.on("battle.before", reset)
mods.on("battle.end", reset)
mods.on("battle.enemy_spawn", function(enemy_slot)
    if elite_slot >= 0 then return end
    local state = game.battle.state()
    if state.boss ~= 0 or state.formation ~= 0 then return end
    spawn_count += 1
    if spawn_count == 1 then rolled = mods.rng(1, 100) <= setting("chance", 12) end
    if not rolled then return end
    if mods.rng(1, spawn_count) == 1 then pending_slot = enemy_slot end
    promote(enemy_slot)
end)
mods.on("battle.enemies_ready", function(encounter)
    if encounter == 0 and elite_slot < 0 and pending_slot >= 0 then promote(pending_slot) end
end)
