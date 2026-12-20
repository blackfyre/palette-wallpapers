//! Manifest generation for a standalone image import (handover §3.4).
//!
//! A single PNG, JPEG or APNG becomes a one-layer scene. The canvas equals the
//! decoded, oriented dimensions, the background is `#000000`, the layer sits at
//! 0, 0 with opacity 1, and no cycles are inferred. The title comes from the
//! file name; see [`title_from_file_name`] for the truncation and fallback rules
//! (GitHub issue #8).

use std::ffi::OsStr;

use crate::asset::{self, AssetKind, Format};
use crate::diag::{Code, Diagnostic, FieldPath};
use crate::manifest::{Canvas, Layer, LayerType, Manifest, Sampling};
use crate::png_scan;

/// Maximum title length in code points.
pub const MAX_TITLE: usize = 120;
/// Title used when the file name yields no text.
pub const FALLBACK_TITLE: &str = "Untitled wallpaper";
/// Marker appended to a truncated title.
pub const TRUNCATION_MARKER: char = '\u{2026}';

/// A generated one-layer scene.
#[derive(Debug, Clone, PartialEq)]
pub struct StandaloneScene {
    /// The generated manifest.
    pub manifest: Manifest,
    /// The name under which the importer must store the asset bytes, unchanged,
    /// next to the manifest. It matches `manifest.layers[0].file`.
    pub asset_file: &'static str,
}

/// Generates the manifest for a standalone import of `bytes`, whose original
/// file name is `file_name`. Applies the same acceptance rules as validation and
/// fails before any commit when a rule or bound is broken.
pub fn standalone_manifest(file_name: &OsStr, bytes: &[u8]) -> Result<StandaloneScene, Diagnostic> {
    let path = FieldPath::root().field("layers").index(0).field("file");
    let fail = |(code, key): (Code, &'static str)| Diagnostic::new(code, path.clone(), key);

    let format = asset::detect(bytes)
        .ok_or((Code::UnsupportedFormat, "asset.signature"))
        .map_err(fail)?;
    let (kind, asset_file) = match format {
        Format::Jpeg => (LayerType::Image, "image.jpg"),
        Format::Png => {
            // Only actual animation metadata makes an apng layer.
            let scan = png_scan::scan(bytes).map_err(fail)?;
            if scan.animation.is_some() {
                (LayerType::Apng, "animation.png")
            } else {
                (LayerType::Image, "image.png")
            }
        }
    };
    let info = asset::inspect(kind, bytes).map_err(fail)?;
    // Indexed PNG keeps nearest sampling but stays an image layer: no cycles are inferred.
    let sampling = match info.kind {
        AssetKind::StaticPng { color_type: 3 } => Sampling::Nearest,
        _ => Sampling::Linear,
    };
    let manifest = Manifest {
        version: 1,
        title: title_from_file_name(file_name),
        author: None,
        license: None,
        source: None,
        canvas: Canvas {
            width: info.width,
            height: info.height,
            background: "#000000".to_owned(),
            sampling,
        },
        layers: vec![Layer {
            id: "image".to_owned(),
            kind,
            file: asset_file.to_owned(),
            x: 0,
            y: 0,
            opacity: 1.0,
            cycles: None,
        }],
    };
    Ok(StandaloneScene {
        manifest,
        asset_file,
    })
}

/// Derives a scene title from an imported file name.
///
/// 1. Decode the name as UTF-8, replacing invalid sequences with U+FFFD.
/// 2. Drop the last extension (`harbour.png` → `harbour`). A leading dot is not
///    an extension separator.
/// 3. Replace control characters with spaces and trim surrounding whitespace.
/// 4. If nothing remains, use [`FALLBACK_TITLE`].
/// 5. If more than 120 code points remain, keep the first 119 and append
///    [`TRUNCATION_MARKER`] (U+2026), giving exactly 120.
pub fn title_from_file_name(file_name: &OsStr) -> String {
    let name = file_name.to_string_lossy();
    let stem = match name.rfind('.') {
        Some(position) if position > 0 => &name[..position],
        _ => &name[..],
    };
    let cleaned: String = stem
        .chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return FALLBACK_TITLE.to_owned();
    }
    if trimmed.chars().count() <= MAX_TITLE {
        return trimmed.to_owned();
    }
    let mut title: String = trimmed.chars().take(MAX_TITLE - 1).collect();
    title.push(TRUNCATION_MARKER);
    title
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_rules() {
        assert_eq!(
            title_from_file_name(OsStr::new("Harbour at night.png")),
            "Harbour at night"
        );
        assert_eq!(
            title_from_file_name(OsStr::new("archive.tar.gz")),
            "archive.tar"
        );
        assert_eq!(title_from_file_name(OsStr::new(".png")), ".png");
        assert_eq!(title_from_file_name(OsStr::new("   .png")), FALLBACK_TITLE);
        assert_eq!(title_from_file_name(OsStr::new("a\u{7}b.jpg")), "a b");
        let long = "é".repeat(130) + ".png";
        let title = title_from_file_name(OsStr::new(&long));
        assert_eq!(title.chars().count(), 120);
        assert!(title.ends_with(TRUNCATION_MARKER));
        let exact = "é".repeat(120) + ".png";
        assert_eq!(title_from_file_name(OsStr::new(&exact)), "é".repeat(120));
    }

    #[test]
    fn invalid_utf8_name() {
        use std::os::unix::ffi::OsStrExt;
        let title = title_from_file_name(OsStr::from_bytes(b"caf\xff.png"));
        assert_eq!(title, "caf\u{fffd}");
    }
}
