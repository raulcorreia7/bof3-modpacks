# Install and play with packs

Use your own USA game disc and an
[Enhanced desktop release](https://github.com/raulcorreia7/bof3-downloads/releases). The
[README](../README.md#gamers) lists the packs.

## Get a pack in game

1. For additional packs, pause Enhanced desktop and open **Game → Mod Store**. Select
   **Refresh Catalog** to connect.
1. Choose a pack, check its source and description, and confirm the install. Install one pack at a
   time.
1. When the store reports **Installed. Enable in Mods.**, go back to **Game → Mods** and enable it.

Opening the store makes no network request until you select **Refresh Catalog**. Enhanced checks the
listed size and SHA-256 digest before installing. Choose publishers and catalogs you trust.

## Install by hand

Copy the individual `.pk4` files into `mods/` next to the executable and launch
Enhanced. Keep the archives intact. The Mods menu can enable several gameplay scripts together and
one pack each for display, theme, and language. Selecting a different pack of the same kind replaces
the active display, theme, or language pack. A changed payload requires enabling the pack again.
Classic and Enhanced in `--vanilla` mode leave the packs inactive.

## Try a single run

Replace the disc and executable paths in this example. An explicit `--mod` selection takes
precedence over the saved selection for that run. Use a separate save folder for scripts that change
rewards or recovery. Those effects remain in any game saves you make while playing.

```sh
mkdir -p nightfall-saves
BOF3_SAVE_DIR="$PWD/nightfall-saves" ./bof3-enhanced "/path/to/game.cue" \
  --mods-dir ./mods --mod ember-hd --mod nightfall --victory-seed 42
```

Keep manual save states and their sibling `.mods` files together. The sidecar records the enabled
pack fingerprints and seed. Enhanced warns if they differ when you load the state. Enable matching
packs yourself in **Game → Mods**. Loading a state leaves your active selection in place.
