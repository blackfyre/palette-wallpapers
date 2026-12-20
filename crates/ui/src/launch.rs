//! Opening the library window from the applet with the popup's selected target (FR-01
//! "Navigation to the library"), and parsing those arguments in the library.

use ipc_contract::ids::OutputId;
use ipc_contract::values::Target;

/// Library executable name; found on `PATH` (installed into `~/.local/bin`).
pub const LIBRARY_EXECUTABLE: &str = "palette-wallpapers-library";

/// Which view the library opens in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    /// Gallery and detail.
    Library,
    /// Per-target settings and capabilities.
    Settings,
}

/// Library start arguments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Args {
    /// Initial target.
    pub target: Target,
    /// Initial view.
    pub view: View,
}

impl Default for Args {
    fn default() -> Self {
        Self {
            target: Target::Default,
            view: View::Library,
        }
    }
}

/// Command-line arguments for `args`.
#[must_use]
pub fn to_args(args: &Args) -> Vec<String> {
    let mut out = Vec::new();
    if let Target::Display(id) = &args.target {
        out.push("--target".to_owned());
        out.push(id.as_str().to_owned());
    }
    if args.view == View::Settings {
        out.push("--settings".to_owned());
    }
    out
}

/// Parses library arguments. Unknown or malformed values fall back to the defaults, so a
/// stale applet never prevents the window from opening.
#[must_use]
pub fn parse_args(argv: impl IntoIterator<Item = String>) -> Args {
    let mut args = Args::default();
    let mut it = argv.into_iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--settings" => args.view = View::Settings,
            "--target" => {
                if let Some(id) = it.next().and_then(|v| OutputId::parse(&v).ok()) {
                    args.target = Target::Display(id);
                }
            }
            _ => {}
        }
    }
    args
}

/// Starts the library window as a detached process. The child is reaped by a background
/// thread, so no zombie stays behind the long-running applet.
///
/// # Errors
/// When the executable cannot be started.
pub fn open_library(args: &Args) -> std::io::Result<()> {
    let mut child = std::process::Command::new(LIBRARY_EXECUTABLE)
        .args(to_args(args))
        .stdin(std::process::Stdio::null())
        .spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const B: &str = "b0000000-0000-4000-8000-00000000000b";

    #[test]
    fn display_target_and_settings_round_trip() {
        let args = Args {
            target: Target::Display(OutputId::parse(B).unwrap()),
            view: View::Settings,
        };
        assert_eq!(parse_args(to_args(&args)), args);
        assert_eq!(parse_args(to_args(&Args::default())), Args::default());
    }

    #[test]
    fn malformed_target_falls_back_to_default() {
        let args = parse_args(["--target".to_owned(), "not-a-uuid".to_owned()]);
        assert_eq!(args.target, Target::Default);
    }
}
