--!strict
-- Tactical Hard Mode: raises damage/HP caps, scales enemy stats and damage,
-- boosts Reprisal counters, and grants bonus victory rewards.

type TierProfile = {
    label: string,
    stat_pct: number,
    enemy_damage_pct: number,
    party_damage_pct: number,
    enemy_crit_bonus: number,
    party_reprisal_bonus: number,
    escape_numerator: number,
    zenny_pct: number,
    exp_pct: number,
    drop_pct: number,
}

type HardCaps = {
    damage: number,
    hp: number,
    max_reward: number,
}

local CAPS: HardCaps = {
    damage = 19999,
    hp = 2999,
    max_reward = 9999999,
}

local TACTICAL: TierProfile = {
    label = "Tactical",
    stat_pct = 110,
    enemy_damage_pct = 120,
    party_damage_pct = 90,
    enemy_crit_bonus = 5,
    party_reprisal_bonus = 8,
    escape_numerator = 3,
    zenny_pct = 125,
    exp_pct = 115,
    drop_pct = 125,
}

local BRUTAL: TierProfile = {
    label = "Brutal",
    stat_pct = 120,
    enemy_damage_pct = 135,
    party_damage_pct = 85,
    enemy_crit_bonus = 10,
    party_reprisal_bonus = 12,
    escape_numerator = 2,
    zenny_pct = 140,
    exp_pct = 125,
    drop_pct = 140,
}

mods.cap("damage", CAPS.damage)
mods.cap("hp", CAPS.hp)

local function read_bool(key: string, fallback: boolean): boolean
    local value: SettingValue? = if mod ~= nil then mod.settings.get(key) else mods.settings[key]
    return if type(value) == "boolean" then value else fallback
end

local function read_number(key: string, fallback: number): number
    local value: SettingValue? = if mod ~= nil then mod.settings.get(key) else mods.settings[key]
    return if type(value) == "number" then value else fallback
end

local function read_string(key: string, fallback: string): string
    local value: SettingValue? = if mod ~= nil then mod.settings.get(key) else mods.settings[key]
    return if type(value) == "string" then value else fallback
end

local function active_tier(): TierProfile
    return if read_string("tier", "tactical") == "brutal" then BRUTAL else TACTICAL
end

local function scale_rounded(value: number, percent: number): number
    return math.floor((value * percent + 50) / 100)
end

local function scale_stat(value: number, percent: number, ceiling: number): number
    return if value <= 0 then value else math.clamp(scale_rounded(value, percent), 1, ceiling)
end

mods.on("battle.start", function(): boolean?
    local state: BattleState = game.battle.state()
    if not state.active or state.enemy_count <= 0 then
        return nil
    end
    local hp_pct: number = read_number("enemy_hp_pct", 130)
    local tier: TierProfile = active_tier()
    for i: number = 0, state.enemy_count - 1 do
        local slot: number = 3 + i
        local ok: boolean, raw: unknown = pcall(game.battle.get, slot)
        if ok and type(raw) == "table" then
            local enemy: Stats = raw :: Stats
            if enemy.hp > 0 and enemy.max_hp > 0 then
                local max_hp: number = scale_stat(enemy.max_hp, hp_pct, 65535)
                game.battle.patch(slot, {
                    max_hp = max_hp,
                    hp = scale_stat(enemy.hp, hp_pct, max_hp),
                    power = scale_stat(enemy.power, tier.stat_pct, 999),
                    intelligence = scale_stat(enemy.intelligence, tier.stat_pct, 999),
                    agility = scale_stat(enemy.agility, tier.stat_pct, 999),
                })
            end
        end
    end
    if state.boss ~= 0 then
        game.message(`Tactical Hard | {tier.label} boss encounter.`)
    end
    return nil
end)

mods.filter("battle.damage", function(value: number, attacker: number, target: number): number
    if value <= 0 then
        return value
    end
    local tier: TierProfile = active_tier()
    if attacker >= 3 and target < 3 then
        return math.clamp(scale_rounded(value, tier.enemy_damage_pct), 1, CAPS.damage)
    elseif attacker < 3 and target >= 3 then
        return math.clamp(scale_rounded(value, tier.party_damage_pct), 1, CAPS.damage)
    end
    return value
end)

mods.filter("battle.crit_chance", function(value: number, battler: number, reprisal: number): number
    local tier: TierProfile = active_tier()
    if battler >= 3 and reprisal == 0 then
        return math.clamp(value + tier.enemy_crit_bonus, 0, 100)
    elseif battler < 3 and reprisal == 1 then
        return math.clamp(value + tier.party_reprisal_bonus, 0, 100)
    end
    return math.clamp(value, 0, 100)
end)

mods.filter("battle.escape_chance", function(value: number, attempts: number): number
    if attempts == 0 and value > 0 then
        return math.clamp(math.floor((value * active_tier().escape_numerator) / 4), 0, 64)
    end
    return math.clamp(value, 0, 64)
end)

mods.filter("reward.zenny", function(value: number, source: number): number
    if source ~= 0 or value <= 0 or not read_bool("tactical_rewards", true) then
        return value
    end
    return math.min(scale_rounded(value, active_tier().zenny_pct), CAPS.max_reward)
end)

mods.filter("reward.exp", function(value: number, source: number): number
    if source ~= 0 or value <= 0 or not read_bool("tactical_rewards", true) then
        return value
    end
    if game.victory().fallen > 0 then
        return value
    end
    return math.min(scale_rounded(value, active_tier().exp_pct), CAPS.max_reward)
end)

mods.filter("battle.drop_chance", function(value: number): number
    if value <= 0 or not read_bool("tactical_rewards", true) then
        return math.clamp(value, 0, 255)
    end
    return math.clamp(scale_rounded(value, active_tier().drop_pct), 0, 255)
end)
