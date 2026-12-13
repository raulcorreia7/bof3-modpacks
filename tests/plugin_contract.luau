--!strict
-- The Enhanced host supplies only these v1 fields and freezes all input tables.
type Victory = {
    read api_version: number, read seed: number,
    read area: number, read encounter: number, read battle_count: number, read turns: number,
    read exp: number, read zenny: number, read wounded: number, read fallen: number,
    read party_count: number, read enemy_count: number,
}
type Context = {
    read api_version: number,
    read hook: "on_session_start" | "on_area_enter" | "on_victory" | "on_battle_commands",
    read plugin: {read id: string},
    read seed: number,
    read game: {
        read area: number, read frame: number, read widescreen: boolean,
        read fast_forward: boolean, read victory: Victory?,
    },
    read features: {read [string]: boolean?},
    read permissions: {
        read message: boolean, read rewards: boolean,
        read restore_party: boolean, read auto_battle: boolean,
    },
}
type Callback = (Context) -> unknown
local nightfall = require("../nightfall/scripts/plugin")
local teepo = require("../teepo/scripts/plugin")
local wildcard = require("../wildcard/scripts/plugin")
local callbacks: {Callback} = {
    require("../auto-battle/scripts/plugin").on_battle_commands,
    require("../bounty/scripts/plugin").on_victory,
    require("../field-triage/scripts/plugin").on_victory,
    nightfall.on_session_start,
    nightfall.on_area_enter,
    nightfall.on_victory,
    require("../second-wind/scripts/plugin").on_victory,
    require("../shared-training/scripts/plugin").on_victory,
    teepo.on_session_start,
    teepo.on_area_enter,
    teepo.on_victory,
    wildcard.on_area_enter,
    wildcard.on_victory,
}
return callbacks
