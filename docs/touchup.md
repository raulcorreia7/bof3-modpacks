# Finish a texture in an external editor

Use **Touchup** for one menu label, a few sprite cells or a mix of existing render keys. It reads a local Studio edition, copies editable 4× PNGs into a new folder and builds one independent Enhanced ZIP pack. It leaves the game, installed packs and source assets untouched.

## Edit, package and play

Run from the mods workspace in the Studio Python environment. Set `ROOT` to an extracted Studio project. This example selects the HP label, the item tab and the Attack command on the USA disc.

```sh
ROOT="$HOME/bof3-tools"
python3 -m studio touchup export polish \
  16x8-aaa5f06be797f9ce 16x16-f4aaeaadae9c83e7 24x24-a7ad3fadbc61fb98 \
  --edition revamp --root "$ROOT"
```

Open a top-level PNG in Aseprite, Krita, GIMP or another RGBA editor. Keep the filename, canvas size and alignment. Paint a highlight, save the flattened PNG and keep layered sources beside it. Leave `reference/` and `touchup.json` unchanged. The folder can move to another machine. Packaging uses only this folder.

```sh
python3 -m studio touchup pack polish trial/menu-polish.zip
```

Only changed keys enter the pack. To include every selection as a baseline, add `--all` and choose a different output filename. The filename becomes the mod ID. Use lowercase letters, digits and single hyphens. Studio refuses existing outputs and verifies the archive before handing it back.

For a clean test, use just the new pack and a 4× display profile. Set `ENHANCED` to the executable and `DISC` to your own disc image. Use an empty trial directory for each comparison. The following copy adds the display profile to the trial folder.

```sh
cp "$ROOT/editions/revamp/packs/revamp-4x.zip" trial/
"$ENHANCED" --mods-dir trial --mod revamp-4x --mod menu-polish --internal-res 4 "$DISC"
```

Keep other replacements for the same keys disabled during the test. A per-item add-on takes priority over a shared inventory symbol. [Play](play.md) covers permanent selections and source audio. For archived revisions or runtime bundles containing entire owner packs, use [Projects](projects.md).

## Match the active menu state

The wheel has separate selected and idle designs. For example, edit both Examine textures together.

```sh
python3 -m studio touchup export examine 16x16-d4abea41b2cb7dd9 24x24-3e25f939ab94253b
```

In a paired Enhanced replay at frame 61,000 of `yraall-party-shop-battle`, Attack used its selected 24 × 24 texture. The idle Examine icon responded to the 16 × 16 edit. Changing only its 24 × 24 key left that frame unchanged. Compare the same input and frame after editing. Start with a visible temporary accent to confirm the binding, then save the final colors and package again under a fresh filename.

## Select other art

- Copy exact keys from Studio **Textures** or the edition's `packs/catalog.json`. A key combines dimensions and a hash. The same key can appear in multiple frames and scenes. Changing it affects every matching draw.
- Repeat `--group` for whole catalog groups, for example `python3 -m studio touchup export interface --group menus --group icons`. Named editions such as `--edition faithful` use the same key boundaries. Choose individual keys for large collections such as enemies and terrain.
- Individual item slots use a separate format. `python3 -m studio items illustrated --edits slots` accepts 32 × 32 RGBA overrides like `slots/2/67.png` and builds the full optional Illustrated Items set. Leave this add-on off while judging shared symbols.

## Start from a freshly drawn interface

```sh
python3 -m studio icon_fidelity "$ROOT" artwork --compare
python3 -m studio touchup export symbols --icons artwork
python3 -m studio touchup pack symbols trial/interface-art.zip --all
```

The first command reconstructs 83 render keys from the USA disc data in Studio. The empty `--compare` skips installed comparisons. Omit it to add installed Revamp and Rework to the contact sheets. The second command selects all generated masters. Supply keys after `symbols` to narrow the selection. Keys outside the artwork folder come from the installed edition. The third command packages the selection as drawn. Omit `--all` after editing to package only your changes.

- **Repaint** preserves the seven selected wheel commands and eight shared inventory designs from Revamp r3. A 24 × 24 selected command becomes a 96 × 96 master.
- **Crisp** uses the disc colors for 68 additional draws while keeping their previous 4× coverage. Each idle 16 × 16 command becomes a 64 × 64 master. The matching cells in expanded draws and the Save atlas use the same isolated reconstruction. On larger panels, only the known label rectangles change. The row sheet combines eight Repaint inventory designs with 15 Crisp symbols. Check `artwork/index.json` for the method used per key.
- Add `--no-extended` to the first command for the earlier Revamp r3 mix. Choose `--contours` for the optional hand-traced wheel and inventory SVGs or `--no-contours` to trace the whole set. Both explicit contour modes retain the earlier idle command treatment.

## Layers and animation

| File | Editing rule |
| --- | --- |
| `<key>.png` | One flattened 4× RGBA frame. Alpha ≥128 is visible in Enhanced. The renderer restores PS1 blend behavior. |
| `reference/<key>.png` | Original 1× reference for palette, shape and placement. |
| `reference/coverage/<key>.png` | Exact installed coverage bytes when present. Edit alpha in the top-level PNG to change the silhouette. |
| `brightmaps/<key>.png` | Optional native-size 8-bit grayscale emission mask. White emits most. Paint black to turn it off. |
| `touchup.json` | Portable key list, edition and baseline checksums. |

Unchanged authored masks travel with their matching RGB textures. A changed alpha channel creates a new 4× coverage mask. Brightmap-only edits include the matching render image. Split large batches before reaching 1,024 archive members or 64 MiB. The manifest, render images and each mask count separately.

For one Aseprite cell, keep the layered file and export its visible layers to the original PNG name. This batch example starts from the HP label above. Edit the new Aseprite file between the two commands.

```sh
aseprite -b polish/16x8-aaa5f06be797f9ce.png --save-as polish/hp.aseprite
aseprite -b polish/hp.aseprite --save-as polish/16x8-aaa5f06be797f9ce.png
```

For multiple cels use Studio's existing timeline tools. They preserve frame order and expose timing for inspection. Use the character pack workflow to map composed frames back to cells. Touchup accepts one image per existing render key and leaves game timing unchanged.

```sh
python3 -m studio interchange sprite "$ROOT" bplchar_bpld012-s0 hero --edition revamp
python3 -m studio interchange import-ase hero/animation.aseprite hero-check
```
