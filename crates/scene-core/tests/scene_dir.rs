//! Whole-folder validation: path containment and file-type checks, package
//! ceilings, cycles against the decoded palette, and source immutability
//! (handover §3.1, §5).

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::time::SystemTime;

use common::*;
use scene_core::validate::{MAX_PACKAGE_BYTES, check_package_ceilings};
use scene_core::{Code, Diagnostic, SceneDir, validate_scene};
use serde_json::{Value, json};

/// Writes the normative example with valid assets.
fn harbour_scene() -> TempDir {
    let dir = TempDir::new();
    dir.write_manifest(&normative_example());
    dir.write("harbour.png", &indexed_png(640, 360, 64, None));
    dir.write("ferry.apng", &apng(64, 32, 3, (1, 10)));
    dir.write("foreground.png", &rgba_png(640, 360));
    dir
}

fn validate(dir: &TempDir) -> Result<scene_core::ValidatedScene, Vec<Diagnostic>> {
    validate_scene(&SceneDir::open(dir.path()).unwrap())
}

fn expect(dir: &TempDir, code: Code, path: &str, key: &str) {
    let diagnostics = validate(dir).expect_err("validation should fail");
    assert!(
        diagnostics.iter().any(|diagnostic| diagnostic.code == code
            && diagnostic.field_path.to_string() == path
            && diagnostic.message_key == key),
        "expected {code} {path} {key}, got {diagnostics:?}"
    );
}

fn set_file(dir: &TempDir, layer: usize, file: &str) {
    let mut manifest = normative_example();
    manifest["layers"][layer]["file"] = json!(file);
    dir.write_manifest(&manifest);
}

#[test]
fn normative_example_with_valid_assets_is_accepted() {
    let dir = harbour_scene();
    let scene = validate(&dir).unwrap();
    assert_eq!(scene.layer_assets.len(), 3);
    assert_eq!(scene.files, ["harbour.png", "ferry.apng", "foreground.png"]);
}

// ------------------------------------------------ 2.2 paths

#[test]
fn parent_traversal_is_rejected() {
    let dir = harbour_scene();
    set_file(&dir, 2, "../foreground.png");
    expect(
        &dir,
        Code::InvalidPath,
        "layers[2].file",
        "path.dot_component",
    );
}

#[test]
fn absolute_backslash_and_control_paths_are_rejected() {
    let dir = harbour_scene();
    for (file, key) in [
        ("/tmp/foreground.png", "path.absolute"),
        ("art\\foreground.png", "path.backslash"),
        ("fore\u{7}ground.png", "path.control_character"),
    ] {
        set_file(&dir, 2, file);
        expect(&dir, Code::InvalidPath, "layers[2].file", key);
    }
}

#[test]
fn symlinked_asset_is_rejected_even_inside_the_folder() {
    let dir = harbour_scene();
    symlink("foreground.png", dir.path().join("link.png")).unwrap();
    set_file(&dir, 2, "link.png");
    expect(
        &dir,
        Code::InvalidPath,
        "layers[2].file",
        "path.not_regular",
    );
}

#[test]
fn symlinked_parent_directory_is_rejected() {
    let dir = harbour_scene();
    dir.write("real/foreground.png", &rgba_png(4, 4));
    symlink("real", dir.path().join("art")).unwrap();
    set_file(&dir, 2, "art/foreground.png");
    expect(
        &dir,
        Code::InvalidPath,
        "layers[2].file",
        "path.not_regular",
    );
    // The same file through the real directory is accepted.
    set_file(&dir, 2, "real/foreground.png");
    assert!(validate(&dir).is_ok());
}

#[test]
fn fifo_is_rejected_without_being_opened() {
    let dir = harbour_scene();
    rustix::fs::mknodat(
        rustix::fs::CWD,
        dir.path().join("pipe.png"),
        rustix::fs::FileType::Fifo,
        rustix::fs::Mode::from_raw_mode(0o600),
        0,
    )
    .unwrap();
    set_file(&dir, 2, "pipe.png");
    // Opening a FIFO for reading with no writer would block; returning proves it was not opened.
    expect(
        &dir,
        Code::InvalidPath,
        "layers[2].file",
        "path.not_regular",
    );
}

#[test]
fn directory_is_rejected() {
    let dir = harbour_scene();
    fs::create_dir(dir.path().join("folder.png")).unwrap();
    set_file(&dir, 2, "folder.png");
    expect(
        &dir,
        Code::InvalidPath,
        "layers[2].file",
        "path.not_regular",
    );
}

