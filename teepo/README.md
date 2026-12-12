# Teepo scout

Start Enhanced with the path to this pack.

```sh
bof3-enhanced "/path/to/Breath of Fire III (USA).cue" --teepo-pack "/path/to/teepo.toml"
```

As commands open in ordinary random fights, Teepo reports the lowest enemy HP. He calls out
fallen allies first, then allies at or below one quarter HP. His advice changes with Ryu's age.
He stays silent when already in the active party and during scripted encounters.

This text companion uses no party slot and writes no game data. It supplies no playable adult,
portrait, voice or battle animation. Remove the flag to turn it off. Classic and vanilla mode
do not run this pack.

To customize a local copy, edit the three lines under each age. Keep each line between 1 and
42 printable ASCII characters. A missing line or invalid file disables the scout.

For a source build, edit `scripts/main.luau` and regenerate the profile with Luau 0.750.

```sh
luau scripts/main.luau -a teepo > teepo.toml
```
