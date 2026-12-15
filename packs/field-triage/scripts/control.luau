--!strict
-- Field Triage: restores the party after bruising victories and occasionally
-- awards a Healing Herb or Vitamin after steady skirmishes.

type TriageItems = {
    category: number,
    healing_herb: number,
    vitamin: number,
}

local ITEMS: TriageItems = {
    category = 0,
    healing_herb = 3,
    vitamin = 4,
}

local VICTORY_RESULT: number = 1
local MIN_BATTLES_FOR_SUPPLIES: number = 8
local HARD_FIGHT_TURNS: number = 4
local SKIRMISH_TURNS: number = 3

mods.on("battle.end", function(result: number): boolean?
    if result ~= VICTORY_RESULT then
        return nil
    end
    local win: VictoryFacts = game.victory()
    local half_hurt: boolean = win.party_count > 0 and (win.wounded * 2) >= win.party_count
    if win.fallen > 0 or (half_hurt and win.turns >= HARD_FIGHT_TURNS) then
        party.restore(100, 100)
        game.message("Field Triage | Party recovery.")
        return nil
    end
    if
        half_hurt
        and win.turns == SKIRMISH_TURNS
        and win.battle_count >= MIN_BATTLES_FOR_SUPPLIES
    then
        local roll: number = mods.rng(0, 15)
        local tier: number = math.min(3, math.floor(win.battle_count / 8) - 1)
        local chances: number = math.floor(2 ^ tier)
        if roll * win.party_count < chances * win.wounded then
            local grant_vitamin: boolean = chances == 8
                and win.wounded == win.party_count
                and roll < 2
            local item_id: number = if grant_vitamin then ITEMS.vitamin else ITEMS.healing_herb
            local label: string = if grant_vitamin then "Vitamin" else "Healing Herb"
            inventory.grant(ITEMS.category, item_id, 1)
            game.message(`Field Triage | {label}.`)
        end
    end
    return nil
end)
