//! Diagnostic model shared by the validator command and the service import.
//!
//! A diagnostic carries a stable [`Code`] aligned with the IPC error taxonomy, a
//! bounded [`FieldPath`] and a stable message key. None of the three can contain
//! text from the manifest or the assets: field paths are built only from schema
//! field names and array indices, and message keys are static strings (ADR 0083).

use std::fmt;

/// Error codes aligned with the IPC error taxonomy (handover §4.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Code {
    /// The manifest is not valid JSON, has a duplicate key, or breaks a schema or semantic rule.
    InvalidManifest,
    /// An asset has an unsupported format, sample type, colour signalling or type mismatch.
    UnsupportedFormat,
    /// A size, count, dimension, nesting or duration ceiling is exceeded.
    ResourceLimit,
    /// A layer file path breaks the path rules or names a symlink or special file.
    InvalidPath,
    /// A referenced file does not exist.
    MissingAsset,
    /// The manifest declares a format version other than 1.
    UnsupportedVersion,
}

impl Code {
    /// The stable wire name of the code.
    pub const fn as_str(self) -> &'static str {
        match self {
            Code::InvalidManifest => "InvalidManifest",
            Code::UnsupportedFormat => "UnsupportedFormat",
            Code::ResourceLimit => "ResourceLimit",
            Code::InvalidPath => "InvalidPath",
            Code::MissingAsset => "MissingAsset",
            Code::UnsupportedVersion => "UnsupportedVersion",
        }
    }
}

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One segment of a field path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Segment {
    /// A field name defined by the schema. Never text taken from the input.
    Field(&'static str),
    /// An array index.
    Index(usize),
}

/// A bounded path to a manifest field, such as `layers[1].cycles[0].last`.
///
/// The empty path refers to the manifest as a whole and displays as `manifest`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct FieldPath(Vec<Segment>);

impl FieldPath {
    /// The path of the manifest as a whole.
    pub fn root() -> Self {
        FieldPath(Vec::new())
    }

    /// Returns this path extended by a schema field name.
    pub fn field(&self, name: &'static str) -> Self {
        let mut segments = self.0.clone();
        segments.push(Segment::Field(name));
        FieldPath(segments)
    }

    /// Returns this path extended by an array index.
    pub fn index(&self, index: usize) -> Self {
        let mut segments = self.0.clone();
        segments.push(Segment::Index(index));
        FieldPath(segments)
    }

    /// The path segments.
    pub fn segments(&self) -> &[Segment] {
        &self.0
    }
}

impl fmt::Display for FieldPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.is_empty() {
            return f.write_str("manifest");
        }
        for (position, segment) in self.0.iter().enumerate() {
            match segment {
                Segment::Field(name) if position == 0 => f.write_str(name)?,
                Segment::Field(name) => write!(f, ".{name}")?,
                Segment::Index(index) => write!(f, "[{index}]")?,
            }
        }
        Ok(())
    }
}

/// One validation failure.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Diagnostic {
    /// The IPC-aligned error code.
    pub code: Code,
    /// The field the failure refers to.
    pub field_path: FieldPath,
    /// A stable key for the localised message, such as `title.length`.
    pub message_key: &'static str,
}

impl Diagnostic {
    /// Creates a diagnostic.
    pub fn new(code: Code, field_path: FieldPath, message_key: &'static str) -> Self {
        Diagnostic {
            code,
            field_path,
            message_key,
        }
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {} {}", self.code, self.field_path, self.message_key)
    }
}

/// The most diagnostics that one validation run reports. Later failures are dropped.
pub const MAX_DIAGNOSTICS: usize = 64;

/// A bounded collection of diagnostics.
#[derive(Debug, Default)]
pub(crate) struct Diagnostics(Vec<Diagnostic>);

impl Diagnostics {
    pub(crate) fn push(&mut self, code: Code, path: FieldPath, key: &'static str) {
        if self.0.len() < MAX_DIAGNOSTICS {
            self.0.push(Diagnostic::new(code, path, key));
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn into_vec(self) -> Vec<Diagnostic> {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn field_path_display() {
        let path = FieldPath::root()
            .field("layers")
            .index(1)
            .field("cycles")
            .index(0)
            .field("last");
        assert_eq!(path.to_string(), "layers[1].cycles[0].last");
        assert_eq!(FieldPath::root().to_string(), "manifest");
    }
}
