--!strict
-- Use just the fields you need. The external check verifies that the host provides them.
type Context = {
    read permissions: {read message: boolean},
    read game: {read world: {read battle: {
        read round: number, read enemies: {read [number]: {read hp: number}},
    }?}?},
}

type Output = {
    read message: string?, read cue: ("move" | "confirm" | "cancel")?,
    read exp: number?, read zenny: number?, read consumable: number?,
    read restore_party: boolean?, read auto_battle: boolean?, read fortify: number?,
}

local function scout(ctx: Context): Output?
    local world = ctx.game.world
    local battle = if world then world.battle else nil
    if not ctx.permissions.message or not battle or battle.round ~= 1 then
        return nil
    end
    local count = 0
    for _, enemy in battle.enemies do
        if enemy.hp > 0 then count += 1 end
    end
    if count > 0 then
        return {message = "Scout report | Foes standing: " .. count}
    end
    return nil
end

return {api_version = 1, on_battle_round = scout}
