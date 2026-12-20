//! Error taxonomy (handover §4.4, §5).
//!
//! An [`Error`] carries a closed [`ErrorCode`], an optional safe field path, a diagnostics
//! reference, a retryable flag and, for `Conflict`, the current revision. It has no free-text
//! message: the UI localises by code. Nothing in it can carry a raw internal path, a provider
//! payload or hostile manifest text, because no field accepts arbitrary text.

use std::fmt;

use crate::ids::ReferenceId;
use crate::values::Revision;
use crate::wire::{ErrorWire, RevisionWire};

macro_rules! closed_enum {
    (
        $(#[$meta:meta])*
        $name:ident { $($(#[$vmeta:meta])* $variant:ident => $text:literal),+ $(,)? }
    ) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum $name {
            $($(#[$vmeta])* $variant),+
        }

        impl $name {
            /// Every value, in declaration order. Published with the contract.
            pub const ALL: &'static [$name] = &[$($name::$variant),+];

            /// The wire string.
            #[must_use]
            pub const fn as_str(self) -> &'static str {
                match self {
                    $($name::$variant => $text),+
                }
            }

            /// Parses a wire string; unknown values are rejected.
            #[must_use]
            pub fn parse(value: &str) -> Option<Self> {
                match value {
                    $($text => Some($name::$variant),)+
                    _ => None,
                }
            }
        }

        impl ::std::fmt::Display for $name {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                f.write_str(self.as_str())
            }
        }
    };
}
pub(crate) use closed_enum;

closed_enum!(
    /// The sixteen v1 error codes.
    ErrorCode {
        InvalidManifest => "InvalidManifest",
        UnsupportedFormat => "UnsupportedFormat",
        ResourceLimit => "ResourceLimit",
        InvalidPath => "InvalidPath",
        MissingAsset => "MissingAsset",
        NotFound => "NotFound",
        UnsupportedOutput => "UnsupportedOutput",
        Unavailable => "Unavailable",
        Conflict => "Conflict",
        IoFailure => "IoFailure",
        RendererFailure => "RendererFailure",
        Busy => "Busy",
        Cancelled => "Cancelled",
        Timeout => "Timeout",
        InvalidArgument => "InvalidArgument",
        UnsupportedVersion => "UnsupportedVersion",
    }
);

/// Maximum length of a field path in bytes.
pub const MAX_FIELD_PATH_BYTES: usize = 128;

/// A safe, bounded field path such as `target.output_id` or `fields[1]`.
///
/// Only `a`–`z`, `0`–`9`, `_`, `.`, `[` and `]` are allowed, 1–128 bytes. Paths are built
/// from contract field names and indices, never from client-supplied text.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FieldPath(String);

impl FieldPath {
    /// Validates a field path.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        let ok = !value.is_empty()
            && value.len() <= MAX_FIELD_PATH_BYTES
            && value
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_.[]".contains(&b));
        ok.then(|| Self(value.to_owned()))
    }

    /// The path text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for FieldPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A request or response value broke the contract at a field.
///
/// The service turns it into an `InvalidArgument` [`Error`] with a fresh reference. A client
/// that receives a response failing validation treats it as a contract violation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArgError {
    field: FieldPath,
}

impl ArgError {
    /// An error at a contract field. `field` must be a valid [`FieldPath`]; an invalid one
    /// (which only a programming error can produce) is replaced by `invalid`.
    #[must_use]
    pub fn at(field: &str) -> Self {
        Self {
            field: FieldPath::parse(field).unwrap_or_else(|| FieldPath("invalid".to_owned())),
        }
    }

    /// Prefixes the path with a parent field, for nested values.
    #[must_use]
    pub fn within(self, parent: &str) -> Self {
        let joined = if self.field.0.starts_with('[') {
            format!("{parent}{}", self.field.0)
        } else {
            format!("{parent}.{}", self.field.0)
        };
        if joined.len() <= MAX_FIELD_PATH_BYTES {
            Self::at(&joined)
        } else {
            self
        }
    }

    /// The failing field.
    #[must_use]
    pub fn field(&self) -> &FieldPath {
        &self.field
    }
}

impl fmt::Display for ArgError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid value at {}", self.field)
    }
}

