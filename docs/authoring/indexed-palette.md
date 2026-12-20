# Making an indexed palette scene

This guide shows how to make a colour-cycling scene with an ordinary pixel-art editor, such as Aseprite, LibreSprite, Pixelorama or GIMP in indexed mode. The finished example is in [`examples/palette-water`](examples/palette-water). The validator accepts it, and a test checks this on every CI run.

The product does not auto-quantise or repalettise artwork. It uses your palette exactly as you saved it, in the order you saved it. If the palette order changes, the animation changes.

## How colour cycling works

An indexed PNG stores one palette index per pixel, and a palette of up to 256 colours. A cycle names a contiguous range of palette entries. Over time, the colours inside that range rotate through the range positions. The pixels do not change. Only the colours that their indices point to change. Entries outside every cycle never change.

## 1. Plan the palette

1. Decide which parts of the picture move: water, lights, fire or sky.
2. Give each moving part its own contiguous range of palette entries, for example entries 16 to 23 for water.
3. Order the colours inside a range in the order they move through, for example dark blue to light blue.
4. Make every entry inside a range fully opaque. Entries outside the ranges may be transparent.
5. Keep ranges apart. Two cycles in one layer must not share an entry.

In the example, entries 0 to 15 are static sky shades, entries 16 to 23 are water, and entries 24 to 31 are a shimmer band.

## 2. Draw in indexed mode

1. Set the document to indexed colour before you draw.
2. Load or build the palette from step 1.
3. Draw the moving parts only with colours from their range.
4. Do not let the editor sort, merge or remove palette entries. Turn off any "optimise palette" or "remove unused colours" option.
5. Two entries may hold the same colour. The product keeps them distinct.

## 3. Export

1. Export as PNG with colour type 3 (indexed). The editor may call this "indexed" or "8-bit palette".
2. Use 1, 2, 4 or 8 bits per index. 8 is the usual choice.
3. Do not embed a colour profile. Untagged PNG is treated as sRGB. An `iCCP` or `cICP` chunk is rejected, and `gAMA` and `cHRM` are accepted only with the standard sRGB values.
4. Do not export an animated PNG for an indexed layer. Indexed layers are static images whose palette moves.

## 4. Inspect each range

1. Open the exported PNG's palette in the editor, or in any tool that lists palette entries.
2. Write down the first and last zero-based index of each range. The first palette entry is index 0.
3. Check that the colours of each range sit at those exact indices.

## 5. Declare the cycles

Write `scene.json` next to the PNG. Each cycle needs:

| Field | Meaning |
|---|---|
| `first`, `last` | Zero-based, inclusive palette indices. `first` must be less than `last`, and `last` must be less than the palette length. |
| `step_ms` | Time for one palette position, 16 to 60,000 ms. |
| `direction` | `forward` moves colours towards higher indices, `reverse` towards lower indices. |
| `interpolation` | `step` holds each colour, `smooth` blends towards the next one. |

The example declares water as `16`–`23`, 150 ms, forward and smooth, and the shimmer as `24`–`31`, 90 ms, reverse and step. The full field rules are in `schema/scene-v1.schema.json` and handover §3.1.

## 6. Validate

Run the validator on the scene folder:

```sh
cargo run --locked -p scene-validator -- docs/authoring/examples/palette-water
```

It prints `valid: 1 layer(s)` and exits 0. On failure it exits 1 and prints one line per problem, such as:

```text
InvalidManifest layers[0].cycles[1].last cycle.palette_range: the cycle ends beyond the image palette
```

The line gives the error code, the manifest field and a stable message key. The validator reads only `scene.json` and the files it references, follows no symlinks and modifies no file.

## Moving shapes

Colour cycling moves colours, not shapes. For a boat, a bird or anything else whose outline moves, draw a normal transparent animated PNG (APNG) and add it as an `apng` layer above the indexed layer.

## Importing a single image

A single PNG, JPEG or APNG imported without a manifest becomes a one-layer scene. An indexed PNG imported this way does not cycle, because no cycles are inferred. Its title comes from the file name without the last extension. Control characters become spaces, and surrounding whitespace is removed. An empty result becomes "Untitled wallpaper". A title longer than 120 code points keeps its first 119 and gains "…" (GitHub issue #8).
