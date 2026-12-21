--!strict
-- Seeded Remix: expands stack caps and assigns deterministic per-seed shop
-- price shifts and per-area omens.

type RemixLimits = {
    stack_cap: number,
    max_reward: number,
    max_price: number,
    max_seed: number,
    max_damage: number,
}

type RangeSpec = {
    mild_low: number,
    mild_span: number,
    wild_low: number,
    wild_span: number,
}

type OmenId = number

local LIMITS: RemixLimits = {
    stack_cap = 200,
    max_reward = 9999999,
    max_price = 999999,
    max_seed = 2147483647,
    max_damage = 32767,
}

local BUY_RANGE: RangeSpec = { mild_low = 80, mild_span = 46, wild_low = 70, wild_span = 66 }
local SELL_RANGE: RangeSpec = { mild_low = 85, mild_span = 36, wild_low = 80, wild_span = 46 }

local OMENS: StringList = {
    "Dragon Pulse (Low AP)",
    "Gilded Gale (Loot & Zenny)",
    "Fierce Clash (High Damage)",
    "Swift Stride (Fast Travel)",
    "Scholar Eye (EXP & Examine)",
    "Iron Guard (Defense & Reprisal)",
}

local OMEN_DRAGON_PULSE: OmenId = 1
local OMEN_GILDED_GALE: OmenId = 2
local OMEN_FIERCE_CLASH: OmenId = 3
local OMEN_SWIFT_STRIDE: OmenId = 4
local OMEN_SCHOLAR_EYE: OmenId = 5
local OMEN_IRON_GUARD: OmenId = 6

mods.cap("stack", LIMITS.stack_cap)

local function read_bool(key: string, fallback: boolean): boolean
    local value: SettingValue? = if mod ~= nil then mod.settings.get(key) else mods.settings[key]
    return if type(value) == "boolean" then value else fallback
end

local function read_string(key: string, fallback: string): string
    local value: SettingValue? = if mod ~= nil then mod.settings.get(key) else mods.settings[key]
    return if type(value) == "string" then value else fallback
end

local function is_wild(): boolean
    return read_string("intensity", "mild") == "wild"
end

local function pick_pct(mild: number, wild: number): number
    return if is_wild() then wild else mild
end

local function scale_rounded(value: number, percent: number): number
    return math.floor((value * percent + 50) / 100)
end

local function ensure_seed(): number
    local stored: SettingValue? = mods.storage.seed
    if type(stored) == "number" and stored >= 1 then
        return stored
    end
    local generated: number = mods.rng(1, LIMITS.max_seed)
    mods.storage.seed = generated
    return generated
end

local function mix(seed: number, a: number, b: number, c: number): number
    local h: number = bit32.bxor(bit32.band(seed, 0x7FFFFFFF), bit32.band(a, 0xFFFF) * 2654435761)
    h = bit32.bxor(h, bit32.rshift(h, 16))
    h = bit32.bxor(h + (bit32.band(b, 0xFFFF) * 2246822519), bit32.lshift(h, 7))
    h = bit32.bxor(h + (bit32.band(c, 0xFFFF) * 3266489917), bit32.rshift(h, 13))
    h = bit32.bxor(h, bit32.rshift(h, 15))
    return bit32.band(h, 0x7FFFFFFF)
end

local function active_omen(): OmenId
    if not read_bool("area_omens", true) then
        return 0
    end
    local omen: SettingValue? = mods.storage.omen
    if type(omen) == "number" and omen >= 1 and omen <= #OMENS then
        return omen
    end
    return 0
end

local function remix_price(
    value: number,
    category: number,
    item: number,
    salt: number,
    spec: RangeSpec
): number
    if value <= 0 or not read_bool("shop_remix", true) then
        return value
    end
    local hash: number = mix(ensure_seed(), category, item, salt)
    local low: number = if is_wild() then spec.wild_low else spec.mild_low
    local span: number = if is_wild() then spec.wild_span else spec.mild_span
    return math.clamp(scale_rounded(value, low + (hash % span)), 1, LIMITS.max_price)
end

ensure_seed()

mods.on("game.new_game", function(): boolean?
    mods.storage.seed = mods.rng(1, LIMITS.max_seed)
    mods.storage.area = -1
    mods.storage.omen = 0
    return nil
end)

