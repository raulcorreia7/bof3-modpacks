--!strict
-- Beginner script template: change MULTIPLIER below (for example 2 or 3) to tune rewards.

local MULTIPLIER: number = 2
local REWARD_CAP: number = 999999

local function scale_reward(amount: number): number
    return math.min(REWARD_CAP, amount * MULTIPLIER)
end

mod.filter("battle.exp", scale_reward)
mod.filter("battle.zenny", scale_reward)

return {}
