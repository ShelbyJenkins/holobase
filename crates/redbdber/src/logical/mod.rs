pub mod admission;
pub mod native;
pub mod orderable;
pub mod storable;
pub mod table;

use core::marker::PhantomData;
use storable::*;

/// Which leg of the round-trip a serialization error occurred on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodecPhase {
    Bytes,
    View,
    ToOwned,
}

impl core::fmt::Display for CodecPhase {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            CodecPhase::Bytes => "bytes",
            CodecPhase::View => "view",
            CodecPhase::ToOwned => "to_owned",
        })
    }
}

/// A (de)serialization failure for a stored value.
#[derive(Debug, thiserror::Error)]
#[error("storable codec failed during {phase}: {message}")]
pub struct CodecError {
    pub phase: CodecPhase,
    pub message: String,
}

impl CodecError {
    /// Public (was `pub(super)`): `Storable` impls are authored downstream
    /// now, and they need to construct their own errors.
    pub fn new(phase: CodecPhase, message: String) -> Self {
        Self { phase, message }
    }
}
