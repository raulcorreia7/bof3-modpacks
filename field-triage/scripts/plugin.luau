--!strict
type Victory = {
    read turns: number, read wounded: number, read fallen: number, read party_count: number?,
}
type Context = {
    read permissions: {read restore_party: boolean?, read message: boolean},
    read game: {read victory: Victory?},
}
type Output = {restore_party: boolean, message: string?}

local function needs_recovery(win: Victory): boolean
    if win.fallen > 0 then
        return true
    end
    local party = win.party_count
    return party ~= nil and party > 0 and win.turns >= 4 and win.wounded * 2 >= party
end

local function victory(ctx: Context): Output?
    local win = ctx.game.victory
    if not ctx.permissions.restore_party or not win or not needs_recovery(win) then
        return nil
    end

    local output: Output = {restore_party = true}
    if ctx.permissions.message then
        output.message = "Field Triage | Party recovery requested."
    end
    return output
end

return {api_version = 1, on_victory = victory}
