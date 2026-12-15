local STACK_CAP = 200
local MAX_REWARD = 9999999
local MAX_PRICE = 999999

mods.cap("stack", STACK_CAP)

local OMENS = {
    "Dragon Pulse (Low AP)",
    "Gilded Gale (Loot & Zenny)",
    "Fierce Clash (High Damage)",
    "Swift Stride (Fast Travel)",
    "Scholar Eye (EXP & Examine)",
    "Iron Guard (Defense & Reprisal)",
}

local function setting(key, fallback)
    if mod and mod.settings then
        return mod.settings.get(key)
    end
    if mods.settings and mods.settings[key] ~= nil then
        return mods.settings[key]
    end
    return fallback
end

local function is_wild()
    return setting("intensity", "mild") == "wild"
end

local function ensure_seed()
    if type(mods.storage.seed) ~= "number" or mods.storage.seed < 1 then
        mods.storage.seed = mods.rng(1, 2147483647)
    end
    return mods.storage.seed
end

local function mix(seed, a, b, c)
    local h = bit32.bxor(bit32.band(seed, 0x7FFFFFFF), bit32.band(a, 0xFFFF) * 2654435761)
    h = bit32.bxor(h, bit32.rshift(h, 16))
    h = bit32.bxor(h + bit32.band(b, 0xFFFF) * 2246822519, bit32.lshift(h, 7))
    h = bit32.bxor(h + bit32.band(c, 0xFFFF) * 3266489917, bit32.rshift(h, 13))
    h = bit32.bxor(h, bit32.rshift(h, 15))
    return bit32.band(h, 0x7FFFFFFF)
end

local function active_omen()
    if not setting("area_omens", true) then
        return 0
    end
    local omen = mods.storage.omen
    if type(omen) == "number" and omen >= 1 and omen <= #OMENS then
        return omen
    end
    return 0
end

ensure_seed()

mods.on("game.new_game", function()
    mods.storage.seed = mods.rng(1, 2147483647)
    mods.storage.area = -1
    mods.storage.omen = 0
end)

mods.on("field.area_enter", function(area)
    if not setting("area_omens", true) then
        return
    end
    if mods.storage.area == area and active_omen() ~= 0 then
        return
    end
    local seed = ensure_seed()
    local omen = (mix(seed, area, 17, 31) % #OMENS) + 1
    mods.storage.area = area
    mods.storage.omen = omen
    if setting("announce_omens", true) then
        game.message("Seeded Remix | " .. OMENS[omen])
    end
end)

mods.filter("shop.price_buy", function(value, category, item)
    if value <= 0 or not setting("shop_remix", true) then
        return value
    end
    local h = mix(ensure_seed(), category, item, 101)
    local low = if is_wild() then 70 else 80
    local span = if is_wild() then 66 else 46
    local pct = low + (h % span)
    return math.clamp(math.floor((value * pct + 50) / 100), 1, MAX_PRICE)
end)

mods.filter("shop.price_sell", function(value, category, item)
    if value <= 0 or not setting("shop_remix", true) then
        return value
    end
    local h = mix(ensure_seed(), category, item, 211)
    local low = if is_wild() then 80 else 85
    local span = if is_wild() then 46 else 36
    local pct = low + (h % span)
    return math.clamp(math.floor((value * pct + 50) / 100), 1, MAX_PRICE)
end)

mods.filter("party.ap_cost", function(value)
    if value <= 1 or active_omen() ~= 1 then
        return value
    end
    local pct = if is_wild() then 60 else 75
    return math.clamp(math.floor((value * pct + 50) / 100), 1, 255)
end)

mods.filter("battle.dragon_ap_cost", function(value)
    if value <= 1 or active_omen() ~= 1 then
        return value
    end
    return math.max(1, math.floor((value + 1) / 2))
end)

mods.filter("reward.zenny", function(value, source)
    if source ~= 0 or value <= 0 or active_omen() ~= 2 then
        return value
    end
    local pct = if is_wild() then 150 else 130
    return math.min(math.floor((value * pct + 50) / 100), MAX_REWARD)
end)

mods.filter("battle.drop_chance", function(value)
    if value <= 0 or active_omen() ~= 2 then
        return math.clamp(value, 0, 255)
    end
    local pct = if is_wild() then 150 else 130
    return math.clamp(math.floor((value * pct + 50) / 100), 0, 255)
end)

mods.filter("battle.steal_chance", function(value)
    if value <= 0 or active_omen() ~= 2 then
        return math.clamp(value, 0, 256)
    end
    local pct = if is_wild() then 150 else 130
    return math.clamp(math.floor((value * pct + 50) / 100), 0, 256)
end)

mods.filter("battle.damage", function(value, attacker, target)
    if value <= 0 then
        return value
    end
    local omen = active_omen()
    if omen == 3 then
        local pct = if is_wild() then 130 else 120
        return math.clamp(math.floor((value * pct + 50) / 100), 1, 32767)
    elseif omen == 6 and target < 3 and attacker >= 3 then
        local pct = if is_wild() then 80 else 85
        return math.clamp(math.floor((value * pct + 50) / 100), 1, 32767)
    end
    return value
end)

mods.filter("battle.crit_chance", function(value, battler, reprisal)
    local omen = active_omen()
    if omen == 3 and reprisal == 0 then
        return math.clamp(value + (if is_wild() then 15 else 10), 0, 100)
    elseif omen == 6 and battler < 3 and reprisal == 1 then
        return math.clamp(value + (if is_wild() then 20 else 12), 0, 100)
    end
    return math.clamp(value, 0, 100)
end)

mods.filter("field.walk_speed", function(value, actor, free_walk)
    if active_omen() == 4 and free_walk == 1 and actor >= 0 and value == 3 then
        return 4
    end
    return math.clamp(value, 1, 5)
end)

mods.filter("field.encounter", function(value)
    if value <= 0 or active_omen() ~= 4 then
        return value
    end
    local pct = if is_wild() then 150 else 135
    return math.min(math.floor((value * pct + 50) / 100), 65535)
end)

mods.filter("reward.exp", function(value, source)
    if source ~= 0 or value <= 0 or active_omen() ~= 5 then
        return value
    end
    local pct = if is_wild() then 135 else 120
    return math.min(math.floor((value * pct + 50) / 100), MAX_REWARD)
end)

mods.filter("battle.learn_chance", function(value)
    if active_omen() ~= 5 then
        return math.clamp(value, 1, 255)
    end
    local div = if is_wild() then 3 else 2
    return math.clamp(math.floor((value + div - 1) / div), 1, 255)
end)
