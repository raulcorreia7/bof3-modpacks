--!strict
type Victory = {
    read area: number, read turns: number, read wounded: number, read fallen: number,
    read exp: number, read zenny: number,
}
type Context = {
    read seed: number,
    read game: {read area: number, read victory: Victory?},
    read permissions: {read rewards: boolean, read message: boolean},
}
type Output = {message: string?, exp: number?, zenny: number?}

local function die(seed: number, area: number): number
    return ((seed % 65521 * 37 + area * 71 + area * area * 18) % 65521) % 6 + 1
end

local function enter(ctx: Context): Output?
    if not ctx.permissions.message or not ctx.permissions.rewards then
        return nil
    end
    local roll = die(ctx.seed, ctx.game.area)
    return {message = "Wildcard | Die " .. roll .. " + turns + wounded + twice fallen. Hit 7. Bust over 10!"}
end

local function stake(pool: number, percent: number): number
    if pool <= 0 or pool > 9999999 then
        return 0
    end
    local product = pool * (if percent < 0 then -percent else percent)
    local magnitude = (product - product % 100) / 100
    if magnitude < 1 then
        magnitude = 1
    elseif magnitude > 1000 then
        magnitude = 1000
    end
    if percent < 0 then
        return if magnitude >= pool then 1 - pool else -magnitude
    end
    return if pool + magnitude > 9999999 then 9999999 - pool else magnitude
end

local function signed(n: number): string
    return (if n < 0 then "" else "+") .. n
end

local function victory(ctx: Context): Output?
    local win = ctx.game.victory
    if not win or not ctx.permissions.rewards then
        return nil
    end
    local score = die(ctx.seed, win.area) + win.turns + win.wounded + 2 * win.fallen
    local face, expRate, cashRate = "Pickpocket", -10, 25
    if score == 7 then
        face, expRate, cashRate = "Lucky seven", 100, 100
    elseif score > 10 then
        face, expRate, cashRate = "Bust", -25, -25
    elseif score > 7 then
        face, expRate, cashRate = "Scholar", 25, -10
    end
    local exp, cash = stake(win.exp, expRate), stake(win.zenny, cashRate)
    if exp == 0 and cash == 0 then
        return nil
    end
    local out: Output = {exp = exp, zenny = cash}
    if ctx.permissions.message then
        out.message = "Wildcard | " .. score .. " " .. face .. " | " .. signed(exp) .. " EXP, " .. signed(cash) .. " Zenny"
    end
    return out
end

return {api_version = 1, on_area_enter = enter, on_victory = victory}
