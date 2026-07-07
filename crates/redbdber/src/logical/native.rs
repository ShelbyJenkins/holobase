use super::*;

// Native impls: the byte format *is* the type, no serializer involved. Only
// `u64` for now; the rest of the palette (`u8`..`i128`, `f32`/`f64`, `bool`,
// `char`, `()`, `str`/`String`, `[u8]`/`Vec<u8>`, `[u8; N]`) follows the same
// shape and gets hand-written as it is needed.

impl Storable for u64 {
    type Input = u64;
    type Owned = u64;
    // Scalars materialize on `view`: decoded and copied, not zero-copy.
    type View<'a> = u64;
    type Bytes<'a> = [u8; 8];

    fn fixed_width() -> Option<usize> {
        Some(8)
    }

    fn storage_segment() -> String {
        "u64".to_string()
    }

    fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecError> {
        Ok(value.to_le_bytes())
    }

    fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecError> {
        let array: [u8; 8] = bytes.try_into().map_err(|_| {
            CodecError::new(
                CodecPhase::View,
                format!("expected 8 bytes, got {}", bytes.len()),
            )
        })?;

        Ok(u64::from_le_bytes(array))
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecError> {
        Ok(view)
    }
}
