# Round Scout · Enhanced RC3

This starter counts living enemies at the first command menu of round one. It leaves stats and rewards alone.

1. Open `scripts/plugin.luau`. Edit the message or the condition that triggers it.
2. Check the fields you need in `api.luau`. Read the hook and permission tables in the Enhanced
   desktop guide at `docs/plugin-luau.md`.
3. With Luau 0.750 on your path, run these commands from this folder.

```sh
luau-analyze --mode=strict check.luau scripts/plugin.luau
luau check.luau
```

The example checks one live enemy and one defeated enemy. Change the expected result in
`check.luau` when you change the behavior. To test the script directly, launch Enhanced with
`--plugin /path/to/scripts/plugin.luau` and your disc. For a pack, give your project a distinct
ID in `mod.toml`, then package the manifest and script from this directory.

```sh
python3 -m zipfile -c round-scout.zip mod.toml scripts
mv round-scout.zip bof3-round-scout.pk4
```

Copy the PK4 into `mods/` beside Enhanced, restart and enable **Round Scout** under **Game → Mods**.
Only the plugin runs in the game. Keep the type definitions and test outside your PK4. Unlike the
Luau CLI, the in-game VM has no module loader. Each call gets a fresh VM and read-only state.

## License

MIT, copyright (c) 2026 Raúl Correia and BOF3 contributors; the full text is `LICENSE` in the
bof3-modpacks source.
