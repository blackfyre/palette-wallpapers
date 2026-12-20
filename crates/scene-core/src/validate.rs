//! The scene validation pipeline (handover §3.1):
//! bytes → strict JSON → structural checks → typed manifest → semantic checks →
//! path and package checks → asset acceptance → validated scene.
//!
//! The validator command and the service import share this one implementation
//! (handover §3.4, §4.1).

use std::collections::HashMap;

use crate::asset::{self, AssetInfo, AssetKind};
use crate::diag::{Code, Diagnostic, Diagnostics, FieldPath};
use crate::fsx::{OpenError, SceneDir};
use crate::json::MAX_MANIFEST_BYTES;
use crate::manifest::{self, LayerType, Manifest};
use crate::png_scan::ScanError;

/// The manifest file name inside a scene folder.
pub const MANIFEST_FILE: &str = "scene.json";
/// Maximum number of unique referenced files per package.
pub const MAX_UNIQUE_FILES: usize = 16;
/// Maximum encoded size of all unique referenced files: 256 MiB.
pub const MAX_PACKAGE_BYTES: u64 = 256 * 1024 * 1024;

/// A scene that passed every check.
#[derive(Debug, Clone, PartialEq)]
pub struct ValidatedScene {
    /// The manifest, exactly as written.
    pub manifest: Manifest,
    /// The accepted asset for each layer, in layer order.
    pub layer_assets: Vec<AssetInfo>,
    /// The unique referenced files, in order of first reference. Nothing else in
    /// the folder belongs to the scene.
    pub files: Vec<String>,
}

/// Parses manifest bytes and applies the structural and manifest-only semantic checks.
pub fn validate_manifest_bytes(bytes: &[u8]) -> Result<Manifest, Vec<Diagnostic>> {
    let manifest = manifest::parse_manifest(bytes)?;
    let diagnostics = manifest::check_semantics(&manifest);
    if diagnostics.is_empty() {
        Ok(manifest)
    } else {
        Err(diagnostics)
    }
}

