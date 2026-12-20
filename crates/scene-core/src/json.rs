//! Strict JSON parsing for the scene manifest (handover §3.1, Appendix A).
//!
//! The parser accepts only UTF-8 JSON of at most [`MAX_MANIFEST_BYTES`] with at
//! most [`MAX_NESTING`] levels of nesting, and rejects duplicate object keys
//! before any schema or semantic check runs. serde_json tokenises the input; a
//! custom visitor builds an order-preserving tree and enforces the depth and
//! duplicate-key rules, because serde_json alone keeps the last duplicate.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::fmt;

use serde::de::{self, DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor};

use crate::diag::{Code, Diagnostic, FieldPath};

/// Maximum manifest size: 64 KiB (handover §3.1).
pub const MAX_MANIFEST_BYTES: usize = 64 * 1024;

/// Maximum JSON nesting depth. The top-level object is level 1.
pub const MAX_NESTING: usize = 16;

/// A JSON number as serde_json reports it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Number {
    /// A non-negative integer literal.
    Unsigned(u64),
    /// A negative integer literal.
    Signed(i64),
    /// A literal with a fraction or exponent.
    Float(f64),
}

impl Number {
    /// Returns the value as an integer when it has no fractional part.
    ///
    /// JSON Schema treats `1.0` as an integer, so this does too.
    pub fn as_integer(self) -> Option<i128> {
        match self {
            Number::Unsigned(value) => Some(i128::from(value)),
            Number::Signed(value) => Some(i128::from(value)),
            Number::Float(value) => {
                // `as` saturates outside the i128 range, so a huge integral value
                // still counts as an integer and then fails its range check.
                if value.is_finite() && value.fract() == 0.0 {
                    #[allow(clippy::cast_possible_truncation)]
                    Some(value as i128)
                } else {
                    None
                }
            }
        }
    }

    /// Returns the value as a float.
    pub fn as_f64(self) -> f64 {
        match self {
            #[allow(clippy::cast_precision_loss)]
            Number::Unsigned(value) => value as f64,
            #[allow(clippy::cast_precision_loss)]
            Number::Signed(value) => value as f64,
            Number::Float(value) => value,
        }
    }
}

/// An order-preserving JSON value with no duplicate object keys.
#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    /// `null`.
    Null,
    /// `true` or `false`.
    Bool(bool),
    /// A number.
    Number(Number),
    /// A string.
    String(String),
    /// An array.
    Array(Vec<Json>),
    /// An object, in source order.
    Object(Vec<(String, Json)>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Failure {
    DuplicateKey,
    TooDeep,
}

struct Seed<'a> {
    depth: usize,
    failure: &'a Cell<Option<Failure>>,
}

impl<'de> DeserializeSeed<'de> for Seed<'_> {
    type Value = Json;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Json, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl Seed<'_> {
    fn child(&self) -> Seed<'_> {
        Seed {
            depth: self.depth + 1,
            failure: self.failure,
        }
    }

    /// Only containers count as nesting levels; scalars do not.
    fn enter<E: de::Error>(&self) -> Result<(), E> {
        if self.depth > MAX_NESTING {
            return Err(self.fail(Failure::TooDeep));
        }
        Ok(())
    }

    fn fail<E: de::Error>(&self, failure: Failure) -> E {
        self.failure.set(Some(failure));
        E::custom("manifest rule violated")
    }
}

