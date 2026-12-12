--!strict
type Context = {
    read permissions: {read rewards: boolean, read message: boolean},
    read game: {read victory: {read exp: number, read zenny: number}?},
}
type Output = {exp: number, zenny: number, message: string?}

local function bonus(pool: number): number
    if pool <= 0 or pool >= 9999999 then
        return 0
    end
    local extra = if pool > 1000 then 1000 else pool
    return if extra + pool > 9999999 then 9999999 - pool else extra
end

local function victory(ctx: Context): Output?
    local win = ctx.game.victory
    if not win or not ctx.permissions.rewards then
        return nil
    end
    local exp, cash = bonus(win.exp), bonus(win.zenny)
    if exp == 0 and cash == 0 then
        return nil
    end
    local output: Output = {exp = exp, zenny = cash}
    if ctx.permissions.message then
        output.message = "Bounty | +" .. exp .. " EXP, +" .. cash .. " Zenny"
    end
    return output
end

return {api_version = 1, on_victory = victory}
