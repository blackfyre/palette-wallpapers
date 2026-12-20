//! Typed scene manifest model for format v1, its structural (schema-equivalent)
//! checks and its manifest-only semantic checks (handover §3.1, Appendix A).
//!
//! [`from_json`] enforces exactly the shape that `scene-v1.schema.json` describes
//! and rejects unknown fields. A test runs every fixture through both the schema
//! and this function and asserts that they agree. [`check_semantics`] adds the
//! rules that the schema cannot express.

use std::collections::BTreeSet;

use serde::Serialize;

use crate::diag::{Code, Diagnostic, Diagnostics, FieldPath};
use crate::json::{Json, parse_strict};

/// Maximum canvas or decoded-asset edge in pixels.
pub const MAX_EDGE: u32 = 8192;
/// Maximum canvas or decoded-asset area in pixels.
pub const MAX_PIXELS: u64 = 33_554_432;
/// Maximum number of layers per package.
pub const MAX_LAYERS: usize = 16;
/// Maximum number of cycles per indexed layer.
pub const MAX_CYCLES: usize = 32;
/// Maximum layer position magnitude.
pub const MAX_POSITION: i32 = 8192;

/// A v1 scene manifest that has passed the structural checks.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Manifest {
    /// Always 1.
    pub version: u32,
    /// 1–120 code points.
    pub title: String,
    /// 1–120 code points.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    /// 1–160 code points.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    /// 1–512 code points. Attribution text only: never fetched, executed or opened.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// The scene canvas.
    pub canvas: Canvas,
    /// Layers, back to front.
    pub layers: Vec<Layer>,
}

/// The scene canvas.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Canvas {
    /// 1–8192.
    pub width: u32,
    /// 1–8192.
    pub height: u32,
    /// `#RRGGBB` exactly as written in the manifest.
    pub background: String,
    /// Final scene sampling.
    pub sampling: Sampling,
}

impl Canvas {
    /// The background as RGB bytes.
    pub fn background_rgb(&self) -> [u8; 3] {
        let hex = |range: std::ops::Range<usize>| {
            self.background
                .get(range)
                .and_then(|digits| u8::from_str_radix(digits, 16).ok())
                .unwrap_or(0)
        };
        [hex(1..3), hex(3..5), hex(5..7)]
    }
}

/// Final scene sampling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Sampling {
    /// Nearest-neighbour.
    Nearest,
    /// Linear.
    Linear,
}

/// Layer type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LayerType {
    /// Static PNG or JPEG.
    Image,
    /// Colour-type-3 PNG with palette cycles.
    Indexed,
    /// Animated PNG.
    Apng,
}

/// One layer.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Layer {
    /// Unique ASCII identifier.
    pub id: String,
    /// Layer type.
    #[serde(rename = "type")]
    pub kind: LayerType,
    /// Relative POSIX path inside the scene folder.
    pub file: String,
    /// Horizontal position in scene pixels.
    pub x: i32,
    /// Vertical position in scene pixels.
    pub y: i32,
    /// Opacity 0–1.
    pub opacity: f64,
    /// Palette cycles; present exactly for indexed layers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cycles: Option<Vec<Cycle>>,
}

/// One palette cycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Cycle {
    /// First palette index, inclusive.
    pub first: u8,
    /// Last palette index, inclusive.
    pub last: u8,
    /// Milliseconds per palette position, 16–60,000.
    pub step_ms: u32,
    /// Cycle direction.
    pub direction: Direction,
    /// Interpolation between steps.
    pub interpolation: Interpolation,
}

/// Cycle direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    /// Entries move towards higher indices.
    Forward,
    /// Entries move towards lower indices.
    Reverse,
}

/// Cycle interpolation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Interpolation {
    /// Hold each step.
    Step,
    /// Blend towards the next step in linear light.
    Smooth,
}

/// Parses manifest bytes and applies the structural checks.
///
/// This is the runtime counterpart of `scene-v1.schema.json`, preceded by the
/// strict parser. It does not run [`check_semantics`].
pub fn parse_manifest(bytes: &[u8]) -> Result<Manifest, Vec<Diagnostic>> {
    let json = parse_strict(bytes).map_err(|diagnostic| vec![diagnostic])?;
    from_json(&json)
}

