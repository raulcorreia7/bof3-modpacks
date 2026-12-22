# Modern Atmosphere

Data-driven lighting, weather, and particle presets for seven iconic areas (`dauna-mine`,
`cedar-woods`, `rhapala`, `desert`, `volcano`, `caer-xhan`, and `camp-night`).

Every preset is a plain `schema = 1` TOML file under `presets/` with `[lighting]`, `[weather]`, and
`[particles]` tables. Edit numeric values and hex RGB strings directly without writing code, then
rebuild with `make build` or test live under `--dev-mode`.
