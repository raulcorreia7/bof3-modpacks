"""Exercise the seed boundaries, dialogue and generated scripts in release packs."""

import subprocess
import sys
import tempfile
import tomllib
import zipfile
from pathlib import Path

from build import PACKS, PLUGIN, RUNTIME, SCRIPT


def check_bonus(script: str, *, pacts: bool = True) -> None:
    assert script.startswith("--!strict\n") and len(script.encode()) <= 8192
    cases = (
        "local pacts = "
        + str(pacts).lower()
        + """
assert(type(bonus) == "function")
local rewards = {{8, 4}, {5, 8}, {6, 6}, {9, 5}, {4, 12}, {7, 10}}
local function check(win, index)
    local turns, wounded, fallen = win.turns, win.wounded, win.fallen
    local goals = {
        turns == 1 or turns == 2, fallen == 0, wounded > 0,
        turns >= 3 and turns <= 5, wounded + fallen == 0, turns >= 4,
    }
    local last = wounded > 0 and fallen == 0
    local earned = if pacts and goals[index] then rewards[index] else {0, 0}
    local exp, cash = bonus(win)
    assert(exp == earned[1] + (if last then wounded * 5 else 0))
    assert(cash == earned[2] + (if last then 3 else 0))
    local again, coins = bonus(win)
    assert(again == exp and coins == cash)
end
for wounded = 0, 3 do
    for fallen = 0, 3 - wounded do
        for turns = 0, 6 do
            for index = 1, 6 do
                check({seed=42, area=6, battle_count=index+5, turns=turns,
                       wounded=wounded, fallen=fallen}, index)
            end
        end
    end
end
check({seed=43, area=6, battle_count=6, turns=7, wounded=1, fallen=0}, 2)
check({seed=42, area=7, battle_count=6, turns=7, wounded=1, fallen=0}, 6)
check({seed=2147483647, area=255, battle_count=4294967295, turns=4, wounded=1, fallen=0}, 2)
"""
    )
    with tempfile.TemporaryDirectory() as folder:
        source = Path(folder) / "bonus.luau"
        source.write_text(script, encoding="utf-8")
        analyzer = Path(sys.argv[1]).with_name("luau-analyze")
        if analyzer.is_file():
            subprocess.run([analyzer, source], check=True)
        harness = f"local bonus = (function()\n{script}\nend)()\n{cases}"
        source.write_text(harness, encoding="utf-8")
        subprocess.run([sys.argv[1], source], check=True)


def check_scout(config: dict) -> None:
    assert set(config) == {"young", "adult"}
    for age in config.values():
        assert set(age) == {"scout", "critical", "fallen"}
        for line in age.values():
            assert 1 <= len(line) <= 42 and line.isascii() and line.isprintable()
    assert config["young"] != config["adult"]


for key, profiles in PACKS.items():
    with zipfile.ZipFile(f"dist/bof3-{key}.pk4") as pack:
        assert pack.testzip() is None
        assert set(pack.namelist()) == {
            SCRIPT,
            *([PLUGIN] if key in RUNTIME else []),
            "mod.toml",
            "README.md",
            *(f"{name}.toml" for name in profiles),
        }
        assert pack.read(SCRIPT).startswith(b"--!strict\n")
        for profile in profiles:
            config = tomllib.loads(pack.read(f"{profile}.toml").decode())
            assert ("expedition" in config) == (key == "nightfall")
            if key == "teepo":
                check_scout(config)
                continue
            assert config["video"]["display_effect"] == (
                "cool_shadows"
                if key == "nightfall"
                else "off"
                if profile == "light"
                else "selective_glow"
            )
            assert ("glow" in config) == (profile == "aurora")
            if profile == "aurora":
                assert config["video"]["display_effect"] == "selective_glow"
                assert config["glow"]["colors"] == [0xC073FF, 0xFFE593]
            if key == "nightfall":
                run = config["expedition"]
                assert run["combat"] is True and run["hunt"] is True
                assert 1 <= run["soul"] <= 3 and 1 <= run["weapon"] <= 3
                if profile != "eclipse":
                    assert run["soul"] == run["weapon"] == run["path"] + 1
                hints = run["story_hints"]
                assert len(hints) == 6
                titles = (
                    "Swift Fang",
                    "Hold Fast",
                    "Red Thread",
                    "Third Bell",
                    "Dawn Guard",
                    "Long Watch",
                )
                for hint, title in zip(hints, titles, strict=True):
                    assert hint.startswith(title) and len(hint) <= 42
                    assert hint.isascii() and hint.isprintable()
                check_bonus(run["victory_script"])

command = [sys.argv[1], f"nightfall/{SCRIPT}", "-a", "eclipse"]
last = subprocess.check_output([*command, "42", "1", "last-light"], text=True)
run = tomllib.loads(last)["expedition"]
assert "story_hints" not in run
check_bonus(run["victory_script"], pacts=False)
drafts = set()
gear = set()
for seed in (*range(1, 21), 2147483647):
    args = [*command, str(seed)]
    profile = subprocess.check_output(args, text=True)
    assert profile == subprocess.check_output(args, text=True)
    run = tomllib.loads(profile)["expedition"]
    assert run["seed"] == seed and 0 <= run["path"] <= 2 and 1 <= run["charm"] <= 3
    assert 1 <= run["soul"] <= 3 and 1 <= run["weapon"] <= 3
    drafts.add((run["path"], run["charm"]))
    gear.add((run["soul"], run["weapon"]))
assert len(drafts) >= 5 and len(gear) >= 5
for invalid in ("0", "-1", "2.5", "2147483648", "oops"):
    assert (
        subprocess.run([*command, invalid], check=False, capture_output=True).returncode
        != 0
    )

palette = [sys.argv[1], "ember-hd/scripts/main.luau", "-a", "aurora"]
for size in range(1, 5):
    colors = ["30D5C8", "ffbf00", "000001", "ffffff"][:size]
    result = subprocess.check_output([*palette, *colors], text=True)
    assert tomllib.loads(result)["glow"]["colors"] == [
        int(color, 16) for color in colors
    ]
for invalid in (["bad"], ["12XYZ3"], ["FFFFFF"] * 5):
    result = subprocess.run([*palette, *invalid], check=False, capture_output=True)
    assert result.returncode and not result.stdout