/// Applies the structural checks to a parsed JSON value.
pub fn from_json(json: &Json) -> Result<Manifest, Vec<Diagnostic>> {
    let root = FieldPath::root();
    let Json::Object(entries) = json else {
        return Err(vec![Diagnostic::new(
            Code::InvalidManifest,
            root,
            "field.type",
        )]);
    };
    let object = Object::new(entries);

    // An unsupported version is reported alone: other fields may follow another format.
    if let Some(Json::Number(number)) = object.get("version")
        && let Some(value) = number.as_integer()
        && value != 1
    {
        return Err(vec![Diagnostic::new(
            Code::UnsupportedVersion,
            root.field("version"),
            "version.unsupported",
        )]);
    }

    let mut diags = Diagnostics::default();
    object.reject_unknown(
        &[
            "version", "title", "author", "license", "source", "canvas", "layers",
        ],
        &root,
        &mut diags,
    );

    let version = required(&object, "version", &root, &mut diags)
        .and_then(|value| integer_in(value, 1, 1, &root.field("version"), &mut diags))
        .map(|_| 1);
    let title = required(&object, "title", &root, &mut diags)
        .and_then(|value| text(value, 120, &root.field("title"), &mut diags));
    let author = optional_text(&object, "author", 120, &root, &mut diags);
    let license = optional_text(&object, "license", 160, &root, &mut diags);
    let source = optional_text(&object, "source", 512, &root, &mut diags);
    let canvas = required(&object, "canvas", &root, &mut diags)
        .and_then(|value| canvas(value, &root.field("canvas"), &mut diags));
    let layers = required(&object, "layers", &root, &mut diags)
        .and_then(|value| layers(value, &root.field("layers"), &mut diags));

    match (version, title, author, license, source, canvas, layers) {
        (
            Some(version),
            Some(title),
            Ok(author),
            Ok(license),
            Ok(source),
            Some(canvas),
            Some(layers),
        ) if diags.is_empty() => Ok(Manifest {
            version,
            title,
            author,
            license,
            source,
            canvas,
            layers,
        }),
        _ => Err(diags.into_vec()),
    }
}

struct Object<'a> {
    entries: &'a [(String, Json)],
}

impl<'a> Object<'a> {
    fn new(entries: &'a [(String, Json)]) -> Self {
        Object { entries }
    }

    fn get(&self, name: &str) -> Option<&'a Json> {
        self.entries
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value)
    }

    fn reject_unknown(&self, known: &[&str], path: &FieldPath, diags: &mut Diagnostics) {
        // The unknown key itself is hostile text and is not echoed (ADR 0083).
        if self
            .entries
            .iter()
            .any(|(key, _)| !known.contains(&key.as_str()))
        {
            diags.push(Code::InvalidManifest, path.clone(), "field.unknown");
        }
    }
}

fn required<'a>(
    object: &Object<'a>,
    name: &'static str,
    path: &FieldPath,
    diags: &mut Diagnostics,
) -> Option<&'a Json> {
    let value = object.get(name);
    if value.is_none() {
        diags.push(Code::InvalidManifest, path.field(name), "field.required");
    }
    value
}

fn text(value: &Json, max: usize, path: &FieldPath, diags: &mut Diagnostics) -> Option<String> {
    let Json::String(text) = value else {
        diags.push(Code::InvalidManifest, path.clone(), "field.type");
        return None;
    };
    // Lengths count Unicode code points, as JSON Schema does.
    let length = text.chars().count();
    if length == 0 || length > max {
        diags.push(Code::InvalidManifest, path.clone(), "field.length");
        return None;
    }
    Some(text.clone())
}

/// `Err(())` means the field is present and invalid.
fn optional_text(
    object: &Object<'_>,
    name: &'static str,
    max: usize,
    path: &FieldPath,
    diags: &mut Diagnostics,
) -> Result<Option<String>, ()> {
    match object.get(name) {
        None => Ok(None),
        Some(value) => text(value, max, &path.field(name), diags)
            .map(Some)
            .ok_or(()),
    }
}

