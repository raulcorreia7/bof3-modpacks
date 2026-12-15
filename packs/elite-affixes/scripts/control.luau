--!strict
-- Elite Affixes: promotes one non-boss random encounter foe into a readable
-- single-affix Elite with EX-turn-safe agility and bonus rewards.

type Affix = {
    name: string,
    hint: string,
    hp: number,
    power: number,
    defense: number,
    intelligence: number,
    agility: number,
    exp: number,
    zenny: number,
    drop_bonus: number,
    steal_bonus: number,
    crit_bonus: number?,
    reprisal_bonus: number?,
    resist: ElementKey?,
    weak: ElementKey?,
}

type AffixList = { Affix }

type EncounterRoll = {
    elite_slot: number,
    pending_slot: number,
    spawn_count: number,
    rolled: boolean,
}

local ENEMY_SLOT_OFFSET: number = 3
local MAX_PARTY_SLOTS: number = 3
local MAX_STAT: number = 999
local MAX_HP_OR_REWARD: number = 65535
local MAX_DROP_TIER: number = 7
local RESIST_FLOOR: number = 5
local WEAK_CEILING: number = 1

local AFFIXES: AffixList = {
    {
        name = "Vanguard",
        hint = "Armored",
        hp = 145,
        power = 115,
        defense = 125,
        intelligence = 100,
        agility = 100,
        exp = 150,
        zenny = 140,
        drop_bonus = 1,
        steal_bonus = 0,
        crit_bonus = 6,
        reprisal_bonus = 8,
    },
    {
        name = "Blazing",
        hint = "Weak Frost",
        hp = 130,
        power = 115,
        defense = 105,
        intelligence = 120,
        agility = 105,
        exp = 145,
        zenny = 135,
        drop_bonus = 1,
        steal_bonus = 0,
        resist = "fire",
        weak = "frost",
    },
    {
        name = "Glacial",
        hint = "Weak Fire",
        hp = 140,
        power = 105,
        defense = 120,
        intelligence = 115,
        agility = 100,
        exp = 145,
        zenny = 135,
        drop_bonus = 1,
        steal_bonus = 0,
        resist = "frost",
        weak = "fire",
    },
    {
        name = "Volt",
        hint = "Weak Earth",
        hp = 125,
        power = 110,
        defense = 100,
        intelligence = 120,
        agility = 115,
        exp = 150,
        zenny = 140,
        drop_bonus = 1,
        steal_bonus = 0,
        resist = "electric",
        weak = "earth",
    },
    {
        name = "Golden Hoarder",
        hint = "+Zenny/Loot",
        hp = 135,
        power = 100,
        defense = 115,
        intelligence = 100,
        agility = 105,
        exp = 160,
        zenny = 250,
        drop_bonus = 2,
        steal_bonus = 2,
    },
}

local encounter: EncounterRoll = {
    elite_slot = -1,
    pending_slot = -1,
    spawn_count = 0,
    rolled = false,
}

local function read_bool(key: string, fallback: boolean): boolean
    local value: SettingValue? = if mod ~= nil then mod.settings.get(key) else mods.settings[key]
    return if type(value) == "boolean" then value else fallback
end

local function read_number(key: string, fallback: number): number
    local value: SettingValue? = if mod ~= nil then mod.settings.get(key) else mods.settings[key]
    return if type(value) == "number" then value else fallback
end

local function scale_stat(value: number, percent: number, ceiling: number): number
    if value <= 0 then
        return value
    end
    return math.clamp(math.floor((value * percent + 50) / 100), 1, ceiling)
end

local function read_element(enemy: Enemy, element: ElementKey): number
    if element == "fire" then
        return enemy.fire
    elseif element == "frost" then
        return enemy.frost
    elseif element == "electric" then
        return enemy.electric
    elseif element == "earth" then
        return enemy.earth
    elseif element == "wind" then
        return enemy.wind
    elseif element == "holy" then
        return enemy.holy
    elseif element == "psionic" then
        return enemy.psionic
    elseif element == "ailment" then
        return enemy.ailment
    end
    return enemy.death
end

local function try_get_enemy(slot: number): Enemy?
    local ok: boolean, raw: unknown = pcall(game.battle.get, slot)
    if not ok or type(raw) ~= "table" then
        return nil
    end
    return raw :: Enemy
end

local function try_get_combatant(slot: number): Stats?
    local ok: boolean, raw: unknown = pcall(game.battle.get, slot)
    if not ok or type(raw) ~= "table" then
        return nil
    end
    return raw :: Stats
end

