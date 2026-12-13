--!strict
type Victory = {
    read exp: number, read fallen: number, read party_count: number?,
    read enemy_count: number?, read battle_count: number?,
}
type Context = {
    read seed: number?,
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

    -- The training boost doubles every five battles, from one to sixteen points.
    local battles = win.battle_count or 0
    local boost = 2 ^ math.min(4, battles // 5)
    local roll = (5 * (ctx.seed or 0) + 7 * battles + (battles % 97) ^ 2 + 5) % 6
    local outnumbered = win.fallen == 0 and (win.enemy_count or 0) > win.party_count
    local rate = if win.battle_count then math.min(50, 29 + boost + roll + (if outnumbered then 5 else 0)) else 50

    -- Use the smallest pool that reaches the target after rounding each share up.
    local share = (win.exp + living - 1) // living
    local target = share + ((win.exp - share) * rate + 99) // 100
    local needed = (target - 1) * living + 1 - win.exp
    local headroom = MAX_REWARD - win.exp
    local request = if needed < MAX_BONUS then needed else MAX_BONUS
    local extra = if request < headroom then request else headroom
    if extra <= 0 or (win.exp + extra + living - 1) // living <= share then
        return nil
    end

    local output: Output = {exp = extra}
    if ctx.permissions.message then
        local label = if win.battle_count then " " .. rate .. "%" else ""
        output.message = "Shared Training" .. label .. " | +" .. extra .. " EXP to share."
    end
    return output
end

return {api_version = 1, on_victory = victory}
