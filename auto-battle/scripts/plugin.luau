--!strict
-- The host decides when a command menu is eligible and handles manual cancellation.
type Context = {read permissions: {read auto_battle: boolean}}
type Output = {auto_battle: boolean}

local function commands(ctx: Context): Output?
    if not ctx.permissions.auto_battle then
        return nil
    end
    return {auto_battle = true}
end

return {api_version = 1, on_battle_commands = commands}
