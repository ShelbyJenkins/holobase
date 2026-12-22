//! Holotype - Native unit logical type
//! ========================================
//!
//! Implements storage and ordering for the single unit value.
//!
//! Zero bytes, and every unit compares equal to every other. That is identity
//! rather than collapse: there is one value, so equality separating it from
//! nothing else loses nothing. A table keyed by unit holds one row because
//! there is one key, which makes it a usable singleton column rather than a
//! degenerate one, and is why this is [`Ordered`] while a record with no
//! compared field is not.
//!
//! Being zero-width, unit cannot be a `Vec` element: no byte length could
//! record how many are there. Fixed-arity containers know their count from
//! their type, so `[(); 4]` and `((), ())` are fine.

use super::*;

impl Sealed for () {}

impl Storable for () {
    const SCHEMA: &'static Schema = &Schema::Leaf("unit");
    type Input = ();
    type Owned = ();
    type View<'a> = ();
    type Bytes<'a> = &'a [u8];

    fn as_input(&self) -> &Self::Input {
        self
    }

    fn fixed_width() -> Option<usize> {
        Some(0)
    }

    fn bytes(_: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr> {
        Ok(&[])
    }

    fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecErr> {
        if bytes.is_empty() {
            Ok(())
        } else {
            Err(CodecErr::new(
                CodecPhase::View,
                format!("expected 0 bytes, got {}", bytes.len()),
            ))
        }
    }

    fn to_owned(_: Self::View<'_>) -> Result<Self::Owned, CodecErr> {
        Ok(())
    }
}

unsafe impl RkyvAdmitted for () {
    const STRUCTURE_CHECK: () = ();
}

// Unit compares `Equal` for every representation, but it has one logical value,
// so equality is still identity. A table keyed by unit holds one entry because
// there is one key to hold, not because distinct keys collapsed.
impl Orderable for () {
    const ORDER_CHECK: () = ();

    fn cmp_view(_left: &Self::View<'_>, _right: &Self::View<'_>) -> core::cmp::Ordering {
        core::cmp::Ordering::Equal
    }

    fn cmp_archived(
        _left: &::rkyv::Archived<Self>,
        _right: &::rkyv::Archived<Self>,
    ) -> core::cmp::Ordering {
        core::cmp::Ordering::Equal
    }
}

const _: () = assert_storable::<()>();