fn integer_in(
    value: &Json,
    min: i128,
    max: i128,
    path: &FieldPath,
    diags: &mut Diagnostics,
) -> Option<i128> {
    let Some(integer) = (match value {
        Json::Number(number) => number.as_integer(),
        _ => None,
    }) else {
        diags.push(Code::InvalidManifest, path.clone(), "field.type");
        return None;
    };
    if integer < min || integer > max {
        diags.push(Code::InvalidManifest, path.clone(), "field.range");
        return None;
    }
    Some(integer)
}

fn one_of<T: Copy>(
    value: &Json,
    options: &[(&str, T)],
    path: &FieldPath,
    diags: &mut Diagnostics,
) -> Option<T> {
    let found = match value {
        Json::String(text) => options
            .iter()
            .find(|(name, _)| name == text)
            .map(|(_, option)| *option),
        _ => None,
    };
    if found.is_none() {
        diags.push(Code::InvalidManifest, path.clone(), "field.enum");
    }
    found
}

fn object_at<'a>(value: &'a Json, path: &FieldPath, diags: &mut Diagnostics) -> Option<Object<'a>> {
    match value {
        Json::Object(entries) => Some(Object::new(entries)),
        _ => {
            diags.push(Code::InvalidManifest, path.clone(), "field.type");
            None
        }
    }
}

fn canvas(value: &Json, path: &FieldPath, diags: &mut Diagnostics) -> Option<Canvas> {
    let object = object_at(value, path, diags)?;
    object.reject_unknown(&["width", "height", "background", "sampling"], path, diags);
    let edge = |name: &'static str, diags: &mut Diagnostics| {
        required(&object, name, path, diags)
            .and_then(|value| integer_in(value, 1, i128::from(MAX_EDGE), &path.field(name), diags))
            .and_then(|value| u32::try_from(value).ok())
    };
    let width = edge("width", diags);
    let height = edge("height", diags);
    let background = required(&object, "background", path, diags)
        .and_then(|value| colour(value, &path.field("background"), diags));
    let sampling = required(&object, "sampling", path, diags).and_then(|value| {
        one_of(
            value,
            &[("nearest", Sampling::Nearest), ("linear", Sampling::Linear)],
            &path.field("sampling"),
            diags,
        )
    });
    Some(Canvas {
        width: width?,
        height: height?,
        background: background?,
        sampling: sampling?,
    })
}

fn colour(value: &Json, path: &FieldPath, diags: &mut Diagnostics) -> Option<String> {
    let Json::String(text) = value else {
        diags.push(Code::InvalidManifest, path.clone(), "field.type");
        return None;
    };
    let bytes = text.as_bytes();
    let valid =
        bytes.len() == 7 && bytes[0] == b'#' && bytes[1..].iter().all(u8::is_ascii_hexdigit);
    if !valid {
        diags.push(Code::InvalidManifest, path.clone(), "field.format");
        return None;
    }
    Some(text.clone())
}

fn layers(value: &Json, path: &FieldPath, diags: &mut Diagnostics) -> Option<Vec<Layer>> {
    let Json::Array(items) = value else {
        diags.push(Code::InvalidManifest, path.clone(), "field.type");
        return None;
    };
    if items.is_empty() {
        diags.push(Code::InvalidManifest, path.clone(), "field.range");
        return None;
    }
    if items.len() > MAX_LAYERS {
        diags.push(Code::ResourceLimit, path.clone(), "layers.count");
        return None;
    }
    let parsed: Vec<Option<Layer>> = items
        .iter()
        .enumerate()
        .map(|(index, item)| layer(item, &path.index(index), diags))
        .collect();
    parsed.into_iter().collect()
}

