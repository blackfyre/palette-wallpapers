//! English messages for diagnostic message keys. The key, not this text, is the
//! stable contract; the text may change and may later be localised.

const CONVERT: &str = "convert the image to untagged sRGB in an authoring tool and export it without an embedded colour profile";

/// All known message keys with their messages.
pub const MESSAGES: &[(&str, &str)] = &[
    ("manifest.missing", "the folder has no scene.json"),
    (
        "manifest.not_regular",
        "scene.json must be a regular file, not a symlink or special file",
    ),
    ("manifest.unreadable", "scene.json cannot be read"),
    ("manifest.size", "scene.json is larger than 64 KiB"),
    (
        "manifest.nesting",
        "scene.json nests more than 16 levels deep",
    ),
    ("manifest.syntax", "scene.json is not valid UTF-8 JSON"),
    (
        "manifest.duplicate_key",
        "an object in scene.json repeats a key",
    ),
    (
        "version.unsupported",
        "only scene format version 1 is supported",
    ),
    ("field.type", "the value has the wrong JSON type"),
    ("field.required", "the field is required"),
    (
        "field.unknown",
        "the object contains a field that format v1 does not define",
    ),
    (
        "field.length",
        "the text is empty or too long (lengths count Unicode code points)",
    ),
    (
        "field.range",
        "the value or item count is outside the allowed range",
    ),
    ("field.enum", "the value is not one of the allowed words"),
    (
        "field.format",
        "the value does not have the required format",
    ),
    (
        "field.forbidden",
        "the field is only allowed on indexed layers",
    ),
    (
        "canvas.pixels",
        "canvas width times height exceeds 33,554,432 pixels",
    ),
    ("layers.count", "a scene has at most 16 layers"),
    ("layer.id_duplicate", "another layer already uses this id"),
    (
        "path.absolute",
        "the file path must be relative to the scene folder",
    ),
    (
        "path.backslash",
        "the file path must use / as separator, not \\",
    ),
    (
        "path.control_character",
        "the file path contains a control character",
    ),
    (
        "path.dot_component",
        "the file path must not contain . or .. components",
    ),
    (
        "path.empty_component",
        "the file path contains an empty component",
    ),
    (
        "path.not_regular",
        "the file is a symlink, special file or directory, or lies under a symlink",
    ),
    ("asset.missing", "the referenced file does not exist"),
    ("asset.unreadable", "the referenced file cannot be read"),
    (
        "package.files",
        "a scene references at most 16 unique files",
    ),
    (
        "package.bytes",
        "the referenced files exceed 256 MiB in total",
    ),
    ("asset.signature", "the file is not a PNG, APNG or JPEG"),
    (
        "asset.type_mismatch",
        "the file format does not match the layer type",
    ),
    (
        "asset.dimensions",
        "the image exceeds 8192 pixels on an edge or 33,554,432 pixels in total",
    ),
    (
        "asset.sample_depth",
        "only 8-bit samples (or 1, 2 and 4-bit greyscale and indexed PNG) are supported; export at 8 bits per sample",
    ),
    ("png.malformed", "the PNG file is damaged or malformed"),
    (
        "png.unknown_critical_chunk",
        "the PNG file contains an unknown critical chunk",
    ),
    (
        "indexed.color_type",
        "an indexed layer needs a palette (colour type 3) PNG",
    ),
    (
        "indexed.index_out_of_palette",
        "a pixel uses a palette index beyond the palette",
    ),
    (
        "apng.not_animated",
        "an apng layer needs a PNG with animation metadata",
    ),
    ("apng.frames", "an APNG layer has at most 300 frames"),
    ("apng.frame_delay", "an APNG frame delay exceeds 60 seconds"),
    (
        "apng.playthrough",
        "one APNG playthrough exceeds 30 minutes",
    ),
    (
        "apng.frame_rectangle",
        "an APNG frame lies outside the APNG canvas",
    ),
    ("jpeg.malformed", "the JPEG file is damaged or malformed"),
    (
        "jpeg.cmyk",
        "CMYK JPEG is not supported; export as RGB or greyscale",
    ),
    (
        "jpeg.components",
        "the JPEG file has an unsupported number of colour components",
    ),
    (
        "jpeg.coding",
        "lossless, hierarchical and arithmetic-coded JPEG are not supported",
    ),
    (
        "jpeg.orientation",
        "the EXIF orientation is not a value from 1 to 8",
    ),
    ("jpeg.exif_malformed", "the EXIF metadata is malformed"),
    (
        "jpeg.exif_conflict",
        "the JPEG file contains more than one EXIF block",
    ),
    (
        "cycle.order",
        "a cycle's first index must be less than its last index",
    ),
    (
        "cycle.overlap",
        "cycles in one layer must not share palette entries",
    ),
    (
        "cycle.palette_range",
        "the cycle ends beyond the image palette",
    ),
    (
        "cycle.transparent_entry",
        "every palette entry inside a cycle must be fully opaque",
    ),
];

const COLOUR: &[&str] = &[
    "colour.png_iccp",
    "colour.png_cicp",
    "colour.png_gama",
    "colour.png_chrm",
    "colour.png_conflict",
    "colour.jpeg_icc",
    "colour.jpeg_exif_colour_space",
];

/// Returns the message for a key.
pub fn message(key: &str) -> String {
    if COLOUR.contains(&key) {
        return format!("the image is not plain SDR sRGB; {CONVERT}");
    }
    MESSAGES
        .iter()
        .find(|(known, _)| *known == key)
        .map_or_else(
            || "validation failed".to_owned(),
            |(_, text)| (*text).to_owned(),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every message key used by scene-core has a message here.
    #[test]
    fn every_scene_core_key_has_a_message() {
        let source_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../scene-core/src");
        let prefixes = [
            "field", "manifest", "layers", "layer", "canvas", "version", "path", "package",
            "asset", "apng", "png", "jpeg", "indexed", "colour", "cycle",
        ];
        let mut checked = 0;
        for entry in std::fs::read_dir(source_dir).unwrap() {
            let text = std::fs::read_to_string(entry.unwrap().path()).unwrap();
            for literal in text.split('"').skip(1).step_by(2) {
                let Some((prefix, rest)) = literal.split_once('.') else {
                    continue;
                };
                let is_key = prefixes.contains(&prefix)
                    && !rest.is_empty()
                    && rest
                        .bytes()
                        .all(|byte| byte.is_ascii_lowercase() || byte == b'_');
                if is_key {
                    checked += 1;
                    assert!(
                        COLOUR.contains(&literal)
                            || MESSAGES.iter().any(|(key, _)| *key == literal),
                        "no message for {literal}"
                    );
                }
            }
        }
        assert!(checked > 50);
    }
}
