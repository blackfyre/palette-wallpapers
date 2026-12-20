//! User-facing messages, localised by error code (handover §4.4: "localised UI message by
//! code"). The service never sends free text, so nothing hostile reaches the screen. English
//! (en-GB) only in v1 (ADR 0018).

use ipc_contract::error::{Error, ErrorCode};

use crate::snapshot::Unavailable;

/// Actionable message for a contract error.
#[must_use]
pub fn message(code: ErrorCode) -> &'static str {
    match code {
        ErrorCode::InvalidManifest => {
            "The scene manifest is not valid. Fix the scene and import it again."
        }
        ErrorCode::UnsupportedFormat => "This file format is not supported. Use PNG, APNG or JPEG.",
        ErrorCode::ResourceLimit => {
            "This wallpaper exceeds a size or resource limit. Choose a smaller one or free some displays."
        }
        ErrorCode::InvalidPath => {
            "That location cannot be imported. Choose a regular local file or folder."
        }
        ErrorCode::MissingAsset => {
            "A file that the scene needs is missing. Reimport the wallpaper or remove it."
        }
        ErrorCode::NotFound => "The item no longer exists. The view has been refreshed.",
        ErrorCode::UnsupportedOutput => {
            "That display is not connected or not supported. Choose another target."
        }
        ErrorCode::Unavailable => "This feature is not available on this system.",
        ErrorCode::Conflict => {
            "Another change happened first. The view has been refreshed; check it and try again."
        }
        ErrorCode::IoFailure => {
            "The wallpaper service could not read or write its files. Try again."
        }
        ErrorCode::RendererFailure => {
            "The wallpaper could not be shown. The COSMIC background is used instead. Use Retry to try again."
        }
        ErrorCode::Busy => {
            "The wallpaper service is busy with another operation. Try again when it finishes."
        }
        ErrorCode::Cancelled => "The operation was cancelled.",
        ErrorCode::Timeout => "The operation took too long. Try again.",
        ErrorCode::InvalidArgument => {
            "The request was not accepted. Refresh the view and try again."
        }
        ErrorCode::UnsupportedVersion => {
            "The wallpaper service is a different version. Update the applet and the service together."
        }
    }
}

/// Message with the diagnostics reference, so the user can match it in a local diagnostics
/// export.
#[must_use]
pub fn describe(error: &Error) -> String {
    format!("{} (Reference {})", message(error.code), error.reference)
}

/// Message for an unusable service.
#[must_use]
pub fn unavailable(reason: &Unavailable) -> &'static str {
    match reason {
        Unavailable::NotReachable => "The wallpaper service is not running.",
        Unavailable::IncompatibleVersion { .. } => {
            "The wallpaper service is a different version. Update the applet and the service together."
        }
        Unavailable::ContractViolation => "The wallpaper service sent an unexpected reply.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{REFERENCE, error};

    #[test]
    fn every_code_has_a_message_and_describe_adds_the_reference() {
        for &code in ErrorCode::ALL {
            assert!(message(code).ends_with('.'), "{code}");
        }
        let text = describe(&error(ErrorCode::ResourceLimit));
        assert!(text.starts_with("This wallpaper exceeds"));
        assert!(text.contains(REFERENCE));
    }
}