impl<'de> Visitor<'de> for Seed<'_> {
    type Value = Json;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a JSON value")
    }

    fn visit_unit<E: de::Error>(self) -> Result<Json, E> {
        Ok(Json::Null)
    }

    fn visit_bool<E: de::Error>(self, value: bool) -> Result<Json, E> {
        Ok(Json::Bool(value))
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<Json, E> {
        Ok(Json::Number(Number::Unsigned(value)))
    }

    fn visit_i64<E: de::Error>(self, value: i64) -> Result<Json, E> {
        Ok(Json::Number(Number::Signed(value)))
    }

    fn visit_f64<E: de::Error>(self, value: f64) -> Result<Json, E> {
        Ok(Json::Number(Number::Float(value)))
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<Json, E> {
        Ok(Json::String(value.to_owned()))
    }

    fn visit_string<E: de::Error>(self, value: String) -> Result<Json, E> {
        Ok(Json::String(value))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Json, A::Error> {
        self.enter()?;
        let mut items = Vec::new();
        loop {
            let child = self.child();
            match seq.next_element_seed(child)? {
                Some(item) => items.push(item),
                None => break,
            }
        }
        Ok(Json::Array(items))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Json, A::Error> {
        self.enter()?;
        let mut entries = Vec::new();
        let mut seen = BTreeSet::new();
        while let Some(key) = map.next_key::<String>()? {
            if !seen.insert(key.clone()) {
                return Err(self.fail(Failure::DuplicateKey));
            }
            let child = self.child();
            let value = map.next_value_seed(child)?;
            entries.push((key, value));
        }
        Ok(Json::Object(entries))
    }
}

/// Parses manifest bytes strictly.
///
/// Fails with `ResourceLimit` when the input exceeds 64 KiB or 16 levels of
/// nesting, and with `InvalidManifest` for invalid UTF-8, invalid JSON, trailing
/// content or a duplicate object key.
pub fn parse_strict(bytes: &[u8]) -> Result<Json, Diagnostic> {
    let root = FieldPath::root();
    if bytes.len() > MAX_MANIFEST_BYTES {
        return Err(Diagnostic::new(Code::ResourceLimit, root, "manifest.size"));
    }
    let failure = Cell::new(None);
    let mut deserializer = serde_json::Deserializer::from_slice(bytes);
    let seed = Seed {
        depth: 1,
        failure: &failure,
    };
    let result = seed
        .deserialize(&mut deserializer)
        .and_then(|value| deserializer.end().map(|()| value));
    match (result, failure.get()) {
        (Ok(value), None) => Ok(value),
        (_, Some(Failure::DuplicateKey)) => Err(Diagnostic::new(
            Code::InvalidManifest,
            root,
            "manifest.duplicate_key",
        )),
        (_, Some(Failure::TooDeep)) => Err(Diagnostic::new(
            Code::ResourceLimit,
            root,
            "manifest.nesting",
        )),
        (Err(_), None) => Err(Diagnostic::new(
            Code::InvalidManifest,
            root,
            "manifest.syntax",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nested(depth: usize) -> String {
        // depth 1 is `{}`; each further level wraps the value in an array.
        let mut text = String::from("{\"a\":");
        for _ in 1..depth {
            text.push('[');
        }
        text.push('1');
        for _ in 1..depth {
            text.push(']');
        }
        text.push('}');
        text
    }

    #[test]
    fn accepts_sixteen_levels() {
        assert!(parse_strict(nested(16).as_bytes()).is_ok());
    }

    #[test]
    fn rejects_seventeen_levels() {
        let diagnostic = parse_strict(nested(17).as_bytes()).unwrap_err();
        assert_eq!(diagnostic.code, Code::ResourceLimit);
        assert_eq!(diagnostic.message_key, "manifest.nesting");
    }

    #[test]
    fn rejects_duplicate_key() {
        let diagnostic = parse_strict(br#"{"title":"a","title":"b"}"#).unwrap_err();
        assert_eq!(diagnostic.code, Code::InvalidManifest);
        assert_eq!(diagnostic.message_key, "manifest.duplicate_key");
    }

    #[test]
    fn rejects_nested_duplicate_key() {
        let diagnostic = parse_strict(br#"{"canvas":{"width":1,"width":2}}"#).unwrap_err();
        assert_eq!(diagnostic.message_key, "manifest.duplicate_key");
    }

    #[test]
    fn size_limit_is_64_kib() {
        let mut at_limit = String::from("{\"title\":\"");
        while at_limit.len() < MAX_MANIFEST_BYTES - 2 {
            at_limit.push('a');
        }
        at_limit.push_str("\"}");
        assert_eq!(at_limit.len(), 65_536);
        assert!(parse_strict(at_limit.as_bytes()).is_ok());

        let mut over = at_limit.clone();
        over.push(' ');
        assert_eq!(over.len(), 65_537);
        let diagnostic = parse_strict(over.as_bytes()).unwrap_err();
        assert_eq!(diagnostic.code, Code::ResourceLimit);
        assert_eq!(diagnostic.message_key, "manifest.size");
    }

    #[test]
    fn rejects_invalid_utf8_and_syntax() {
        for input in [
            &b"{\"title\":\"\xff\"}"[..],
            b"{\"title\":",
            b"{} {}",
            b"\xef\xbb\xbf{}",
        ] {
            let diagnostic = parse_strict(input).unwrap_err();
            assert_eq!(diagnostic.code, Code::InvalidManifest);
            assert_eq!(diagnostic.message_key, "manifest.syntax");
        }
    }

    #[test]
    fn integer_valued_float_is_an_integer() {
        assert_eq!(Number::Float(1.0).as_integer(), Some(1));
        assert_eq!(Number::Float(1.5).as_integer(), None);
    }
}
