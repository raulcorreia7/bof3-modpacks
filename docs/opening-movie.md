# Optional 60fps opening movie pack

**Category:** `movie` · **Tags:** `opening`, `60fps`, `mpeg1`, `restart-required` · **Preview:** [Preview Gallery](https://raulcorreia7.github.io/bof3-previews/)

Enhanced desktop and Android release archives never bundle opening movie videos. Users who want
60fps playback can install an optional `opening-60fps.pk4` pack through **Gameplay → Mods → Browse**
(published in [bof3-mods releases](https://github.com/raulcorreia7/bof3-mods/releases/latest)) or drop
it into `mods/`.

## Packaging a local stream

Provide one or more encoded MPEG-1 streams (`720`, `1080`, or `1440`, combined archive <= 256 MiB):

```sh
python3 opening_pack.py dist/opening-60fps.pk4 --mpg-1080 /path/to/opening-1080.mpg
```

The command writes a deterministic `.pk4` with:

- `mod.toml` using the unified base schema (`schema = 1`, `category = "movie"`, `movie = true`)
- `media/movies/opening-{720,1080,1440}.mpg`

It prints the exact `[[packs]]` snippet, byte size, and SHA-256 digest ready for `catalog.toml` in
`bof3-mods` with `restart_required = true`.

## Selecting a resolution tier

After installing and enabling the pack, choose **Display → Opening Movie** (`auto`, `native`,
`720`, `1080`, or `1440`) and restart Enhanced.
