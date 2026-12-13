--!strict
local api = require("../sdk/api")
type Callback = (api.Context) -> unknown
local nightfall = require("../nightfall/scripts/plugin")
local callbacks: {Callback} = {
    require("../auto-battle/scripts/plugin").on_battle_start,
    require("../auto-battle/scripts/plugin").on_battle_commands,
    require("../bounty/scripts/plugin").on_battle_start,
    require("../bounty/scripts/plugin").on_victory,
    nightfall.on_session_start,
    nightfall.on_area_enter,
    nightfall.on_battle_round,
    nightfall.on_battle_commands,
    nightfall.on_victory,
    require("../second-wind/scripts/plugin").on_victory,
    require("../shared-training/scripts/plugin").on_victory,
}
return callbacks
