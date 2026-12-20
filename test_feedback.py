"""Run feedback callbacks in the Luau CLI without loading a save or a controller."""

import subprocess
import tempfile
import unittest
from pathlib import Path


def replay(pack, steps):
    script = Path(__file__).parent / "packs" / pack / "scripts/control.luau"
    host = """
local events, messages, motors = {}, {}, {}
local mods = {
    settings = {}, storage = {},
    on = function(name, callback) events[name] = callback end,
    filter = function() end,
}
local ally = { hp = 10, max_hp = 100 }
local game = {
    message = function(text) table.insert(messages, text) end,
    battle = {
        state = function() return { active = true, party_count = 1 } end,
        get = function() return ally end,
    },
}
local input = { rumble = function(_, _, ms) table.insert(motors, ms) end }
"""
    with tempfile.TemporaryDirectory() as folder:
        program = Path(folder) / "feedback.luau"
        program.write_text(host + script.read_text() + "\n" + steps)
        subprocess.run(["luau", program], check=True)


class FeedbackTests(unittest.TestCase):
    def test_chain_milestones(self):
        replay(
            "battle-chain",
            """
for i = 1, 8 do events["battle.end"](1) end
assert(#messages == 3 and mods.storage.chain == 5)
events["battle.end"](0)
events["battle.end"](1)
assert(#messages == 4 and mods.storage.chain == 1)
""",
        )

    def test_heartbeat(self):
        replay(
            "haptic-feedback",
            """
events.frame(6)
events.frame(16)
assert(#motors == 2)
events.frame(66)
ally.hp = 100
events.frame(76)
assert(#motors == 3)
ally.hp = 10
events.frame(126)
mods.settings.heartbeat = false
events.frame(127)
mods.settings.heartbeat = true
events.frame(136)
assert(#motors == 4)
events.frame(186)
events["battle.end"](1)
events.frame(196)
assert(#motors == 5)
""",
        )


if __name__ == "__main__":
    unittest.main()
