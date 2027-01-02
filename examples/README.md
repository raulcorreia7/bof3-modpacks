# Example mods

**Category:** `example` · **Tags:** `template`, `luau`, `profile` · **Preview:** [Mods Manager UI](https://raulcorreia7.github.io/bof3-previews/?view=tracks&track=mods-ui)

These sample packs live in `examples/`, separate from the official packs in `packs/` and from the
catalog tooling in `catalog.py`. Use them as templates for your own mods and custom catalogs.

| Example          | Type                                         | Purpose                                       |
| ---------------- | -------------------------------------------- | --------------------------------------------- |
| `hello-toast/`   | Script (`schema = 1`, `scripts = true`)      | Shows a toast when battle starts              |
| `clean-profile/` | Profile (`schema = 1`, `schema_version = 1`) | Sets 2x resolution and sharp bilinear scaling |

## Pack and host locally

```sh
python3 catalog.py pack examples/hello-toast /tmp/my-catalog/hello-toast.zip
python3 catalog.py pack examples/clean-profile /tmp/my-catalog/clean-profile.zip
python3 catalog.py generate /tmp/my-catalog --relative --output /tmp/my-catalog/catalog.toml
python3 catalog.py validate /tmp/my-catalog/catalog.toml --packs-dir /tmp/my-catalog
```

Point Enhanced at the folder with `--mod-source /tmp/my-catalog` (or `file:///tmp/my-catalog/catalog.toml`).
See [Hosting a catalog](../docs/hosting-a-catalog.md) for HTTPS, GitHub Releases, SFTP, and loopback HTTP.
