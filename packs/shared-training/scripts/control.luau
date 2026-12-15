--!strict
-- Shared Training: awards bounded bonus EXP proportional to surviving party members.

type TrainingLimits = {
    max_bonus: number,
    max_reward: number,
}

local LIMITS: TrainingLimits = {
    max_bonus = 1000,
    max_reward = 9999999,
}

local SOURCE_VICTORY: number = 0

mods.filter("reward.exp", function(value: number, source: number): number
    if source ~= SOURCE_VICTORY or value <= 0 or value >= LIMITS.max_reward then
        return value
    end
    local win: VictoryFacts = game.victory()
    local living: number = win.party_count - win.fallen
    if living < 2 then
        return value
    end
    local extra: number =
        math.min(value * (living - 1), LIMITS.max_bonus, LIMITS.max_reward - value)
    return if extra > 0 then value + extra else value
end)
