local ANTIDOTE = 10
local PANACEA = 13

mods.on("battle.end", function(result)
    if result ~= 1 then
        return
    end
    local win = game.victory()
    party.restore(100, 100)
    local request = "Party recovery"
    local clean = win.fallen == 0 and win.wounded == 0
    local quick = win.turns == 1 or win.turns == 2
    if win.battle_count >= 10 and clean and quick and win.enemy_count >= 2 then
        local chances = math.floor(2 ^ math.min(3, math.floor(win.battle_count / 10) - 1))
        local roll = mods.rng(0, 47)
        if roll < chances then
            local panacea = roll < math.floor(chances / 4)
            inventory.grant(0, if panacea then PANACEA else ANTIDOTE, 1)
            request ..= if panacea then " and Panacea" else " and Antidote"
        end
    end
    game.message("Second Wind | " .. request .. ".")
end)
