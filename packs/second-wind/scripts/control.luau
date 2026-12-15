--!strict
-- Second Wind: restores HP/AP after victory and occasionally awards an
-- Antidote or Panacea after quick, clean multi-enemy wins.

type RemedyItems = {
    category: number,
    antidote: number,
    panacea: number,
}

local ITEMS: RemedyItems = {
    category = 0,
    antidote = 10,
    panacea = 13,
}

local VICTORY_RESULT: number = 1
local MIN_BATTLES: number = 10
local MIN_ENEMIES: number = 2

mods.on("battle.end", function(result: number): boolean?
    if result ~= VICTORY_RESULT then
        return nil
    end
    local win: VictoryFacts = game.victory()
    party.restore(100, 100)
    local request: string = "Party recovery"
    local clean: boolean = win.fallen == 0 and win.wounded == 0
    local quick: boolean = win.turns == 1 or win.turns == 2
    if win.battle_count >= MIN_BATTLES and clean and quick and win.enemy_count >= MIN_ENEMIES then
        local tier: number = math.min(3, math.floor(win.battle_count / 10) - 1)
        local chances: number = math.floor(2 ^ tier)
        local roll: number = mods.rng(0, 47)
        if roll < chances then
            local grant_panacea: boolean = roll < math.floor(chances / 4)
            local item_id: number = if grant_panacea then ITEMS.panacea else ITEMS.antidote
            inventory.grant(ITEMS.category, item_id, 1)
            request ..= if grant_panacea then " and Panacea" else " and Antidote"
        end
    end
    game.message(`Second Wind | {request}.`)
    return nil
end)
