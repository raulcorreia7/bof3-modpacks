# Hosting a mod catalog

Enhanced reads unified base version `1` catalogs through a transport-agnostic provider layer. You
can host a catalog on GitHub Releases, any HTTPS server, an SFTP server (without embedded passwords),
a loopback HTTP server (for local testing), or a local directory.

## Generate a catalog

Use `catalog.py` to build `.zip` archives (legacy `.pk4` archives are also accepted) and emit `catalog.toml` with verified SHA-256 digests and
byte counts:

```sh
python3 catalog.py pack examples/hello-toast dist-custom/hello-toast.zip
python3 catalog.py generate dist-custom --base-url https://mods.example.org/bof3/ --output dist-custom/catalog.toml
python3 catalog.py validate dist-custom/catalog.toml
```

Pick `--base-url` for your transport or `--relative` when serving packs beside `catalog.toml`:

| Transport | Example `--base-url` or source |
| --- | --- |
| GitHub Releases | `https://github.com/<owner>/<repo>/releases/download/<tag>/` |
| Generic HTTPS | `https://mods.example.org/bof3/` |
| SFTP | `sftp://user@mods.example.org/srv/bof3/` (no embedded password) |
| Loopback HTTP (local test) | `http://127.0.0.1:8080/` |
| Local disk / `file://` | `--relative` (load with `--mod-source /path/to/dir` or `file:///path/to/catalog.toml`) |

## Security rules

- Remote plaintext `http://` URLs are rejected; use `https://` for remote HTTP hosts.
- Embedded passwords in `sftp://user:pass@host/...` URLs are rejected; use SSH keys or agent auth.
- Path traversal (`..`, `%2e`, `%2f`, `%5c`, `%00`), URL fragments, and symlinks are rejected.
- Every pack download must match its declared byte size and lowercase 64-character SHA-256 digest.