/// Validates the scene folder behind `dir`. Reads only `scene.json` and the
/// referenced files, follows no symlinks and modifies nothing.
pub fn validate_scene(dir: &SceneDir) -> Result<ValidatedScene, Vec<Diagnostic>> {
    let root = FieldPath::root();
    let manifest_file = dir.open_regular(MANIFEST_FILE).map_err(|error| {
        vec![match error {
            OpenError::Missing => {
                Diagnostic::new(Code::MissingAsset, root.clone(), "manifest.missing")
            }
            OpenError::NotRegular => {
                Diagnostic::new(Code::InvalidPath, root.clone(), "manifest.not_regular")
            }
            OpenError::TooLarge => {
                Diagnostic::new(Code::ResourceLimit, root.clone(), "manifest.size")
            }
            OpenError::Unreadable => {
                Diagnostic::new(Code::MissingAsset, root.clone(), "manifest.unreadable")
            }
        }]
    })?;
    if manifest_file.size() > MAX_MANIFEST_BYTES as u64 {
        return Err(vec![Diagnostic::new(
            Code::ResourceLimit,
            root,
            "manifest.size",
        )]);
    }
    let bytes = manifest_file.read_all().map_err(|_| {
        vec![Diagnostic::new(
            Code::MissingAsset,
            FieldPath::root(),
            "manifest.unreadable",
        )]
    })?;
    let manifest = validate_manifest_bytes(&bytes)?;
    let layers_path = FieldPath::root().field("layers");
    let file_path = |layer: usize| layers_path.index(layer).field("file");

    // Unique files in order of first reference, with the first referencing layer.
    let mut unique: Vec<(&str, usize)> = Vec::new();
    for (index, layer) in manifest.layers.iter().enumerate() {
        if !unique.iter().any(|(file, _)| *file == layer.file) {
            unique.push((&layer.file, index));
        }
    }
    if let Some(&(_, layer)) = unique.get(MAX_UNIQUE_FILES) {
        return Err(vec![Diagnostic::new(
            Code::ResourceLimit,
            file_path(layer),
            "package.files",
        )]);
    }

    let mut diags = Diagnostics::default();
    let mut opened = Vec::new();
    for &(file, layer) in &unique {
        match dir.open_regular(file) {
            Ok(handle) => opened.push(handle),
            Err(error) => {
                let (code, key) = match error {
                    OpenError::Missing => (Code::MissingAsset, "asset.missing"),
                    OpenError::NotRegular => (Code::InvalidPath, "path.not_regular"),
                    OpenError::TooLarge => (Code::ResourceLimit, "package.bytes"),
                    OpenError::Unreadable => (Code::MissingAsset, "asset.unreadable"),
                };
                diags.push(code, file_path(layer), key);
            }
        }
    }
    if !diags.is_empty() {
        return Err(diags.into_vec());
    }
    let sizes: Vec<(usize, u64)> = unique
        .iter()
        .zip(&opened)
        .map(|(&(_, layer), handle)| (layer, handle.size()))
        .collect();
    if let Some(diagnostic) = check_package_ceilings(&sizes) {
        return Err(vec![diagnostic]);
    }

    let mut inspected: HashMap<(usize, LayerType), Result<AssetInfo, ScanError>> = HashMap::new();
    for (file_index, handle) in opened.into_iter().enumerate() {
        let (file, _) = unique[file_index];
        let bytes = match handle.read_all() {
            Ok(bytes) => bytes,
            Err(_) => {
                diags.push(
                    Code::MissingAsset,
                    file_path(unique[file_index].1),
                    "asset.unreadable",
                );
                continue;
            }
        };
        for layer in manifest.layers.iter().filter(|layer| layer.file == file) {
            inspected
                .entry((file_index, layer.kind))
                .or_insert_with(|| asset::inspect(layer.kind, &bytes));
        }
    }

    let mut layer_assets = Vec::with_capacity(manifest.layers.len());
    for (index, layer) in manifest.layers.iter().enumerate() {
        let Some(file_index) = unique.iter().position(|(file, _)| *file == layer.file) else {
            continue;
        };
        let Some(result) = inspected.get(&(file_index, layer.kind)) else {
            continue;
        };
        match result {
            Ok(info) => {
                if let (AssetKind::IndexedPng { palette }, Some(cycles)) =
                    (&info.kind, &layer.cycles)
                {
                    check_cycles_against_palette(
                        cycles,
                        palette,
                        &layers_path.index(index),
                        &mut diags,
                    );
                }
                layer_assets.push(info.clone());
            }
            Err((code, key)) => diags.push(*code, file_path(index), key),
        }
    }
    if !diags.is_empty() {
        return Err(diags.into_vec());
    }
    Ok(ValidatedScene {
        files: unique.iter().map(|(file, _)| (*file).to_owned()).collect(),
        manifest,
        layer_assets,
    })
}

/// Enforces the package ceilings over unique files given as
/// `(first referencing layer, encoded size)`: at most 16 files and at most
/// 256 MiB in total, with checked arithmetic.
pub fn check_package_ceilings(files: &[(usize, u64)]) -> Option<Diagnostic> {
    let path = |layer: usize| FieldPath::root().field("layers").index(layer).field("file");
    if let Some(&(layer, _)) = files.get(MAX_UNIQUE_FILES) {
        return Some(Diagnostic::new(
            Code::ResourceLimit,
            path(layer),
            "package.files",
        ));
    }
    let mut total: u64 = 0;
    for &(layer, size) in files {
        total = match total.checked_add(size) {
            Some(total) if total <= MAX_PACKAGE_BYTES => total,
            _ => {
                return Some(Diagnostic::new(
                    Code::ResourceLimit,
                    path(layer),
                    "package.bytes",
                ));
            }
        };
    }
    None
}

/// Checks indexed-layer cycles against the decoded palette: every range must
/// end inside the palette, and every entry in a range must be fully opaque.
fn check_cycles_against_palette(
    cycles: &[manifest::Cycle],
    palette: &[[u8; 4]],
    layer_path: &FieldPath,
    diags: &mut Diagnostics,
) {
    for (index, cycle) in cycles.iter().enumerate() {
        let path = layer_path.field("cycles").index(index);
        if usize::from(cycle.last) >= palette.len() {
            diags.push(
                Code::InvalidManifest,
                path.field("last"),
                "cycle.palette_range",
            );
            continue;
        }
        let transparent = palette[usize::from(cycle.first)..=usize::from(cycle.last)]
            .iter()
            .any(|entry| entry[3] != 255);
        if transparent {
            diags.push(Code::InvalidManifest, path, "cycle.transparent_entry");
        }
    }
}
