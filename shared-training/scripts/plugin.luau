--!strict
type Victory = {read exp: number, read fallen: number, read party_count: number?}
type Context = {
    read permissions: {read rewards: boolean, read message: boolean},
    read game: {read victory: Victory?},
}
type Output = {exp: number, message: string?}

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

    -- The game rounds the divided pool up; use the smallest pool that reaches the target.
    local share = (win.exp + living - 1) // living
    local target = share + (win.exp - share + 1) // 2
    local needed = (target - 1) * living + 1 - win.exp
    local headroom = MAX_REWARD - win.exp
    local request = if needed < MAX_BONUS then needed else MAX_BONUS
    local extra = if request < headroom then request else headroom
    if extra <= 0 or (win.exp + extra + living - 1) // living <= share then
        return nil
    end

    local output: Output = {exp = extra}
    if ctx.permissions.message then
        output.message = "Shared Training | +" .. extra .. " EXP to share."
    end
    return output
end

return {api_version = 1, on_victory = victory}
