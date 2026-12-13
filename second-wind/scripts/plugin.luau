--!strict
type Victory = {
    read fallen: number, read wounded: number?, read turns: number?,
    read battle_count: number?, read enemy_count: number?,
}
type Context = {
    read seed: number?,
    read permissions: {read restore_party: boolean?, read message: boolean, read consumable: boolean?},
    read game: {read victory: Victory?},
}
type Output = {restore_party: boolean, consumable: number?, message: string?}

local ANTIDOTE = 10
local PANACEA = 13

local function victory(ctx: Context): Output?
    local win = ctx.game.victory
    if not ctx.permissions.restore_party or not win then
        return nil
    end

    local battles = win.battle_count or 0
    local clean = win.fallen == 0 and win.wounded == 0
    local quick = win.turns == 1 or win.turns == 2
    local output: Output = {restore_party = true}
    local request = "Party recovery"
    if battles >= 10 and clean and quick and (win.enemy_count or 0) >= 2 and ctx.permissions.consumable then
        -- Double the number of winning rolls every ten battles, capped at one in six.
        local chances = 2 ^ math.min(3, battles // 10 - 1)
        local roll = (13 * (ctx.seed or 0) + 29 * battles + (battles % 103) ^ 2) % 48
        if roll < chances then
            local panacea = roll < chances // 4
            output.consumable = if panacea then PANACEA else ANTIDOTE
            request ..= if panacea then " and Panacea" else " and Antidote"
        end
    end
    if ctx.permissions.message then
        output.message = "Second Wind | " .. request .. " requested."
    end
    return output
end

return {api_version = 1, on_victory = victory}
