local MAX_BONUS = 1000
local MAX_REWARD = 9999999

mods.filter("reward.exp", function(value, source)
    if source ~= 0 or value <= 0 or value >= MAX_REWARD then
        return value
    end
    local win = game.victory()
    local living = win.party_count - win.fallen
    if living < 2 then
        return value
    end
    local extra = math.min(value * (living - 1), MAX_BONUS, MAX_REWARD - value)
    if extra <= 0 then
        return value
    end
    return value + extra
end)
