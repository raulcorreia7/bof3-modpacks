--!strict
type Context = {
    read permissions: {read restore_party: boolean?, read message: boolean},
    read game: {read victory: {read fallen: number}?},
}
type Output = {restore_party: boolean, message: string?}

local function victory(ctx: Context): Output?
    if not ctx.permissions.restore_party or not ctx.game.victory then
        return nil
    end
    local output: Output = {restore_party = true}
    if ctx.permissions.message then
        output.message = "Second Wind | Party recovery requested."
    end
    return output
end

return {api_version = 1, on_victory = victory}
