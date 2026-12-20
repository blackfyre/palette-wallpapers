//! Result envelope helpers.

use crate::error::{ArgError, Error};
use crate::wire::{Envelope, ErrorWire};

impl<T: zbus::Type> Envelope<T> {
    /// A success envelope.
    pub fn success(value: T) -> Self {
        Self {
            ok: vec![value],
            err: Vec::new(),
        }
    }

    /// An error envelope.
    #[must_use]
    pub fn failure(error: Error) -> Self {
        Self {
            ok: Vec::new(),
            err: vec![error.into()],
        }
    }

    /// From a typed result.
    pub fn from_result(result: Result<T, Error>) -> Self {
        match result {
            Ok(v) => Self::success(v),
            Err(e) => Self::failure(e),
        }
    }

    /// Decodes the envelope. Exactly one of success or error must be present; anything else
    /// is a contract violation (`Err(ArgError)` at `envelope`).
    ///
    /// # Errors
    /// [`ArgError`] for both-present, neither-present or more than one element.
    pub fn into_result(self) -> Result<Result<T, ErrorWire>, ArgError> {
        let mut ok = self.ok;
        let mut err = self.err;
        match (ok.len(), err.len()) {
            (1, 0) => Ok(Ok(ok.remove(0))),
            (0, 1) => Ok(Err(err.remove(0))),
            _ => Err(ArgError::at("envelope")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ErrorCode;
    use crate::ids::ReferenceId;

    fn err() -> ErrorWire {
        Error::new(
            ErrorCode::Busy,
            ReferenceId::parse("aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa").unwrap(),
        )
        .into()
    }

    #[test]
    fn exactly_one_part() {
        assert_eq!(Envelope::success(7u32).into_result(), Ok(Ok(7)));
        let e = Envelope::<u32> {
            ok: vec![],
            err: vec![err()],
        };
        assert!(matches!(e.into_result(), Ok(Err(_))));
        let both = Envelope {
            ok: vec![7u32],
            err: vec![err()],
        };
        assert!(both.into_result().is_err());
        let neither = Envelope::<u32> {
            ok: vec![],
            err: vec![],
        };
        assert!(neither.into_result().is_err());
        let two = Envelope::<u32> {
            ok: vec![1, 2],
            err: vec![],
        };
        assert!(two.into_result().is_err());
    }
}
