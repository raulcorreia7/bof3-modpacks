# Optional 60fps opening movie pack

**Category:** `movie` · **Tags:** `opening`, `60fps`, `mpeg1`, `restart-required` · **Preview:** [Preview Gallery](https://raulcorreia7.github.io/bof3-previews/)

Enhanced release archives never bundle opening movie videos. Install `opening-60fps.zip` through
**System -> Mods** (from [bof3-mods releases](https://github.com/raulcorreia7/bof3-mods/releases/latest))
or drop it into `mods/`.

## Package a local stream

Provide one or more MPEG-1 streams (`720`, `1080`, or `1440`, combined archive `<= 256 MiB`):

```sh
python3 opening_pack.py dist/opening-60fps.zip --mpg-1080 /path/to/opening-1080.mpg
```

This writes a deterministic `.zip` with `mod.toml` (`schema = 1`, `category = "movie"`,
`movie = true`) and `media/movies/opening-{720,1080,1440}.mpg`, and prints the `[[packs]]` snippet,
byte size, and SHA-256 for `bof3-mods/catalog.toml` with `restart_required = true`.

## Select a resolution tier

Enable the pack, choose **Display -> Opening Movie** (`auto`, `native`, `720`, `1080`, or `1440`),
and restart Enhanced.
