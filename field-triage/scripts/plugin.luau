--!strict
type Victory = {
    read turns: number, read wounded: number, read fallen: number, read party_count: number?,
    read battle_count: number?,
}
type Context = {
    read seed: number?,
    read permissions: {read restore_party: boolean?, read message: boolean, read consumable: boolean?},
    read game: {read victory: Victory?},
}
type Output = {restore_party: boolean?, consumable: number?, message: string?}

local HEALING_HERB = 3
local VITAMIN = 4

local function victory(ctx: Context): Output?
    local win = ctx.game.victory
    if not win then
        return nil
    end

    local party = win.party_count or 0
    local hurt = party > 0 and win.wounded * 2 >= party
    local battles = win.battle_count or 0
    local output: Output = {}
    local request: string
    if win.fallen > 0 or (hurt and win.turns >= 4) then
        if not ctx.permissions.restore_party then
            return nil
        end
        output.restore_party = true
        request = "Party recovery"
    elseif hurt and win.turns == 3 and battles >= 8 and ctx.permissions.consumable then
        -- More wounded allies improve the odds, up to eight chances in sixteen.
        local chances = 2 ^ math.min(3, battles // 8 - 1)
        local roll = (7 * (ctx.seed or 0) + 11 * battles + (battles % 101) ^ 2) % 16
        if roll * party >= chances * win.wounded then
            return nil
        end
        local vitamin = chances == 8 and win.wounded == party and roll < 2
        output.consumable = if vitamin then VITAMIN else HEALING_HERB
        request = if vitamin then "Vitamin" else "Healing Herb"
    else
        return nil
    end
    if ctx.permissions.message then
        output.message = "Field Triage | " .. request .. " requested."
    end
    return output
end

return {api_version = 1, on_victory = victory}
