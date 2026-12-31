# Maps and 3D models

Open **Maps** in Studio. In a browser, `/app/#maps?area=024` selects area 024.
Use **Scenes** to compare renders from Enhanced, including actors, shadows and
effects. **Maps** is a software 3D preview with its own camera. **Field editor**
changes ground, collision, objects and supported events. Its experimental
**3D** toggle draws the current area's terrain and field entities together,
including actors, exits, zones, battle values and cell codes; edits update that
preview.

## Compare a surface

1. Choose an area with the selector, the arrows or **Ctrl+K**. The selector shows the
   variants available for this particular area.
2. Select **4× textures**, **PBR** or **Relief**, then press **Compare**.
   A shows **Legacy 1×** using the extracted texture, original vertex colors and
   nearest sampling. B shows the selection. Both panes follow one camera.
3. Drag to orbit. Right-drag or enable **Pan** to move. Scroll over a detail to
   zoom towards it. Maps opens in isometric view; use **Top**, **Isometric** and
   **Fit view** to reorient the scene. During movement the viewer reduces the
   render size when needed and restores detail once the camera settles.
4. Toggle **Wireframe**, **Nearest** or **Bilinear**, and **PBR light**. Turn
   **Sun** to see how normals respond. A stays fixed. To experiment with the
   original by itself, choose **Legacy 1×** and opt in with **Apply to Legacy**.
   **Reset effects** keeps the camera.
5. For unrelated areas, two imports or different camera positions, use **Pin A**,
   change the selection, use **Pin B**, then open **Compare**. Pins keep the
   captured view. Reopen a model after saving it in Blender to inspect the new file.

| Version | What changes | File in your project |
| --- | --- | --- |
| Legacy 1× | Extracted geometry and original pages | `work/t2-prepared/meshes/worldNN_areaNNN.glb` |
| 4× textures | Enlarged material pages, preserving cutouts | `maps/areaNNN/areaNNN.glb` |
| PBR | Non-metallic, roughness 0.88, specular factor 0.25 | `materials/areaNNN.glb` |
| Relief | Local tangent-space normals on isolated, opaque tiles | `relief/areaNNN.glb` |

Relief excludes overlaps, atlas edges without enough space and transparent
cells. Flat parts have neutral normals. The exporter checks that the original
binary data survives byte for byte. Material and geometry changes belong to
the authoring workspace. Enhanced currently accepts the bound game textures,
brightmaps and supported [field edits](archives.md).

## Check material bindings

Studio terrain exports record UV set zero, a UV-derived tangent basis, ground lighting
and shadow eligibility in material `extras.bof3`. Blended surfaces do not cast shadows.
Studio verifies that texture references use `TEXCOORD_0`, checks normal scale and requires
floating-point `VEC4` tangents when supplied. Relief sets the normal texture scale to 1.
The viewer can derive tangents from triangle UVs. Preserve the fourth tangent component
when exporting a mesh with mirrored UVs.

For a separate model texture, use the [companion workflow](artist-workflow.md#3-generate-companion-pbr-maps-and-a-pack)
with `--asset-class models`. Bind the same linear ORM image to glTF occlusion and
metallic/roughness slots. The model still needs geometry, UVs and a tangent basis.
Keep authored mesh bakes when available. Convert linear emission to sRGB before attaching
it as a glTF emissive texture.

## From a map to a pack

Choose **Pick texture** and click visible terrain. This enables comparison
when necessary. Studio looks up the original draw at that camera position
using native UV bounds, pixel bytes and blend flags. **Textures** opens the
matching edition and render key. The replacement affects every use of that
key. Edit its PNG or native-sized emission mask and export the selected
changes in **Mix & play**.

If a draw has no captured match, **Area set** lists known keys for that
area. The runtime can select a larger cell, use another palette or trim a
draw. Studio leaves unmatched tiles unbound. Local models have no game keys.

## Bring in an artist file

Use **Open model**. On a narrow window expand **Files** first.

- For a self-contained glTF 2.0 model, choose one `.glb` or embedded `.gltf`.
  The desktop app can also open a `.blend` through Blender.
- For separate glTF files, store the binary and images below the model
  directory. In a browser select the `.gltf` and its `.bin`, PNG, JPEG or WebP
  companions together. Use unique filenames. External URLs, parent paths and
  ambiguous filenames are rejected. The import budget is 256 MiB.
- **Save model** in the browser can assemble a portable glTF with embedded
  data. Keep the originals for editing. On desktop choose **Export scene**
  and **Preview export**, or **Blender** to keep working on the geometry.

The viewer uses [gltf-rs](https://docs.rs/gltf/latest/gltf/mesh/struct.Reader.html)
for static triangle, strip and fan meshes, scene nodes, smooth normals, UVs,
vertex colors and materials. It approximates transparency and lighting. Keep
the base and normal texture on the same UV set. Use Blender for rig playback,
morph targets and full shader evaluation. Consult the
[glTF 2.0 specification](https://registry.khronos.org/glTF/specs/2.0/glTF-2.0.html)
for interchange conventions.

## Reproduce the exports

From the source directory, point `ROOT` at the project. Choose fresh output
folders for individual experiments.

```sh
python3 -m studio pipeline refresh --root "$ROOT" --jobs 4
python3 -m studio surface "$ROOT" "$ROOT/study-024" 24
python3 -m studio interchange model "$ROOT/relief/area024.glb" "$ROOT/blender-024"
```

**Refresh** generates PBR and Relief together. An edited managed output stops
replacement. Existing hand-maintained folders stay separate. To compare a
different finish independently, run the following commands.

```sh
python3 -m studio materials "$ROOT" --roughness 0.95 --specular 0.1 --output "$ROOT/matte"
python3 -m studio surface "$ROOT" "$ROOT/matte-relief" --materials "$ROOT/matte" --all --jobs 4
```

The optional Blender step produces `scene.blend`, `scene.glb` and
`scene.json` after reopening the export. Check mesh and material counts and
inspect a transparent edge in both applications. See the [browser checks](../studio/tests/browser/README.md)
for repeatable camera and import tests.
