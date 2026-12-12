"""Exercise the seed boundaries and generated content of both release packs."""

import subprocess
import sys
import tomllib
import zipfile

from build import PACKS, SCRIPT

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
            assert config["video"]["display_effect"] in ("off", "ember", "nightfall")

command = [sys.argv[1], f"nightfall/{SCRIPT}", "-a", "eclipse"]
drafts = set()
for seed in (*range(1, 21), 2147483647):
    args = [*command, str(seed)]
    profile = subprocess.check_output(args, text=True)
    assert profile == subprocess.check_output(args, text=True)
    run = tomllib.loads(profile)["expedition"]
    assert run["seed"] == seed and 0 <= run["path"] <= 2 and 1 <= run["charm"] <= 3
    drafts.add((run["path"], run["charm"]))
assert len(drafts) >= 5
for invalid in ("0", "-1", "2.5", "2147483648", "oops"):
    assert subprocess.run([*command, invalid], check=False, capture_output=True).returncode != 0