#[test]
fn missing_file_is_reported() {
    let dir = harbour_scene();
    set_file(&dir, 2, "absent.png");
    expect(&dir, Code::MissingAsset, "layers[2].file", "asset.missing");
    set_file(&dir, 2, "absent/foreground.png");
    expect(&dir, Code::MissingAsset, "layers[2].file", "asset.missing");
}

#[test]
fn missing_or_symlinked_manifest_is_reported() {
    let dir = TempDir::new();
    expect(&dir, Code::MissingAsset, "manifest", "manifest.missing");
    let other = harbour_scene();
    symlink(
        other.path().join("scene.json"),
        dir.path().join("scene.json"),
    )
    .unwrap();
    expect(&dir, Code::InvalidPath, "manifest", "manifest.not_regular");
}

#[test]
fn oversized_manifest_file_is_rejected_before_reading() {
    let dir = harbour_scene();
    let file = fs::OpenOptions::new()
        .write(true)
        .open(dir.path().join("scene.json"))
        .unwrap();
    file.set_len(65_537).unwrap();
    expect(&dir, Code::ResourceLimit, "manifest", "manifest.size");
}

// ------------------------------------------------ referenced files only

#[test]
fn unreferenced_entries_are_ignored() {
    let dir = harbour_scene();
    dir.write("notes.txt", b"not an image");
    symlink("/etc/passwd", dir.path().join("dangling-link")).unwrap();
    let scene = validate(&dir).unwrap();
    assert!(!scene.files.iter().any(|file| file == "notes.txt"));
}

#[test]
fn shared_file_counts_once() {
    let dir = harbour_scene();
    let mut manifest = normative_example();
    manifest["layers"][1] = json!({"id": "again", "type": "image", "file": "foreground.png", "x": 0, "y": 0, "opacity": 0.5});
    dir.write_manifest(&manifest);
    let scene = validate(&dir).unwrap();
    assert_eq!(scene.files, ["harbour.png", "foreground.png"]);
    assert_eq!(scene.layer_assets.len(), 3);
}

#[test]
fn jpeg_named_png_on_image_layer_is_accepted_by_signature() {
    let dir = harbour_scene();
    dir.write("art.png", &jpeg_fixture("rgb-400x300.jpg"));
    set_file(&dir, 2, "art.png");
    let scene = validate(&dir).unwrap();
    assert!(matches!(
        scene.layer_assets[2].kind,
        scene_core::asset::AssetKind::Jpeg { .. }
    ));
}

#[test]
fn asset_failures_name_the_layer_file() {
    let dir = harbour_scene();
    dir.write("ferry.apng", &rgba_png(4, 4));
    expect(
        &dir,
        Code::UnsupportedFormat,
        "layers[1].file",
        "apng.not_animated",
    );
}

// ------------------------------------------------ 2.3 cycles against the palette

fn indexed_scene(palette_len: usize, trns: Option<&[u8]>, cycles: Value) -> TempDir {
    let dir = TempDir::new();
    dir.write("art.png", &palette_png_for_cycles(palette_len, trns));
    dir.write_manifest(&json!({
        "version": 1,
        "title": "Cycles",
        "canvas": {"width": 8, "height": 4, "background": "#000000", "sampling": "nearest"},
        "layers": [{"id": "art", "type": "indexed", "file": "art.png", "x": 0, "y": 0, "opacity": 1, "cycles": cycles}]
    }));
    dir
}

fn cycle(first: u32, last: u32) -> Value {
    json!({"first": first, "last": last, "step_ms": 100, "direction": "reverse", "interpolation": "smooth"})
}

#[test]
fn cycle_ending_at_last_palette_entry_is_accepted() {
    assert!(validate(&indexed_scene(32, None, json!([cycle(24, 31)]))).is_ok());
}

#[test]
fn cycle_beyond_palette_is_rejected() {
    let dir = indexed_scene(32, None, json!([cycle(24, 32)]));
    expect(
        &dir,
        Code::InvalidManifest,
        "layers[0].cycles[0].last",
        "cycle.palette_range",
    );
}

#[test]
fn transparent_entry_inside_a_cycle_is_rejected() {
    let mut trns = vec![255u8; 40];
    trns[34] = 0;
    let dir = indexed_scene(40, Some(&trns), json!([cycle(32, 39)]));
    expect(
        &dir,
        Code::InvalidManifest,
        "layers[0].cycles[0]",
        "cycle.transparent_entry",
    );
}

#[test]
fn transparent_entry_outside_cycles_is_accepted() {
    let mut trns = vec![255u8; 40];
    trns[0] = 0;
    assert!(validate(&indexed_scene(40, Some(&trns), json!([cycle(32, 39)]))).is_ok());
}

