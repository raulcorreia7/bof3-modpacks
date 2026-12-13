--!strict
-- The host decides when a command menu is eligible and handles manual cancellation.
type CommandContext = {read permissions: {read auto_battle: boolean}}
type Victory = {
    read encounter: number, read battle_count: number, read turns: number,
    read exp: number, read zenny: number, read party_count: number,
    read enemy_count: number, read wounded: number, read fallen: number,
}
type VictoryContext = {
    read seed: number,
    read game: {read victory: Victory?},
    read permissions: {read message: boolean, read consumable: boolean?, read rewards: boolean},
}
type Reward = {consumable: number?, message: string?, zenny: number?}

type Member = {read hp: number, read max_hp: number}
type StartContext = {
    read game: {read world: {read battle_count: number, read party: {read [number]: Member}}?},
    read permissions: {read message: boolean, read cue: boolean?},
}

-- Start warning grows more conservative as fights accumulate. Manual input still wins.
local function start(ctx: StartContext): {message: string, cue: string?}?
    local world = ctx.game.world
    if not ctx.permissions.message or not world then
        return nil
    end
    local threshold = 20 + math.min(20, math.floor(world.battle_count / 5))
    for _, member in world.party do
        if member.max_hp > 0 and member.hp * 100 <= member.max_hp * threshold then
            return {
                message = "Low HP | Hold Cancel for manual tactics. Heal before pressing on.",
                cue = if ctx.permissions.cue then "cancel" else nil,
            }
        end
    end
    return nil
end

local function commands(ctx: CommandContext): {auto_battle: boolean}?
    if not ctx.permissions.auto_battle then
        return nil
    end
    return {auto_battle = true}
end

local function reward(ctx: VictoryContext, win: Victory, drill: string, item: number, supply: string): Reward?
    local tier = math.min(4, math.floor((win.battle_count - 20) / 15))
    local base = 2 + (ctx.seed + math.floor(win.battle_count / 5)) % 3
    local bonus = 0
    if ctx.permissions.rewards and win.zenny > 0 then
        bonus = math.clamp(9999999 - win.zenny, 0, base * 2 ^ tier)
    end
    local consumable = if ctx.permissions.consumable then item else nil
    if bonus == 0 and not consumable then
        return nil
    end
    local line = "Auto drill: " .. drill
    if consumable then line ..= " | " .. supply .. " if space" end
    if bonus > 0 then line ..= " | +" .. bonus .. " Z" end
    return {
        consumable = consumable,
        message = if ctx.permissions.message then line else nil,
        zenny = if bonus > 0 then bonus else nil,
    }
end

local function victory(ctx: VictoryContext): Reward?
    local win = ctx.game.victory
    if not win or win.encounter ~= 0
        or win.battle_count < 20 or win.battle_count % 5 ~= 0
        or win.party_count < 2 or win.fallen ~= 0 or (win.exp <= 0 and win.zenny <= 0)
    then
        return nil
    end
    if win.enemy_count >= 3 and win.turns >= 1 and win.turns <= 2 then
        return reward(ctx, win, "Break Ranks", 10, "Antidote")
    end
    if win.enemy_count == 2 and win.turns == 3 and win.wounded == 0 then
        return reward(ctx, win, "Hold Ground", 3, "Healing Herb")
    end
    return nil
end

return {api_version = 1, on_battle_start = start, on_battle_commands = commands, on_victory = victory}
