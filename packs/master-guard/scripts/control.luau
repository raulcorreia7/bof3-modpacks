--!strict
-- Master Guard: floors apprenticed level-up growth, speeds up master lessons,
-- lets masters re-teach skills, and boosts Examine learn odds.

type GuardLimits = {
    no_master: number,
    party_roster_size: number,
    min_growth: number,
}

local LIMITS: GuardLimits = {
    no_master = 255,
    party_roster_size = 7,
    min_growth = 1,
}

local function read_bool(key: string, fallback: boolean): boolean
    local value: SettingValue? = if mod ~= nil then mod.settings.get(key) else mods.settings[key]
    return if type(value) == "boolean" then value else fallback
end

local function read_string(key: string, fallback: string): string
    local value: SettingValue? = if mod ~= nil then mod.settings.get(key) else mods.settings[key]
    return if type(value) == "string" then value else fallback
end

local function has_master(character: number): boolean
    if character < 0 or character >= LIMITS.party_roster_size then
        return false
    end
    local ok: boolean, raw: unknown = pcall(party.get, character)
    if not ok or type(raw) ~= "table" then
        return false
    end
    local member: Character = raw :: Character
    return member.master ~= LIMITS.no_master
end

mods.filter("party.level_up", function(value: number, character: number): number
    if not read_bool("floor_growth", true) or value >= LIMITS.min_growth then
        return value
    end
    return if has_master(character) then LIMITS.min_growth else value
end)

mods.filter("party.master_levels", function(value: number): number
    if value <= 1 then
        return value
    end
    local pace: string = read_string("lesson_pace", "faster")
    if pace == "brisk" then
        return math.max(1, math.floor((value + 1) / 2))
    elseif pace == "faster" then
        return math.max(1, value - 1)
    end
    return value
end)

mods.filter("party.master_teach_again", function(value: number): number
    return if read_bool("teach_all", true) then 1 else value
end)

mods.filter("battle.learn_chance", function(value: number): number
    local boost: string = read_string("examine_boost", "2x")
    if boost == "4x" then
        return math.clamp(math.floor((value + 3) / 4), 1, 255)
    elseif boost == "2x" then
        return math.clamp(math.floor((value + 1) / 2), 1, 255)
    end
    return math.clamp(value, 1, 255)
end)

mods.on("party.skill_learned", function(): boolean?
    if read_bool("notify", true) then
        game.message("Master Guard | New skill learned!")
    end
    return nil
end)
