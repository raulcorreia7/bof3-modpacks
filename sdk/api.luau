--!strict
-- The Enhanced host supplies only these v1 fields and freezes all input tables.
export type Victory = {
    read api_version: number, read seed: number,
    read area: number, read encounter: number, read battle_count: number, read turns: number,
    read exp: number, read zenny: number, read wounded: number, read fallen: number,
    read party_count: number, read enemy_count: number,
}
export type Member = {
    read id: number, read level: number, read hp: number, read max_hp: number,
    read ap: number, read max_ap: number,
}
export type Enemy = {
    read slot: number, read type: number,
    read hp: number, read max_hp: number, read status: number,
}
export type World = {
    read scenario_id: number, read scenario_step: number, read zenny: number, read battle_count: number,
    read party: {read [number]: Member}, read position: {read x: number, read y: number}?,
    read battle: {
        read encounter: number, read round: number, read random: boolean,
        read enemies: {read [number]: Enemy},
    }?,
}
export type Context = {
    read api_version: number,
    read hook: "on_session_start" | "on_area_enter" | "on_victory" | "on_battle_start" | "on_battle_round" | "on_battle_commands",
    read plugin: {read id: string},
    read seed: number,
    read game: {
        read area: number, read frame: number, read widescreen: boolean,
        read fast_forward: boolean, read victory: Victory?, read world: World?,
    },
    read features: {read [string]: boolean?},
    read permissions: {
        read message: boolean, read rewards: boolean,
        read restore_party: boolean, read auto_battle: boolean,
        read fortify: boolean?, read consumable: boolean?, read cue: boolean?,
    },
}
export type Output = {
    read message: string?, read cue: ("move" | "confirm" | "cancel")?,
    read exp: number?, read zenny: number?, read consumable: number?,
    read restore_party: boolean?, read auto_battle: boolean?, read fortify: number?,
}
export type Callback = (Context) -> Output?
export type Plugin = {
    read api_version: number,
    read on_session_start: Callback?, read on_area_enter: Callback?,
    read on_battle_start: Callback?, read on_battle_round: Callback?,
    read on_battle_commands: Callback?, read on_victory: Callback?,
}

return {}
