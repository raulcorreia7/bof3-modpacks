--!strict
-- Battle Chain: rewards consecutive victories with 1.0x-1.5x EXP/Zenny and
-- pseudo-random pity ramps for drops, steals, and Examine skill learning.

type ChainConfig = {
    max_chain: number,
    max_reward: number,
    step_percent: number,
    max_drop_pity: number,
    max_steal_pity: number,
    max_learn_pity: number,
}

type PitySpec = {
    key: string,
    max_pity: number,
    scale_per_pity: number,
    flat_per_pity: number,
    ceiling: number,
    include_chain: boolean,
}

local CONFIG: ChainConfig = {
    max_chain = 5,
    max_reward = 9999999,
    step_percent = 10,
    max_drop_pity = 10,
    max_steal_pity = 8,
    max_learn_pity = 8,
}

local DROP_PITY: PitySpec = {
    key = "drop_pity",
    max_pity = CONFIG.max_drop_pity,
    scale_per_pity = 20,
    flat_per_pity = 4,
    ceiling = 255,
    include_chain = true,
}

local STEAL_PITY: PitySpec = {
    key = "steal_pity",
    max_pity = CONFIG.max_steal_pity,
    scale_per_pity = 20,
    flat_per_pity = 12,
    ceiling = 256,
    include_chain = false,
}

local VICTORY_RESULT: number = 1
local SOURCE_DROP: number = 0
local SOURCE_STEAL: number = 11

local function read_counter(key: string): number
    local value: SettingValue? = mods.storage[key]
    return if type(value) == "number" then value else 0
end

local function read_bool(key: string, fallback: boolean): boolean
    local value: SettingValue? = if mod ~= nil then mod.settings.get(key) else mods.settings[key]
    return if type(value) == "boolean" then value else fallback
end

local function scale_rounded(value: number, percent: number): number
    return math.floor((value * percent + 50) / 100)
end

local function scale_reward(value: number, source: number): number
    local chain: number = read_counter("chain")
    if source ~= SOURCE_DROP or value <= 0 or chain <= 0 then
        return value
    end
    local percent: number = 100 + (chain * CONFIG.step_percent)
    return math.min(scale_rounded(value, percent), CONFIG.max_reward)
end

local function apply_pity_odds(value: number, spec: PitySpec): number
    if value <= 0 then
        return 0
    end
    local pity: number = read_counter(spec.key)
    mods.storage[spec.key] = math.min(spec.max_pity, pity + 1)
    local chain_bonus: number = if spec.include_chain
        then read_counter("chain") * CONFIG.step_percent
        else 0
    local percent: number = 100 + chain_bonus + (pity * spec.scale_per_pity)
    return math.clamp(scale_rounded(value, percent) + (pity * spec.flat_per_pity), 0, spec.ceiling)
end

mods.on("game.new_game", function(): boolean?
    mods.storage.chain = 0
    mods.storage.drop_pity = 0
    mods.storage.steal_pity = 0
    mods.storage.learn_pity = 0
    return nil
end)

mods.on("party.rest", function(): boolean?
    if read_counter("chain") > 0 and read_bool("notify", true) then
        game.message("Battle Chain | Reset after rest.")
    end
    mods.storage.chain = 0
    return nil
end)

mods.on("party.skill_learned", function(): boolean?
    mods.storage.learn_pity = 0
    return nil
end)

mods.on("battle.end", function(result: number): boolean?
    if result == VICTORY_RESULT then
        local previous: number = read_counter("chain")
        local chain: number = math.min(CONFIG.max_chain, previous + 1)
        mods.storage.chain = chain
        if
            chain > previous
            and read_bool("notify", true)
            and (chain == 1 or chain == 3 or chain == CONFIG.max_chain)
        then
            game.message(`Battle Chain | Streak {chain} (1.{chain}x).`)
        end
    else
        mods.storage.chain = 0
    end
    return nil
end)

mods.filter("reward.exp", scale_reward)
mods.filter("reward.zenny", scale_reward)

mods.filter("reward.item_count", function(value: number, source: number): number
    if value > 0 and source == SOURCE_DROP then
        mods.storage.drop_pity = 0
    elseif value > 0 and source == SOURCE_STEAL then
        mods.storage.steal_pity = 0
    end
    return value
end)

mods.filter("battle.drop_chance", function(value: number): number
    return apply_pity_odds(value, DROP_PITY)
end)

mods.filter("battle.steal_chance", function(value: number): number
    return apply_pity_odds(value, STEAL_PITY)
end)

mods.filter("battle.learn_chance", function(value: number): number
    if value <= 1 then
        return 1
    end
    local pity: number = read_counter("learn_pity")
    mods.storage.learn_pity = math.min(CONFIG.max_learn_pity, pity + 1)
    local scaled: number = math.floor((value * 100) / (100 + (pity * 35)))
    return math.clamp(scaled - math.floor(pity / 2), 1, 255)
end)
