"""Replay shared Enhanced hooks in Luau with isolated per-pack state."""

import subprocess
import tempfile
import unittest
from pathlib import Path

from build import ROOT, SCRIPT_PACKS

HOST = """
local events, filters, packs = {}, {}, {}
local function register(callbacks)
    return function(name, callback)
        callbacks[name] = callbacks[name] or {}
        table.insert(callbacks[name], callback)
    end
end
local function host(id)
    local api = {
        storage = {}, settings = {}, cap = function() end,
        rng = function(low) return low end,
        on = register(events), filter = register(filters),
    }
    packs[id] = api
    return api
end
local function emit(name, ...)
    for _, callback in ipairs(events[name]) do callback(...) end
end
local function filter(name, value, ...)
    for _, callback in ipairs(filters[name]) do value = callback(value, ...) end
    return value
end

local state = { active = true, party_count = 3, enemy_count = 0, formation = 0, boss = 0 }
local win = { party_count = 3, fallen = 0, wounded = 0, turns = 4, battle_count = 40, enemy_count = 2 }
local restores, items = 0, {}
local party = { restore = function(hp, ap)
    assert(hp == 100 and ap == 100)
    restores += 1
end }
local inventory = { grant = function(category, id, n)
    assert(category == 0 and n == 1)
    table.insert(items, id)
end }
local input = { rumble = function() end }
local stats = { hp = 100, max_hp = 100, agility = 80, power = 30, defense = 30,
    intelligence = 30, critical = 3, reprisal = 2, exp = 20, zenny = 30, drop = 0, steal = 0 }
local slots = {}
for i = 0, 4 do slots[i] = table.clone(stats) end
local game = {
    message = function() end, victory = function() return win end,
    battle = {
        state = function() return state end,
        get = function(slot)
            assert(slot < 3 + state.enemy_count)
            return slots[slot]
        end,
        patch = function(slot, fields)
            for key, value in pairs(fields) do slots[slot][key] = value end
        end,
    },
}
"""


def replay(steps):
    parts = [HOST]
    for key in sorted(SCRIPT_PACKS):
        source = ROOT / "packs" / key / "scripts/control.luau"
        parts.extend([f'do local mods = host("{key}")', source.read_text(), "end"])
    with tempfile.TemporaryDirectory() as folder:
        program = Path(folder) / "gameplay.luau"
        program.write_text("\n".join([*parts, steps]))
        subprocess.run(["luau", program], check=True)


class GameplayTests(unittest.TestCase):
    def test_rewards_and_omens(self):
        replay("""
for _ = 1, 3 do emit("battle.end", 1) end
local remix = packs["seeded-remix"]
remix.storage.omen = 5
assert(filter("reward.exp", 100, 0) == 538)
assert(filter("reward.exp", 100, 4) == 100)
assert(filter("reward.zenny", 100, 0) == 163)
assert(filter("battle.learn_chance", 40) == 10)
emit("party.skill_learned")
assert(packs["battle-chain"].storage.learn_pity == 0)
emit("party.rest")
remix.storage.omen = 4
assert(filter("field.walk_speed", 3, 0, 1) == 4)
assert(filter("field.walk_speed", 3, 0, 0) == 3)
remix.settings.swift_stride_speed = false
assert(filter("field.walk_speed", 3, 0, 1) == 3)
assert(filter("field.encounter", 100) == 135)
remix.settings.swift_stride_speed = true
assert(filter("field.walk_speed", 3, 0, 1) == 4)
packs["tactical-hard"].settings.tactical_rewards = false
assert(filter("reward.exp", 3000, 0) == 4000)
win.fallen = 2
assert(filter("reward.exp", 3000, 0) == 3000)
""")

    def test_recovery_and_consumables(self):
        replay("""
win.wounded = 3
emit("battle.end", 2)
assert(restores == 0 and #items == 0)
emit("battle.end", 1)
assert(restores == 2 and #items == 0)
win.turns = 3
emit("battle.end", 1)
assert(restores == 3 and #items == 1 and items[1] == 4)
win.wounded, win.turns = 0, 2
emit("battle.end", 1)
assert(restores == 4 and #items == 2 and items[2] == 13)
""")

    def test_elite_then_tactical_scaling(self):
        replay("""
emit("battle.before", 0)
for i = 0, 1 do
    emit("battle.enemy_spawn", i)
    state.enemy_count += 1
end
emit("battle.enemies_ready", 0)
assert(slots[3].max_hp == 100 and slots[4].max_hp == 145)
emit("battle.start")
assert(slots[3].max_hp == 130 and slots[4].max_hp == 189)
assert(slots[4].exp == 30)
assert(filter("battle.damage", 100, 4, 0) == 120)
assert(filter("battle.damage", 100, 0, 4) == 90)
assert(filter("battle.damage", -20, 0, 4) == -20)
emit("battle.before", 1)
state.formation = 1
emit("battle.enemy_spawn", 0)
emit("battle.enemies_ready", 1)
assert(slots[3].max_hp == 130)
""")


if __name__ == "__main__":
    unittest.main()
