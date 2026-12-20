//! `scene-validate`: validates a scene folder against scene format v1
//! (handover §3.4).
//!
//! Exit status: 0 when the folder is valid, 1 when validation fails, 2 for a
//! usage error or a folder that cannot be opened. Each failure prints one line:
//! `<code> <field path> <message key>: <message>`. Lines never contain text from
//! the manifest or the assets. The command opens files read-only, writes no file
//! and makes no network connection.

use std::ffi::OsString;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use scene_core::{SceneDir, validate_scene};

mod messages;

const USAGE: &str = "Usage: scene-validate <scene-folder>\n\n\
Validates a scene folder (scene.json and the files it references) against scene\n\
format v1. Exit status: 0 valid, 1 invalid, 2 usage error or unreadable folder.\n";

fn main() -> ExitCode {
    let arguments: Vec<OsString> = std::env::args_os().skip(1).collect();
    let folder = match arguments.as_slice() {
        [flag] if flag == "-h" || flag == "--help" => {
            print!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        [folder] => PathBuf::from(folder),
        _ => {
            eprint!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    let Ok(dir) = SceneDir::open(&folder) else {
        eprintln!("error: the scene folder cannot be opened as a directory");
        return ExitCode::from(2);
    };
    let mut out = io::stdout().lock();
    match validate_scene(&dir) {
        Ok(scene) => {
            let _ = writeln!(out, "valid: {} layer(s)", scene.manifest.layers.len());
            ExitCode::SUCCESS
        }
        Err(diagnostics) => {
            for diagnostic in &diagnostics {
                let _ = writeln!(
                    out,
                    "{} {} {}: {}",
                    diagnostic.code,
                    diagnostic.field_path,
                    diagnostic.message_key,
                    messages::message(diagnostic.message_key)
                );
            }
            ExitCode::from(1)
        }
    }
}
