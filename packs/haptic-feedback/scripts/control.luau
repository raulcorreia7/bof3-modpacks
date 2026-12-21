--!strict
-- Haptic Feedback: read-only observer pack triggering distinct controller
-- rumble cues for combat, exploration, fishing, and low-HP danger states.

type RumbleCue = {
    low: number,
    high: number,
    ms: number,
}

type CuePalette = {
    light_hit: RumbleCue,
    heavy_hit: RumbleCue,
    crit: RumbleCue,
    spell_cast: RumbleCue,
    dragon_shift: RumbleCue,
    boss_roar: RumbleCue,
    fishing_bite: RumbleCue,
    fishing_catch: RumbleCue,
    chest_open: RumbleCue,
    heartbeat_lub: RumbleCue,
    heartbeat_dub: RumbleCue,
}

type PulseState = {
    tick: number,
    crit_battler: number,
    crit_until_tick: number,
    fishing_cooldown_until: number,
    next_heartbeat_tick: number,
    dub_due_tick: number,
}

local CUES: CuePalette = {
    light_hit = { low = 0.25, high = 0.20, ms = 65 },
    heavy_hit = { low = 0.65, high = 0.45, ms = 115 },
    crit = { low = 0.90, high = 0.75, ms = 160 },
    spell_cast = { low = 0.30, high = 0.55, ms = 140 },
    dragon_shift = { low = 0.95, high = 0.80, ms = 360 },
    boss_roar = { low = 1.00, high = 0.40, ms = 420 },
    fishing_bite = { low = 0.15, high = 0.65, ms = 85 },
    fishing_catch = { low = 0.55, high = 0.70, ms = 210 },
    chest_open = { low = 0.20, high = 0.45, ms = 110 },
    heartbeat_lub = { low = 0.36, high = 0.10, ms = 65 },
    heartbeat_dub = { low = 0.22, high = 0.06, ms = 50 },
}

local CRIT_WINDOW_TICKS: number = 12
local FISHING_COOLDOWN_TICKS: number = 18
local HEARTBEAT_INTERVAL_TICKS: number = 58
local HEARTBEAT_DUB_DELAY_TICKS: number = 10
local HEARTBEAT_POLL_STRIDE: number = 6

local pulse: PulseState = {
    tick = 0,
    crit_battler = -1,
    crit_until_tick = 0,
    fishing_cooldown_until = 0,
    next_heartbeat_tick = 0,
    dub_due_tick = 0,
}

local function read_bool(key: string, fallback: boolean): boolean
    local value: SettingValue? = if mod ~= nil then mod.settings.get(key) else mods.settings[key]
    return if type(value) == "boolean" then value else fallback
end

local function read_number(key: string, fallback: number): number
    local value: SettingValue? = if mod ~= nil then mod.settings.get(key) else mods.settings[key]
    return if type(value) == "number" then value else fallback
end

local function play(cue: RumbleCue): ()
    local scale: number = math.clamp(read_number("intensity", 100) / 100, 0, 1)
    if scale <= 0 or cue.ms <= 0 then
        return
    end
    input.rumble(math.clamp(cue.low * scale, 0, 1), math.clamp(cue.high * scale, 0, 1), cue.ms)
end

local function target_max_hp(slot: number): number
    local ok: boolean, raw: unknown = pcall(game.battle.get, slot)
    if not ok or type(raw) ~= "table" then
        return 0
    end
    local row: Stats = raw :: Stats
    return row.max_hp
end

local function party_is_critical(): boolean
    local ok_state: boolean, raw_state: unknown = pcall(game.battle.state)
    if not ok_state or type(raw_state) ~= "table" then
        return false
    end
    local state: BattleState = raw_state :: BattleState
    if not state.active then
        return false
    end
    for slot: number = 0, math.min(state.party_count, 3) - 1 do
        local ok: boolean, raw: unknown = pcall(game.battle.get, slot)
        if ok and type(raw) == "table" then
            local ally: Stats = raw :: Stats
            if ally.hp > 0 and ally.max_hp > 0 and (ally.hp * 4) <= ally.max_hp then
                return true
            end
        end
    end
    return false
end

mods.filter("battle.crit_chance", function(value: number, battler: number, reprisal: number): number
    if reprisal == 0 then
        pulse.crit_battler = if value >= 100 and read_bool("combat", true) then battler else -1
        pulse.crit_until_tick = pulse.tick + CRIT_WINDOW_TICKS
    end
    return value
end)

mods.filter("battle.damage", function(value: number, attacker: number, target: number): number
    local pending: boolean = pulse.crit_battler >= 0 and attacker == pulse.crit_battler
    if pending then
        pulse.crit_battler = -1
    end
    if value > 0 and read_bool("combat", true) then
        local max_hp: number = target_max_hp(target)
        local forced_crit: boolean = pending and pulse.tick <= pulse.crit_until_tick
        if forced_crit or (max_hp > 0 and (value * 100) >= (max_hp * 45)) then
            play(CUES.crit)
        elseif max_hp > 0 and (value * 100) >= (max_hp * 20) then
            play(CUES.heavy_hit)
        else
            play(CUES.light_hit)
        end
    end
    return value
end)

mods.on("battle.ability_use", function(_caster: number, _target: number, _ability: number): boolean?
    if read_bool("combat", true) then
        play(CUES.spell_cast)
    end
    return nil
end)

mods.on("battle.form_change", function(_battler: number): boolean?
    if read_bool("combat", true) then
        play(CUES.dragon_shift)
    end
    return nil
end)

mods.on("battle.start", function(): boolean?
    if not read_bool("combat", true) then
        return nil
    end
    local ok: boolean, raw: unknown = pcall(game.battle.state)
    if ok and type(raw) == "table" and (raw :: BattleState).boss ~= 0 then
        play(CUES.boss_roar)
    end
    return nil
end)

mods.filter("minigame.fishing_tension", function(value: number, tight: number): number
    if tight ~= 0 and read_bool("world", true) and pulse.tick >= pulse.fishing_cooldown_until then
        pulse.fishing_cooldown_until = pulse.tick + FISHING_COOLDOWN_TICKS
        play(CUES.fishing_bite)
    end
    return value
end)

mods.on(
    "minigame.fishing_catch",
    function(_species: number, _length: number, _new_record: number): boolean?
        if read_bool("world", true) then
            play(CUES.fishing_catch)
        end
        return nil
    end
)

mods.on("field.chest_open", function(_flag: number): boolean?
    if read_bool("world", true) then
        play(CUES.chest_open)
    end
    return nil
end)

mods.on("battle.end", function(): boolean?
    pulse.crit_battler = -1
    pulse.dub_due_tick = 0
    pulse.next_heartbeat_tick = 0
    return nil
end)

mods.on("frame", function(tick: number): boolean?
    pulse.tick = tick
    if not read_bool("heartbeat", true) then
        pulse.dub_due_tick = 0
        return nil
    end
    if pulse.dub_due_tick > 0 and tick >= pulse.dub_due_tick then
        pulse.dub_due_tick = 0
        if party_is_critical() then
            play(CUES.heartbeat_dub)
        end
        return nil
    end
    if tick % HEARTBEAT_POLL_STRIDE == 0 and tick >= pulse.next_heartbeat_tick then
        if party_is_critical() then
            play(CUES.heartbeat_lub)
            pulse.dub_due_tick = tick + HEARTBEAT_DUB_DELAY_TICKS
            pulse.next_heartbeat_tick = tick + HEARTBEAT_INTERVAL_TICKS
        end
    end
    return nil
end)
