"""Run feedback callbacks in the Luau CLI without loading a save or a controller."""

import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path


def replay(pack, steps):
    script = (
        Path(__file__).resolve().parent.parent / "packs" / pack / "scripts/control.luau"
    )
    host = """
local events, filters, messages = {}, {}, {}
local mods = {
    settings = {}, storage = {},
    on = function(name, callback) events[name] = callback end,
    filter = function(name, callback) filters[name] = callback end,
}
local game = {
    message = function(text) table.insert(messages, text) end,
    battle = {
        state = function() return { active = true, party_count = 1 } end,
    },
}
"""
    with tempfile.TemporaryDirectory() as folder:
        program = Path(folder) / "feedback.luau"
        program.write_text(host + script.read_text() + "\n" + steps)
        subprocess.run(["luau", program], check=True)


@unittest.skipUnless(shutil.which("luau"), "luau CLI not installed")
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


if __name__ == "__main__":
    unittest.main()
