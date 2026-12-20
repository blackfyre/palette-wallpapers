//! Typed identifiers (handover §4.4 `Id`).
//!
//! Every ID is a UUID string on the wire (`s`). Inside Rust each kind has its own wrapper,
//! so a wallpaper ID cannot be passed where an output ID is expected. The contract accepts
//! only the canonical lowercase hyphenated form (`8-4-4-4-12` hexadecimal digits), so two
//! spellings of one UUID can never name two different entries.

use std::fmt;

/// Length of the canonical hyphenated UUID form.
pub const UUID_LEN: usize = 36;

/// Returns `true` when `value` is a canonical lowercase hyphenated UUID.
#[must_use]
pub fn is_canonical_uuid(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == UUID_LEN
        && bytes.iter().enumerate().all(|(index, &byte)| match index {
            8 | 13 | 18 | 23 => byte == b'-',
            _ => byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte),
        })
}

/// Formats 16 bytes as a canonical lowercase hyphenated UUID string.
#[must_use]
pub fn format_uuid(bytes: [u8; 16]) -> String {
    let mut out = String::with_capacity(UUID_LEN);
    for (index, byte) in bytes.iter().enumerate() {
        if matches!(index, 4 | 6 | 8 | 10) {
            out.push('-');
        }
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

/// Formats 16 random bytes as a version 4, RFC 9562 variant UUID.
#[must_use]
pub fn format_uuid_v4(mut bytes: [u8; 16]) -> String {
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    format_uuid(bytes)
}

/// The value is not a canonical UUID.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidId;

impl fmt::Display for InvalidId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("not a canonical lowercase UUID")
    }
}

impl std::error::Error for InvalidId {}

macro_rules! id_type {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(String);

        impl $name {
            /// Validates and wraps a canonical UUID string.
            ///
            /// # Errors
            /// Returns [`InvalidId`] for an empty, malformed or non-canonical value.
            pub fn parse(value: &str) -> Result<Self, InvalidId> {
                if is_canonical_uuid(value) {
                    Ok(Self(value.to_owned()))
                } else {
                    Err(InvalidId)
                }
            }

            /// Builds a version 4 UUID from 16 random bytes supplied by the caller.
            #[must_use]
            pub fn from_random_bytes(bytes: [u8; 16]) -> Self {
                Self(format_uuid_v4(bytes))
            }

            /// The canonical string form.
            #[must_use]
            pub fn as_str(&self) -> &str {
                &self.0
            }

            /// Converts into the wire string.
            #[must_use]
            pub fn into_string(self) -> String {
                self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl std::str::FromStr for $name {
            type Err = InvalidId;
            fn from_str(value: &str) -> Result<Self, InvalidId> {
                Self::parse(value)
            }
        }

        impl From<$name> for String {
            fn from(id: $name) -> String {
                id.0
            }
        }
    };
}

id_type!(
    /// A managed library entry.
    WallpaperId
);
id_type!(
    /// A persistent output (display) identity.
    OutputId
);
id_type!(
    /// A client-chosen request ID for idempotent StartImport.
    RequestId
);
id_type!(
    /// An import job.
    JobId
);
id_type!(
    /// A preview session handle.
    PreviewId
);
id_type!(
    /// A diagnostics reference carried by every error.
    ReferenceId
);
id_type!(
    /// A service-process epoch inside a Revision.
    EpochId
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_canonical_lowercase() {
        assert!(WallpaperId::parse("0f8fad5b-d9cb-469f-a165-70867728950e").is_ok());
    }

    #[test]
    fn rejects_empty_malformed_and_uppercase() {
        for bad in [
            "",
            "0f8fad5b",
            "0f8fad5b-d9cb-469f-a165-70867728950",
            "0f8fad5b-d9cb-469f-a165-70867728950e0",
            "0f8fad5bxd9cb-469f-a165-70867728950e",
            "0F8FAD5B-D9CB-469F-A165-70867728950E",
            "{0f8fad5b-d9cb-469f-a165-70867728950e}",
            "0f8fad5b-d9cb-469f-a165-70867728950g",
            "../../../../etc/passwd-aaaaaaaaaaaaaa",
        ] {
            assert_eq!(OutputId::parse(bad), Err(InvalidId), "{bad:?}");
        }
    }

    #[test]
    fn v4_from_bytes_is_canonical_with_version_and_variant() {
        let id = JobId::from_random_bytes([0xff; 16]);
        assert_eq!(id.as_str(), "ffffffff-ffff-4fff-bfff-ffffffffffff");
        assert!(is_canonical_uuid(id.as_str()));
        let id = JobId::from_random_bytes([0; 16]);
        assert_eq!(id.as_str(), "00000000-0000-4000-8000-000000000000");
    }
}
