# Hosting a mod catalog

Enhanced reads `schema = 1` catalogs over GitHub Releases, HTTPS, SFTP (no embedded passwords),
loopback HTTP (local testing), or a local folder.

## Generate a catalog

Use `catalog.py` to build `.zip` archives (legacy `.pk4` archives are also accepted) and write
`catalog.toml` with SHA-256 digests and byte counts:

```sh
python3 catalog.py pack examples/hello-toast dist-custom/hello-toast.zip
python3 catalog.py generate dist-custom --base-url https://mods.example.org/bof3/ --output dist-custom/catalog.toml
python3 catalog.py validate dist-custom/catalog.toml
```

Use `--base-url` for remote hosting or `--relative` when serving archives beside `catalog.toml`:

| Transport              | Example `--base-url` or source                                               |
| ---------------------- | ---------------------------------------------------------------------------- |
| GitHub Releases        | `https://github.com/<owner>/<repo>/releases/download/<tag>/`                 |
| Generic HTTPS          | `https://mods.example.org/bof3/`                                             |
| SFTP                   | `sftp://user@mods.example.org/srv/bof3/` (no password)                       |
| Loopback HTTP          | `http://127.0.0.1:8080/`                                                     |
| Local disk / `file://` | `--relative` (`--mod-source /path/to/dir` or `file:///path/to/catalog.toml`) |

## Security rules

- Remote plaintext `http://` URLs are rejected; use `https://`.
- Embedded passwords in `sftp://user:pass@host/...` URLs are rejected; use SSH keys or agent auth.
- Path traversal (`..`, `%2e`, `%2f`, `%5c`, `%00`), URL fragments, and symlinks are rejected.
- Downloads must match declared byte size and lowercase 64-character SHA-256 digest.