local function max_party_agility(party_count: number): number
    local best: number = 0
    for slot: number = 0, math.min(party_count, MAX_PARTY_SLOTS) - 1 do
        local ally: Stats? = try_get_combatant(slot)
        if ally ~= nil and ally.agility > best then
            best = ally.agility
        end
    end
    if best > 0 then
        return best
    end
    local ok_ids: boolean, raw_ids: unknown = pcall(party.lineup, nil)
    if ok_ids and type(raw_ids) == "table" then
        local ids: NumberList = raw_ids :: NumberList
        for _: number, id: number in ipairs(ids) do
            local ok: boolean, raw_member: unknown = pcall(party.get, id)
            if ok and type(raw_member) == "table" then
                local member: Character = raw_member :: Character
                if member.agility > best then
                    best = member.agility
                end
            end
        end
    end
    return best
end

local function reset_encounter(): boolean?
    encounter.elite_slot = -1
    encounter.pending_slot = -1
    encounter.spawn_count = 0
    encounter.rolled = false
    return nil
end

local function promote(enemy_slot: number): boolean
    local slot: number = ENEMY_SLOT_OFFSET + enemy_slot
    local enemy: Enemy? = try_get_enemy(slot)
    if enemy == nil or enemy.hp <= 0 or enemy.max_hp <= 0 then
        return false
    end
    local state: BattleState = game.battle.state()
    if state.boss ~= 0 or state.formation ~= 0 then
        return false
    end

    local affix: Affix = AFFIXES[mods.rng(1, #AFFIXES)]
    local party_agl: number = max_party_agility(state.party_count)
    local agl_cap: number = if party_agl > 0 then math.floor((party_agl * 144) / 100) else MAX_STAT
    local agility: number = enemy.agility
    if affix.agility > 100 then
        agility = math.max(agility, math.min(scale_stat(agility, affix.agility, MAX_STAT), agl_cap))
    end

    local max_hp: number = scale_stat(enemy.max_hp, affix.hp, MAX_HP_OR_REWARD)
    local patch: Fields = {
        max_hp = max_hp,
        hp = scale_stat(enemy.hp, affix.hp, max_hp),
        power = scale_stat(enemy.power, affix.power, MAX_STAT),
        defense = scale_stat(enemy.defense, affix.defense, MAX_STAT),
        intelligence = scale_stat(enemy.intelligence, affix.intelligence, MAX_STAT),
        agility = agility,
        exp = scale_stat(enemy.exp, affix.exp, MAX_HP_OR_REWARD),
        zenny = scale_stat(enemy.zenny, affix.zenny, MAX_HP_OR_REWARD),
    }
    if affix.crit_bonus ~= nil then
        patch.critical = math.clamp(enemy.critical + affix.crit_bonus, 0, 100)
    end
    if affix.reprisal_bonus ~= nil then
        patch.reprisal = math.clamp(enemy.reprisal + affix.reprisal_bonus, 0, 100)
    end
    if affix.resist ~= nil then
        patch[affix.resist] = math.max(read_element(enemy, affix.resist), RESIST_FLOOR)
    end
    if affix.weak ~= nil then
        patch[affix.weak] = math.min(read_element(enemy, affix.weak), WEAK_CEILING)
    end
    if enemy.drop > 0 and enemy.drop_rate > 0 and affix.drop_bonus > 0 then
        patch.drop_rate = math.min(MAX_DROP_TIER, enemy.drop_rate + affix.drop_bonus)
    end
    if enemy.steal > 0 and enemy.steal_rate > 0 and affix.steal_bonus > 0 then
        patch.steal_rate = math.min(MAX_DROP_TIER, enemy.steal_rate + affix.steal_bonus)
    end

    game.battle.patch(slot, patch)
    encounter.elite_slot = slot
    if read_bool("notify", true) then
        game.message(`Elite | {affix.name} #{enemy_slot + 1} ({affix.hint}).`)
    end
    return true
end

mods.on("battle.before", reset_encounter)
mods.on("battle.end", reset_encounter)

mods.on("battle.enemy_spawn", function(enemy_slot: number): boolean?
    if encounter.elite_slot >= 0 then
        return nil
    end
    local state: BattleState = game.battle.state()
    if state.boss ~= 0 or state.formation ~= 0 then
        return nil
    end
    encounter.spawn_count += 1
    if encounter.spawn_count == 1 then
        encounter.rolled = mods.rng(1, 100) <= read_number("chance", 12)
    end
    if not encounter.rolled then
        return nil
    end
    if mods.rng(1, encounter.spawn_count) == 1 then
        encounter.pending_slot = enemy_slot
    end
    promote(enemy_slot)
    return nil
end)

mods.on("battle.enemies_ready", function(encounter_id: number): boolean?
    if encounter_id == 0 and encounter.elite_slot < 0 and encounter.pending_slot >= 0 then
        promote(encounter.pending_slot)
    end
    return nil
end)
