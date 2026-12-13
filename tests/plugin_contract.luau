--!strict
local api = require("../sdk/api")
type Callback = (api.Context) -> unknown
local nightfall = require("../nightfall/scripts/plugin")
local teepo = require("../teepo/scripts/plugin")
local wildcard = require("../wildcard/scripts/plugin")
local callbacks: {Callback} = {
    require("../auto-battle/scripts/plugin").on_battle_start,
    require("../auto-battle/scripts/plugin").on_battle_commands,
    require("../auto-battle/scripts/plugin").on_victory,
    require("../bounty/scripts/plugin").on_battle_start,
    require("../bounty/scripts/plugin").on_victory,
    require("../field-triage/scripts/plugin").on_victory,
    nightfall.on_session_start,
    nightfall.on_area_enter,
    nightfall.on_battle_round,
    nightfall.on_battle_commands,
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
