//! RedbDber - Logical table access
//! =================================
//!
//! Provides typed, lazy access to stored bytes through a `Storable` view.

use super::*;

/// Typed, lazy read access over a stored value's bytes.
pub struct StorableAccess<'a, S: Storable + ?Sized> {
    guard: ::redb::AccessGuard<'a, ValueBytes<S>>,
}

impl<'a, S: Storable + ?Sized> StorableAccess<'a, S> {
    pub fn new(guard: ::redb::AccessGuard<'a, ValueBytes<S>>) -> Self {
        Self { guard }
    }

    pub fn view(&self) -> Result<S::View<'_>, CodecErr> {
        S::view(self.guard.value())
    }

    #[track_caller]
    pub fn view_or_panic(&self) -> S::View<'_> {
        S::view_or_panic(self.guard.value())
    }

    pub fn to_owned(&self) -> Result<S::Owned, CodecErr> {
        S::to_owned(self.view()?)
    }

    #[track_caller]
    pub fn to_owned_or_panic(&self) -> S::Owned {
        S::to_owned_or_panic(self.view_or_panic())
    }
}