fn layer(value: &Json, path: &FieldPath, diags: &mut Diagnostics) -> Option<Layer> {
    let object = object_at(value, path, diags)?;
    object.reject_unknown(
        &["id", "type", "file", "x", "y", "opacity", "cycles"],
        path,
        diags,
    );
    let id = required(&object, "id", path, diags)
        .and_then(|value| identifier(value, &path.field("id"), diags));
    let kind = required(&object, "type", path, diags).and_then(|value| {
        one_of(
            value,
            &[
                ("image", LayerType::Image),
                ("indexed", LayerType::Indexed),
                ("apng", LayerType::Apng),
            ],
            &path.field("type"),
            diags,
        )
    });
    let file = required(&object, "file", path, diags)
        .and_then(|value| text(value, 200, &path.field("file"), diags));
    let position = |name: &'static str, diags: &mut Diagnostics| {
        required(&object, name, path, diags)
            .and_then(|value| {
                integer_in(
                    value,
                    i128::from(-MAX_POSITION),
                    i128::from(MAX_POSITION),
                    &path.field(name),
                    diags,
                )
            })
            .and_then(|value| i32::try_from(value).ok())
    };
    let x = position("x", diags);
    let y = position("y", diags);
    let opacity = required(&object, "opacity", path, diags).and_then(|value| match value {
        Json::Number(number) => {
            let opacity = number.as_f64();
            if (0.0..=1.0).contains(&opacity) {
                Some(opacity)
            } else {
                diags.push(Code::InvalidManifest, path.field("opacity"), "field.range");
                None
            }
        }
        _ => {
            diags.push(Code::InvalidManifest, path.field("opacity"), "field.type");
            None
        }
    });

    // Schema: `cycles` is required exactly when `type` is the string "indexed".
    let is_indexed = matches!(object.get("type"), Some(Json::String(kind)) if kind == "indexed");
    let cycles = match (object.get("cycles"), is_indexed) {
        (Some(value), true) => cycles(value, &path.field("cycles"), diags).map(Some),
        (None, true) => {
            diags.push(
                Code::InvalidManifest,
                path.field("cycles"),
                "field.required",
            );
            None
        }
        (Some(_), false) => {
            diags.push(
                Code::InvalidManifest,
                path.field("cycles"),
                "field.forbidden",
            );
            None
        }
        (None, false) => Some(None),
    };

    Some(Layer {
        id: id?,
        kind: kind?,
        file: file?,
        x: x?,
        y: y?,
        opacity: opacity?,
        cycles: cycles?,
    })
}

fn identifier(value: &Json, path: &FieldPath, diags: &mut Diagnostics) -> Option<String> {
    let Json::String(text) = value else {
        diags.push(Code::InvalidManifest, path.clone(), "field.type");
        return None;
    };
    let valid = (1..=64).contains(&text.len())
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-');
    if !valid {
        diags.push(Code::InvalidManifest, path.clone(), "field.format");
        return None;
    }
    Some(text.clone())
}

fn cycles(value: &Json, path: &FieldPath, diags: &mut Diagnostics) -> Option<Vec<Cycle>> {
    let Json::Array(items) = value else {
        diags.push(Code::InvalidManifest, path.clone(), "field.type");
        return None;
    };
    if items.is_empty() || items.len() > MAX_CYCLES {
        diags.push(Code::InvalidManifest, path.clone(), "field.range");
        return None;
    }
    let parsed: Vec<Option<Cycle>> = items
        .iter()
        .enumerate()
        .map(|(index, item)| cycle(item, &path.index(index), diags))
        .collect();
    parsed.into_iter().collect()
}

fn cycle(value: &Json, path: &FieldPath, diags: &mut Diagnostics) -> Option<Cycle> {
    let object = object_at(value, path, diags)?;
    object.reject_unknown(
        &["first", "last", "step_ms", "direction", "interpolation"],
        path,
        diags,
    );
    let index = |name: &'static str, diags: &mut Diagnostics| {
        required(&object, name, path, diags)
            .and_then(|value| integer_in(value, 0, 255, &path.field(name), diags))
            .and_then(|value| u8::try_from(value).ok())
    };
    let first = index("first", diags);
    let last = index("last", diags);
    let step_ms = required(&object, "step_ms", path, diags)
        .and_then(|value| integer_in(value, 16, 60_000, &path.field("step_ms"), diags))
        .and_then(|value| u32::try_from(value).ok());
    let direction = required(&object, "direction", path, diags).and_then(|value| {
        one_of(
            value,
            &[
                ("forward", Direction::Forward),
                ("reverse", Direction::Reverse),
            ],
            &path.field("direction"),
            diags,
        )
    });
    let interpolation = required(&object, "interpolation", path, diags).and_then(|value| {
        one_of(
            value,
            &[
                ("step", Interpolation::Step),
                ("smooth", Interpolation::Smooth),
            ],
            &path.field("interpolation"),
            diags,
        )
    });
    Some(Cycle {
        first: first?,
        last: last?,
        step_ms: step_ms?,
        direction: direction?,
        interpolation: interpolation?,
    })
}

