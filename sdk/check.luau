--!strict
-- Check the module from outside the game. The in-game VM does not load dependencies.
local api = require("./api")
local plugin = require("./scripts/plugin")
local scout: api.Callback = plugin.on_battle_round
assert(plugin.api_version == 1)
local context: api.Context = {
    api_version = 1, hook = "on_battle_round", seed = 42, plugin = {id = "round-scout"},
    features = {},
    permissions = {message = true, rewards = false, auto_battle = false, restore_party = false},
    game = {
        area = 29, frame = 500, widescreen = false, fast_forward = false,
        world = {
            scenario_id = 1, scenario_step = 0, zenny = 25, battle_count = 4,
            party = {}, battle = {
                round = 1, encounter = 0, random = true, enemies = {
                    {slot = 3, type = 1, hp = 48, max_hp = 48, status = 0},
                    {slot = 4, type = 1, hp = 0, max_hp = 48, status = 0},
                },
            },
        },
    },
}
local result = scout(context)
assert(result and result.message == "Scout report | Foes standing: 1")