#[test]
fn second_cycle_is_checked_independently() {
    let dir = indexed_scene(32, None, json!([cycle(0, 7), cycle(8, 40)]));
    expect(
        &dir,
        Code::InvalidManifest,
        "layers[0].cycles[1].last",
        "cycle.palette_range",
    );
}

// ------------------------------------------------ 2.4 package ceilings

#[test]
fn seventeen_layers_are_rejected() {
    let dir = harbour_scene();
    let layers: Vec<Value> = (0..17)
        .map(|index| json!({"id": format!("l{index}"), "type": "image", "file": "foreground.png", "x": 0, "y": 0, "opacity": 1}))
        .collect();
    let mut manifest = normative_example();
    manifest["layers"] = Value::Array(layers);
    dir.write_manifest(&manifest);
    expect(&dir, Code::ResourceLimit, "layers", "layers.count");
}

#[test]
fn seventeen_unique_files_are_rejected() {
    // With one file per layer and at most 16 layers, 17 unique files cannot reach
    // this check through a manifest; the ceiling is tested on the function itself.
    let sixteen: Vec<(usize, u64)> = (0..16).map(|layer| (layer, 1)).collect();
    assert_eq!(check_package_ceilings(&sixteen), None);
    let seventeen: Vec<(usize, u64)> = (0..17).map(|layer| (layer, 1)).collect();
    let diagnostic = check_package_ceilings(&seventeen).unwrap();
    assert_eq!(diagnostic.code, Code::ResourceLimit);
    assert_eq!(diagnostic.message_key, "package.files");
    assert_eq!(diagnostic.field_path.to_string(), "layers[16].file");
}

#[test]
fn encoded_total_ceiling_uses_checked_arithmetic() {
    assert_eq!(check_package_ceilings(&[(0, MAX_PACKAGE_BYTES)]), None);
    let over = check_package_ceilings(&[(0, MAX_PACKAGE_BYTES - 10), (1, 11)]).unwrap();
    assert_eq!(
        (over.code, over.message_key),
        (Code::ResourceLimit, "package.bytes")
    );
    assert_eq!(over.field_path.to_string(), "layers[1].file");
    let wrapped = check_package_ceilings(&[(0, u64::MAX), (1, 2)]).unwrap();
    assert_eq!(wrapped.message_key, "package.bytes");
}

#[test]
fn package_of_256_mib_plus_one_byte_is_rejected() {
    // A sparse file reports its size through fstat without using disk space.
    let dir = harbour_scene();
    let foreground = rgba_png(640, 360);
    dir.write("foreground.png", &foreground);
    let harbour_len = fs::metadata(dir.path().join("harbour.png")).unwrap().len();
    let ferry_len = fs::metadata(dir.path().join("ferry.apng")).unwrap().len();
    let padding = MAX_PACKAGE_BYTES + 1 - harbour_len - ferry_len;
    let file = fs::OpenOptions::new()
        .write(true)
        .open(dir.path().join("foreground.png"))
        .unwrap();
    file.set_len(padding).unwrap();
    expect(&dir, Code::ResourceLimit, "layers[2].file", "package.bytes");
    // Exactly 256 MiB passes the package ceiling; the padded PNG still decodes,
    // because bytes after IEND are ignored.
    file.set_len(padding - 1).unwrap();
    let result = validate(&dir);
    assert!(
        !matches!(&result, Err(diagnostics) if diagnostics.iter().any(|d| d.message_key == "package.bytes")),
        "{result:?}"
    );
}

// ------------------------------------------------ sources never modified

fn snapshot(root: &Path) -> BTreeMap<String, (Vec<u8>, SystemTime)> {
    let mut out = BTreeMap::new();
    for entry in fs::read_dir(root).unwrap() {
        let entry = entry.unwrap();
        let metadata = fs::symlink_metadata(entry.path()).unwrap();
        if metadata.is_file() {
            out.insert(
                entry.file_name().to_string_lossy().into_owned(),
                (
                    fs::read(entry.path()).unwrap(),
                    metadata.modified().unwrap(),
                ),
            );
        }
    }
    out
}

#[test]
fn validation_never_modifies_sources() {
    for broken in [false, true] {
        let dir = harbour_scene();
        if broken {
            dir.write("ferry.apng", &rgba_png(4, 4));
        }
        let before = snapshot(dir.path());
        let result = validate(&dir);
        assert_eq!(result.is_ok(), !broken);
        assert_eq!(snapshot(dir.path()), before);
    }
}
