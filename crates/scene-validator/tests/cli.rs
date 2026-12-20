//! Integration tests for `scene-validate` (handover §3.4).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::SystemTime;

use scene_core::{SceneDir, validate_scene};

const EXAMPLE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../docs/authoring/examples/palette-water"
);

struct TempDir(PathBuf);

impl TempDir {
    /// A copy of the palette-water example from the authoring guide.
    fn example_copy(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("scene-validate-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        for file in ["scene.json", "water.png"] {
            fs::copy(Path::new(EXAMPLE).join(file), path.join(file)).unwrap();
        }
        TempDir(path)
    }

    fn edit_manifest(&self, edit: impl FnOnce(&mut serde_json::Value)) {
        let file = self.0.join("scene.json");
        let mut manifest: serde_json::Value =
            serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        edit(&mut manifest);
        fs::write(file, manifest.to_string()).unwrap();
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run(arguments: &[&std::ffi::OsStr]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_scene-validate"))
        .args(arguments)
        .output()
        .unwrap()
}

fn run_on(folder: &Path) -> Output {
    run(&[folder.as_os_str()])
}

fn snapshot(root: &Path) -> BTreeMap<String, (Vec<u8>, SystemTime)> {
    fs::read_dir(root)
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            let metadata = entry.metadata().unwrap();
            (
                entry.file_name().to_string_lossy().into_owned(),
                (
                    fs::read(entry.path()).unwrap(),
                    metadata.modified().unwrap(),
                ),
            )
        })
        .collect()
}

#[test]
fn valid_folder_exits_zero() {
    let output = run_on(Path::new(EXAMPLE));
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "valid: 1 layer(s)\n"
    );
}

#[test]
fn starter_packages_exit_zero() {
    let starter = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenes/starter");
    for name in ["lagoon-light", "drifting-lantern", "harbour-dusk"] {
        let output = run_on(&starter.join(name));
        assert_eq!(output.status.code(), Some(0), "{name}");
        assert!(output.stderr.is_empty(), "{name}");
    }
}

#[test]
fn cycle_beyond_palette_exits_nonzero_with_code_and_path() {
    let dir = TempDir::example_copy("palette-range");
    // The example palette has 32 entries (0-31).
    dir.edit_manifest(|manifest| manifest["layers"][0]["cycles"][1]["last"] = 40.into());
    let output = run_on(&dir.0);
    assert_eq!(output.status.code(), Some(1));
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(
        stdout.starts_with("InvalidManifest layers[0].cycles[1].last cycle.palette_range: "),
        "{stdout}"
    );
}

#[test]
fn diagnostics_match_the_shared_library() {
    let dir = TempDir::example_copy("shared");
    dir.edit_manifest(|manifest| {
        manifest["layers"][0]["cycles"][0]["first"] = 23.into();
        manifest["canvas"]["sampling"] = "cubic".into();
    });
    let output = run_on(&dir.0);
    assert_eq!(output.status.code(), Some(1));
    let printed: Vec<String> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| line.split(':').next().unwrap().to_owned())
        .collect();
    // The service import calls the same function on its staging copy.
    let library: Vec<String> = validate_scene(&SceneDir::open(&dir.0).unwrap())
        .unwrap_err()
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(printed, library);
    assert!(!printed.is_empty());
}

#[test]
fn no_file_is_modified_on_success_or_failure() {
    let dir = TempDir::example_copy("unchanged");
    let before = snapshot(&dir.0);
    assert_eq!(run_on(&dir.0).status.code(), Some(0));
    assert_eq!(snapshot(&dir.0), before);

    dir.edit_manifest(|manifest| manifest["version"] = 2.into());
    let before = snapshot(&dir.0);
    let output = run_on(&dir.0);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        String::from_utf8(output.stdout)
            .unwrap()
            .starts_with("UnsupportedVersion version ")
    );
    assert_eq!(snapshot(&dir.0), before);
}

#[test]
fn hostile_text_is_not_printed() {
    let dir = TempDir::example_copy("hostile");
    dir.edit_manifest(|manifest| {
        manifest["title"] = "\u{1b}]0;EVIL\u{7}".repeat(40).into();
        manifest["layers"][0]["file"] = "../EVIL\u{1b}[2J.png".into();
    });
    let output = run_on(&dir.0);
    assert_eq!(output.status.code(), Some(1));
    let all = [output.stdout, output.stderr].concat();
    let text = String::from_utf8(all).unwrap();
    assert!(!text.contains("EVIL"), "{text}");
    assert!(!text.contains('\u{1b}'), "{text}");
}

#[test]
fn usage_errors_exit_two() {
    assert_eq!(run(&[]).status.code(), Some(2));
    let missing = std::env::temp_dir().join("scene-validate-does-not-exist");
    assert_eq!(run_on(&missing).status.code(), Some(2));
    let file = Path::new(EXAMPLE).join("scene.json");
    assert_eq!(run_on(&file).status.code(), Some(2));
    assert_eq!(run(&["--help".as_ref()]).status.code(), Some(0));
}
