"""Exercise the seed boundaries, dialogue and generated scripts in release packs."""

import subprocess
import sys
import tempfile
import tomllib
import zipfile
from pathlib import Path

from build import PACKS, SCRIPT


def check_bonus(script: str) -> None:
    assert script.startswith("--!strict\n") and len(script.encode()) <= 8192
    cases = """
assert(type(bonus) == "function")
for wounded = 0, 3 do
    for fallen = 0, 3 - wounded do
        local exp, cash = bonus({wounded = wounded, fallen = fallen})
        local active = wounded > 0 and fallen == 0
        assert(exp == (if active then wounded * 5 else 0))
        assert(cash == (if active then 3 else 0))
    end
end
"""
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
            assert config["video"]["display_effect"] in ("off", "ember", "nightfall")
            assert ("ember" in config) == (profile == "aurora")
            if profile == "aurora":
                assert config["video"]["display_effect"] == "ember"
                assert config["ember"]["colors"] == [0xC073FF, 0xFFE593]
            if key == "nightfall":
                run = config["expedition"]
                assert run["combat"] is True and run["hunt"] is True
                assert 1 <= run["soul"] <= 3 and 1 <= run["weapon"] <= 3
                if profile != "eclipse":
                    assert run["soul"] == run["weapon"] == run["path"] + 1
                check_bonus(run["victory_script"])

command = [sys.argv[1], f"nightfall/{SCRIPT}", "-a", "eclipse"]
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
