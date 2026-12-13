--!strict
-- The host decides when a command menu is eligible and handles manual cancellation.
type CommandContext = {read permissions: {read auto_battle: boolean}}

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

return {api_version = 1, on_battle_start = start, on_battle_commands = commands}