impl std::error::Error for ArgError {}

/// The contract error value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    /// Closed code; the UI localises the message by code.
    pub code: ErrorCode,
    /// Safe bounded field path, when a request field caused the error.
    pub field: Option<FieldPath>,
    /// Diagnostics reference, matching a local diagnostics record.
    pub reference: ReferenceId,
    /// Whether retrying the same operation later may succeed.
    pub retryable: bool,
    /// Current revision. Only `Conflict` may carry it: present for a revision mismatch,
    /// absent for an import `Conflict`.
    pub current_revision: Option<Revision>,
}

impl Error {
    /// An error with no field, not retryable, without a revision.
    #[must_use]
    pub fn new(code: ErrorCode, reference: ReferenceId) -> Self {
        Self {
            code,
            field: None,
            reference,
            retryable: false,
            current_revision: None,
        }
    }

    /// `InvalidArgument` at the failing field.
    #[must_use]
    pub fn invalid_argument(reference: ReferenceId, arg: ArgError) -> Self {
        Self {
            field: Some(arg.field),
            ..Self::new(ErrorCode::InvalidArgument, reference)
        }
    }

    /// `Conflict` for a revision mismatch, carrying the current revision. Nothing was mutated.
    #[must_use]
    pub fn conflict(reference: ReferenceId, current: Revision) -> Self {
        Self {
            current_revision: Some(current),
            retryable: true,
            ..Self::new(ErrorCode::Conflict, reference)
        }
    }

    /// `IoFailure` from an I/O error.
    ///
    /// Only the error kind is inspected. The message, which may name a private path, is
    /// dropped here; the service records it, redacted, in local diagnostics under the same
    /// reference.
    #[must_use]
    pub fn io_failure(reference: ReferenceId, error: &std::io::Error) -> Self {
        use std::io::ErrorKind;
        let retryable = matches!(
            error.kind(),
            ErrorKind::Interrupted | ErrorKind::WouldBlock | ErrorKind::TimedOut
        );
        Self {
            retryable,
            ..Self::new(ErrorCode::IoFailure, reference)
        }
    }

    /// Sets the field path.
    #[must_use]
    pub fn with_field(mut self, field: FieldPath) -> Self {
        self.field = Some(field);
        self
    }

    /// Sets the retryable flag.
    #[must_use]
    pub fn with_retryable(mut self, retryable: bool) -> Self {
        self.retryable = retryable;
        self
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (reference {})", self.code, self.reference)?;
        if let Some(field) = &self.field {
            write!(f, " at {field}")?;
        }
        Ok(())
    }
}

impl std::error::Error for Error {}

impl From<Error> for ErrorWire {
    fn from(e: Error) -> Self {
        ErrorWire {
            code: e.code.as_str().to_owned(),
            field: e.field.map(|f| f.0).into_iter().collect(),
            reference: e.reference.into_string(),
            retryable: e.retryable,
            current_revision: e
                .current_revision
                .map(RevisionWire::from)
                .into_iter()
                .collect(),
        }
    }
}

impl TryFrom<ErrorWire> for Error {
    type Error = ArgError;
    fn try_from(w: ErrorWire) -> Result<Self, ArgError> {
        let code = ErrorCode::parse(&w.code).ok_or_else(|| ArgError::at("code"))?;
        let field = crate::values::optional(w.field, "field")?
            .map(|f| FieldPath::parse(&f).ok_or_else(|| ArgError::at("field")))
            .transpose()?;
        let reference = ReferenceId::parse(&w.reference).map_err(|_| ArgError::at("reference"))?;
        let current_revision = crate::values::optional(w.current_revision, "current_revision")?
            .map(|r| Revision::try_from(r).map_err(|e| e.within("current_revision")))
            .transpose()?;
        // Only Conflict carries a revision. A revision-mismatch Conflict always has one; an
        // import Conflict (StartImport reused request ID, CancelImport too late) has none.
        if current_revision.is_some() && code != ErrorCode::Conflict {
            return Err(ArgError::at("current_revision"));
        }
        Ok(Self {
            code,
            field,
            reference,
            retryable: w.retryable,
            current_revision,
        })
    }
}