/// Applies the manifest rules that the schema cannot express: canvas pixel
/// product, unique layer IDs, layer path syntax, and cycle ordering and
/// non-overlap. Asset-dependent rules run in [`crate::validate`].
pub fn check_semantics(manifest: &Manifest) -> Vec<Diagnostic> {
    let mut diags = Diagnostics::default();
    let root = FieldPath::root();

    let pixels = u64::from(manifest.canvas.width) * u64::from(manifest.canvas.height);
    if pixels > MAX_PIXELS {
        diags.push(Code::ResourceLimit, root.field("canvas"), "canvas.pixels");
    }

    let mut ids = BTreeSet::new();
    for (index, layer) in manifest.layers.iter().enumerate() {
        let path = root.field("layers").index(index);
        if !ids.insert(layer.id.as_str()) {
            diags.push(
                Code::InvalidManifest,
                path.field("id"),
                "layer.id_duplicate",
            );
        }
        if let Err(key) = check_path_syntax(&layer.file) {
            diags.push(Code::InvalidPath, path.field("file"), key);
        }
        if let Some(cycles) = &layer.cycles {
            for (position, cycle) in cycles.iter().enumerate() {
                let cycle_path = path.field("cycles").index(position);
                if cycle.first >= cycle.last {
                    diags.push(Code::InvalidManifest, cycle_path.clone(), "cycle.order");
                    continue;
                }
                let overlaps = cycles[..position].iter().any(|earlier| {
                    earlier.first < earlier.last
                        && earlier.first <= cycle.last
                        && cycle.first <= earlier.last
                });
                if overlaps {
                    diags.push(Code::InvalidManifest, cycle_path, "cycle.overlap");
                }
            }
        }
    }
    diags.into_vec()
}

/// Checks the syntax of a layer file path (handover §3.1).
///
/// Returns the message key of the first broken rule. Length (1–200 code points)
/// is a structural rule checked by [`from_json`].
pub fn check_path_syntax(path: &str) -> Result<(), &'static str> {
    if path.chars().any(char::is_control) {
        return Err("path.control_character");
    }
    if path.contains('\\') {
        return Err("path.backslash");
    }
    if path.starts_with('/') {
        return Err("path.absolute");
    }
    for component in path.split('/') {
        match component {
            "" => return Err("path.empty_component"),
            "." | ".." => return Err("path.dot_component"),
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_syntax_rules() {
        assert_eq!(check_path_syntax("art/harbour.png"), Ok(()));
        assert_eq!(
            check_path_syntax("../secret.png"),
            Err("path.dot_component")
        );
        assert_eq!(check_path_syntax("a/./b.png"), Err("path.dot_component"));
        assert_eq!(check_path_syntax("/etc/passwd"), Err("path.absolute"));
        assert_eq!(check_path_syntax("a\\b.png"), Err("path.backslash"));
        assert_eq!(
            check_path_syntax("a\u{0}b.png"),
            Err("path.control_character")
        );
        assert_eq!(
            check_path_syntax("a\u{7f}b.png"),
            Err("path.control_character")
        );
        assert_eq!(
            check_path_syntax("a\u{9b}b.png"),
            Err("path.control_character")
        );
        assert_eq!(check_path_syntax("a//b.png"), Err("path.empty_component"));
        assert_eq!(check_path_syntax("a/"), Err("path.empty_component"));
    }

    #[test]
    fn background_rgb() {
        let canvas = Canvas {
            width: 1,
            height: 1,
            background: "#11a6F9".into(),
            sampling: Sampling::Linear,
        };
        assert_eq!(canvas.background_rgb(), [0x11, 0xa6, 0xf9]);
    }
}