mods.on("field.area_enter", function(area: number): boolean?
    if not read_bool("area_omens", true) then
        return nil
    end
    if mods.storage.area == area and active_omen() ~= 0 then
        return nil
    end
    local omen: OmenId = (mix(ensure_seed(), area, 17, 31) % #OMENS) + 1
    mods.storage.area = area
    mods.storage.omen = omen
    if read_bool("announce_omens", true) then
        local label = OMENS[omen]
        if omen == OMEN_SWIFT_STRIDE and not read_bool("swift_stride_speed", true) then
            label = "Swift Stride (Encounters)"
        end
        game.message(`Seeded Remix | {label}`)
    end
    return nil
end)

mods.filter("shop.price_buy", function(value: number, category: number, item: number): number
    return remix_price(value, category, item, 101, BUY_RANGE)
end)

mods.filter("shop.price_sell", function(value: number, category: number, item: number): number
    return remix_price(value, category, item, 211, SELL_RANGE)
end)

mods.filter("party.ap_cost", function(value: number): number
    if value <= 1 or active_omen() ~= OMEN_DRAGON_PULSE then
        return value
    end
    return math.clamp(scale_rounded(value, pick_pct(75, 60)), 1, 255)
end)

mods.filter("battle.dragon_ap_cost", function(value: number): number
    if value <= 1 or active_omen() ~= OMEN_DRAGON_PULSE then
        return value
    end
    return math.max(1, math.floor((value + 1) / 2))
end)

mods.filter("reward.zenny", function(value: number, source: number): number
    if source ~= 0 or value <= 0 or active_omen() ~= OMEN_GILDED_GALE then
        return value
    end
    return math.min(scale_rounded(value, pick_pct(130, 150)), LIMITS.max_reward)
end)

mods.filter("battle.drop_chance", function(value: number): number
    if value <= 0 or active_omen() ~= OMEN_GILDED_GALE then
        return math.clamp(value, 0, 255)
    end
    return math.clamp(scale_rounded(value, pick_pct(130, 150)), 0, 255)
end)

mods.filter("battle.steal_chance", function(value: number): number
    if value <= 0 or active_omen() ~= OMEN_GILDED_GALE then
        return math.clamp(value, 0, 256)
    end
    return math.clamp(scale_rounded(value, pick_pct(130, 150)), 0, 256)
end)

mods.filter("battle.damage", function(value: number, attacker: number, target: number): number
    if value <= 0 then
        return value
    end
    local omen: OmenId = active_omen()
    if omen == OMEN_FIERCE_CLASH then
        return math.clamp(scale_rounded(value, pick_pct(120, 130)), 1, LIMITS.max_damage)
    elseif omen == OMEN_IRON_GUARD and target < 3 and attacker >= 3 then
        return math.clamp(scale_rounded(value, pick_pct(85, 80)), 1, LIMITS.max_damage)
    end
    return value
end)

mods.filter("battle.crit_chance", function(value: number, battler: number, reprisal: number): number
    local omen: OmenId = active_omen()
    if omen == OMEN_FIERCE_CLASH and reprisal == 0 then
        return math.clamp(value + pick_pct(10, 15), 0, 100)
    elseif omen == OMEN_IRON_GUARD and battler < 3 and reprisal == 1 then
        return math.clamp(value + pick_pct(12, 20), 0, 100)
    end
    return math.clamp(value, 0, 100)
end)

mods.filter("field.walk_speed", function(value: number, actor: number, free_walk: number): number
    if
        free_walk == 1
        and actor >= 0
        and value == 3
        and active_omen() == OMEN_SWIFT_STRIDE
        and read_bool("swift_stride_speed", true)
    then
        return 4
    end
    return math.clamp(value, 1, 5)
end)

mods.filter("field.encounter", function(value: number): number
    if value <= 0 or active_omen() ~= OMEN_SWIFT_STRIDE then
        return value
    end
    return math.min(scale_rounded(value, pick_pct(135, 150)), 65535)
end)

mods.filter("reward.exp", function(value: number, source: number): number
    if source ~= 0 or value <= 0 or active_omen() ~= OMEN_SCHOLAR_EYE then
        return value
    end
    return math.min(scale_rounded(value, pick_pct(120, 135)), LIMITS.max_reward)
end)

mods.filter("battle.learn_chance", function(value: number): number
    if active_omen() ~= OMEN_SCHOLAR_EYE then
        return math.clamp(value, 1, 255)
    end
    local divisor: number = pick_pct(2, 3)
    return math.clamp(math.floor((value + divisor - 1) / divisor), 1, 255)
end)
