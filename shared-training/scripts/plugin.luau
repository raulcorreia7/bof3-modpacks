--!strict
type Victory = {
    read exp: number, read fallen: number, read party_count: number?,
}
type Context = {
    read permissions: {read rewards: boolean},
    read game: {read victory: Victory?},
}
type Output = {exp: number}

local MAX_BONUS = 1000
local MAX_REWARD = 9999999

local function victory(ctx: Context): Output?
    local win = ctx.game.victory
    if not ctx.permissions.rewards or not win or not win.party_count
        or win.exp <= 0 or win.exp >= MAX_REWARD then
        return nil
    end
    local living = win.party_count - win.fallen
    if living < 2 then
        return nil
    end

    -- Every survivor receives the share a solo winner would have received:
    -- top the pool up to exp per survivor, within the host's caps. Silent.
    local extra = math.min(win.exp * (living - 1), MAX_BONUS, MAX_REWARD - win.exp)
    local share = (win.exp + living - 1) // living
    if extra <= 0 or (win.exp + extra + living - 1) // living <= share then
        return nil
    end
    return {exp = extra}
end

return {api_version = 1, on_victory = victory}
