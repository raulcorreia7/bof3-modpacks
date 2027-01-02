# Edit game data in Enhanced

Create a private ZIP pack that changes named game records. The editor reads the USA
disc’s prepared JSON. It never writes to the original tables, disc or save files.
Playing with changed prices, rewards or growth can affect a later save. Use a
separate test memory card until you have checked the results.

## Open the editor

Run these commands from the mods source directory. Use a prepared workspace
with `work/t2-prepared/data/tables` and `work/t2-prepared/data/encounters`.

```sh
python -m studio game_data index "$ROOT" "$ROOT/data"
```

This creates `data/index.json` and `data/index.sha256` for the shared Rust
editor. The server verifies the publication digest before making the catalog
available. Keep both files with your private disc assets. Regenerate them after
preparing a new disc. The pack builder always checks edits against the
workspace’s prepared inputs.

## Make a small mod

Save the following as `herb-test.json`. It changes Healing Herb’s price and
the EXP reward of the Miner template in area 024. The area appears as
the integer `24` in JSON. The first enemy record in that area has slot
`0` even though the displayed enemy ID is `25`.

```json
{
  "version": 1,
  "id": "herb-test",
  "name": "Herb and mine test",
  "changes": [
    {"table": "items", "id": 3, "fields": {"price": 17}},
    {"table": "enemies", "area": 24, "id": 0, "fields": {"exp": 22}}
  ]
}
```

```sh
python -m studio game_data build "$ROOT" herb-test.json "$ROOT/edits/test-mods/herb-test.zip"
```

Use a new filename for each export. A build creates a reproducible ZIP-format
ZIP pack. It does not install or activate it. To try it from a shell, point
`BINARY` to Enhanced and `DISC` to the USA CUE file. Use a fresh private
directory for `TEST_SAVES`.

```sh
BOF3_SAVE_DIR="$TEST_SAVES" "$BINARY" --mods-dir "$ROOT/edits/test-mods" --mod herb-test "$DISC"
```

Check the shop price and revisit the mine. Quit and omit the mod to compare
the stock rules. An already spawned enemy keeps its live stats. An EXP
reward only appears when the game awards it.

## Record IDs and limits

All table IDs start at zero. Put every change to a given row into one
`fields` object. Include only fields whose values change. Use integers
within the field bounds shown in the index. Keep `area` exclusively on
enemy and formation rows. The pair of area number and table slot identifies
these records, including area zero. Empty enemy slots and formations without
verified members are omitted. Gaps retain their original slot numbers.

| Table | USA rows | Editable values |
| --- | ---: | --- |
| `items` | 92 | Price 0-65535 and flags 0-255 |
| `weapons` | 83 | Price, weight, power, element and equipability |
| `armor` | 68 | Price, weight, power and equipability |
| `accessories` | 52 | Price, weight and equipability |
| `spells` | 228 | Cost, power, element, targeting and ability flags |
| `shops` | 40 | Count 0-11 and eleven category and item ID pairs |
| `growth` | 693 | EXP, HP, AP, power, defense, agility, intelligence and two learned spell IDs |
| `enemies` | 448 | Area slots 0-7. HP, AP, power, defense, agility, intelligence, EXP, zenny and level |
| `formations` | 599 | Area slots 0-7. Selection weight only |

- Prices, EXP and all exposed enemy stats are unsigned 16-bit integers.
  Equipment stats and masks, spell fields and item flags use 0-255. A valid
  bitmask can still change targeting or equip permissions in unexpected ways.
  The prepared spell table calls targeting `flags` and ability flags
  `ability_flags`. Use the editor keys `targeting` and `flags` respectively.
- Shop slots are numbered 1-11. The builder checks all active pairs after
  merging your changes. Categories 0 through 4 select items, weapons, armor,
  accessories and vital items. Their maximum IDs are 91, 82, 67, 51 and 15.
  Inactive slots retain byte values and are rechecked when enabled.
- Growth has 99 levels each for Ryu, Nina, Garr, Teepo, Rei, Momo and Peco,
  in that order. Row ID equals character index × 99 + level − 1. HP and AP
  use bytes. Learned spell IDs range from 0 to 227. Power and defense share
  one byte, as do agility and intelligence. Each stat accepts 0-15. Editing
  just one preserves the other half of the byte at patch time.
- Formation weight accepts 0-255. The game draws 1-16 and compares cumulative
  weights in slot order using the low byte. The fallback is slot zero.
  Keep a total of 16 for a straightforward distribution. Large early weights
  can make later formations unreachable.
- Use up to 128 bytes for the ID and name separately. IDs contain lowercase
  ASCII letters, digits and single internal hyphens. Names must be printable
  and trimmed. The builder rejects duplicate rows, unknown keys, empty changes,
  booleans, fractional values and unchanged fields. Enhanced permits 1,024
  global writes per pack. Each shared growth byte counts once per row.

## Runtime scope and evidence

The compiler emits `scripts/data.luau` for global changes. Area changes use
`scripts/control.luau` with `area.enter` and request only `data.write`. Only
the required scripts are included. User strings are confined to the manifest.
The API uses existing records. It cannot allocate new enemies, teach arbitrary
scripted effects, or rewrite disc text. The editor omits read-only fields,
equipment flags and enemy status absent from prepared data, and tables with
no verified prepared source. It never emits raw overrides or live battler edits.

The mapping follows Enhanced’s `docs/mod-api.md`, `src/game/mod_records.cpp`
and `src/game/data_tables.cpp`. On the USA disc, a 62,000-frame replay
matched 7,938 global field reads and 909 area-local field reads, including
repeat visits. A second 3,600-frame run used an independent observer script
to confirm a generated ZIP pack changed all seven global tables and both local
tables in area 024. These checks cover selected gameplay routes. They cannot
establish that every area or combination of edits is playable.

Run `python -m unittest studio.tests.test_game_data` for synthetic checks
without a game or disc.
