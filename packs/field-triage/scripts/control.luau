local HEALING_HERB = 3
local VITAMIN = 4

mods.on("battle.end", function(result)
    if result ~= 1 then
        return
    end
    local win = game.victory()
    local hurt = win.party_count > 0 and win.wounded * 2 >= win.party_count
    if win.fallen > 0 or (hurt and win.turns >= 4) then
        party.restore(100, 100)
        game.message("Field Triage | Party recovery.")
    elseif hurt and win.turns == 3 and win.battle_count >= 8 then
        local roll = mods.rng(0, 15)
        local chances = math.floor(2 ^ math.min(3, math.floor(win.battle_count / 8) - 1))
        if roll * win.party_count < chances * win.wounded then
            local vitamin = chances == 8 and win.wounded == win.party_count and roll < 2
            inventory.grant(0, if vitamin then VITAMIN else HEALING_HERB, 1)
            game.message("Field Triage | " .. (if vitamin then "Vitamin" else "Healing Herb") .. ".")
        end
    end
end)
