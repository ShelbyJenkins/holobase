//! Holobase - Native container frame
//! ==================================
//!
//! Lays out a container's root encoding as its elements' own root encodings,
//! and reads them back one at a time.
//!
//! One rule decides the layout: an element carries a length prefix when its
//! type is variable-width, and none when it is fixed-width. Both ends know the
//! element type statically, so the rule needs nothing stored to describe it.
//! A container of fixed-width elements is therefore pure concatenation, its
//! element count is its byte length divided by the element width, and a
//! fixed-arity container of them has a fixed width of its own.
//!
//! This is what keeps rkyv off the container root path. A framed container is
//! read by walking byte ranges with checked slicing and handing each range to
//! the element's own codec, so comparison touches only the elements it reaches
//! before the order is decided, and malformed bytes panic rather than surface
//! as unchecked archived access.
//!
//! Elements remain rkyv-archived when a container is a *field* rather than a
//! column: the frame is the root encoding only. That is why every container
//! keeps both comparators, and why the two must agree.

use super::*;
use std::borrow::Cow;

/// Fixed-width elements have no prefix. Other lengths take one, three or five bytes.
pub fn prefix<T: Storable>(len: usize, buf: &mut [u8; 5]) -> Result<&[u8], CodecErr> {
    if let Some(width) = T::FIXED_WIDTH {
        assert_eq!(len, width, "an element must have its type's width");
        Ok(&[])
    } else if len < 254 {
        buf[0] = len as u8;
        Ok(&buf[..1])
    } else if let Ok(len) = u16::try_from(len) {
        buf[0] = 254;
        buf[1..3].copy_from_slice(&len.to_le_bytes());
        Ok(&buf[..3])
    } else {
        let len = u32::try_from(len).map_err(|_| CodecErr)?;
        buf[0] = 255;
        buf[1..].copy_from_slice(&len.to_le_bytes());
        Ok(buf)
    }
}

/// Reads a length, returning it with the bytes it consumed.
fn read_length(bytes: &[u8]) -> (usize, usize) {
    match *bytes {
        [length @ 0..=253, ..] => (length as usize, 1),
        [254, a, b, ..] => (u16::from_le_bytes([a, b]) as usize, 3),
        [255, a, b, c, d, ..] => (u32::from_le_bytes([a, b, c, d]) as usize, 5),
        _ => Damaged::panic("a length is cut off"),
    }
}

/// Appends one element's root encoding, prefixed when its type needs it.
pub(super) fn push<T: Storable>(value: &T::Input, output: &mut Vec<u8>) -> Result<(), CodecErr> {
    let bytes = T::input_bytes(value)?;
    let bytes = bytes.as_ref();

    output.extend_from_slice(prefix::<T>(bytes.len(), &mut [0; 5])?);
    output.extend_from_slice(bytes);
    Ok(())
}

/// A frame being read, one element at a time.
pub(super) struct Frame<'a> {
    remaining: &'a [u8],
}

impl<'a> Frame<'a> {
    pub(super) fn new(bytes: &'a [u8]) -> Self {
        Self { remaining: bytes }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.remaining.is_empty()
    }

    /// Takes the next element's bytes without decoding them.
    pub(super) fn take<T: Storable>(&mut self) -> &'a [u8] {
        let (offset, width) = match T::FIXED_WIDTH {
            Some(width) => (0, width),
            None => {
                let (width, consumed) = read_length(self.remaining);
                (consumed, width)
            }
        };

        let end = offset + width;
        let element = self
            .remaining
            .get(offset..end)
            .unwrap_or_else(|| Damaged::panic("an element is cut off"));

        self.remaining = &self.remaining[end..];
        element
    }

    /// Rejects trailing bytes no element claimed.
    pub(super) fn finish(self) {
        if !self.is_empty() {
            Damaged::panic("bytes follow the last element");
        }
    }
}

pub fn encode_slice<T: Storable>(values: &[T]) -> Result<Cow<'_, [u8]>, CodecErr> {
    if let Some(as_bytes) = T::BYTE_SLICE {
        return Ok(Cow::Borrowed(as_bytes(values)));
    }

    let mut output = Vec::with_capacity(T::FIXED_WIDTH.unwrap_or(2) * values.len());
    for element in values {
        push::<T>(element.as_input(), &mut output)?;
    }
    Ok(Cow::Owned(output))
}

/// Compares the next element of each frame through the element's own order.
///
/// The element is decoded only when it is reached, so a comparison that is
/// already decided never looks at what follows it.
pub(super) fn cmp_next<T: Orderable>(
    left: &mut Frame<'_>,
    right: &mut Frame<'_>,
) -> core::cmp::Ordering {
    T::cmp_key(left.take::<T>(), right.take::<T>())
}

/// Rejects an element type that occupies no bytes.
///
/// A variable-length sequence records its length in the layout itself, as a
/// byte count divided by the element width, so a zero-width element leaves the
/// count unrecoverable: every length encodes to the same empty frame. Storing a
/// count instead would put a prefix on every sequence, including the byte
/// sequences whose whole value is that their encoding is exactly their content.
/// Fixed-arity containers know their count without it, so `[(); 4]` and
/// `((), ())` stay legal; only `Vec<()>` is refused.
pub(super) const fn assert_nonzero_width<T: Storable>() {
    assert!(
        !matches!(T::FIXED_WIDTH, Some(0)),
        "a sequence cannot record its length in zero-width elements"
    );
}

/// Counts a homogeneous frame's elements without decoding any of them. Panics if
/// the last one is cut off.
pub(super) fn sequence_len<T: Storable>(bytes: &[u8]) -> usize {
    const { assert_nonzero_width::<T>() };

    if let Some(width) = T::FIXED_WIDTH {
        if !bytes.len().is_multiple_of(width) {
            Damaged::panic("an element is cut off");
        }

        return bytes.len() / width;
    }

    let mut frame = Frame::new(bytes);
    let mut count = 0;
    while !frame.is_empty() {
        frame.take::<T>();
        count += 1;
    }

    count
}

#[cfg(test)]
mod tests {
    //! The frame's own layout has no public surface: a caller sees `Storable`
    //! and never the byte ranges underneath. What is checked here is that
    //! layout.

    use super::*;
    use std::panic::catch_unwind;

    fn roundtrip<T: Storable<Owned = T> + PartialEq + core::fmt::Debug>(value: T) {
        let bytes = T::bytes(value.as_input()).unwrap();
        assert_eq!(T::to_owned(T::view(bytes.as_ref())), value);

        if let Some(width) = T::FIXED_WIDTH {
            assert_eq!(
                bytes.as_ref().len(),
                width,
                "a type reporting a fixed width must encode to exactly that width",
            );
        }
    }

    #[test]
    fn containers_roundtrip_through_their_frame() {
        roundtrip([1u8, 2, 3, 4]);
        roundtrip([1u64, 2]);
        roundtrip([(), ()]);
        roundtrip(Some(7u64));
        roundtrip(None::<u64>);
        roundtrip(Ok::<u32, u8>(9));
        roundtrip(Err::<u32, u8>(3));
        roundtrip((1u64, 2u32));
        roundtrip(vec![1u32, 2, 3]);
        roundtrip(Vec::<u32>::new());
        roundtrip(vec!["a".to_owned(), "bb".to_owned()]);
        roundtrip([253, 254, 65_535, 65_536].map(|length| "a".repeat(length)));
        roundtrip((1u64, "x".to_owned()));
        roundtrip(vec![(1u64, "x".to_owned())]);
        roundtrip(Some(vec![1u8, 2]));
    }

    #[test]
    fn fixed_width_containers_report_their_width() {
        assert_eq!(<[u8; 32]>::FIXED_WIDTH, Some(32));
        assert_eq!(<[u64; 4]>::FIXED_WIDTH, Some(32));
        assert_eq!(<Option<u64>>::FIXED_WIDTH, Some(9));
        assert_eq!(<(u32, u64)>::FIXED_WIDTH, Some(12));

        assert_eq!(<Vec<u8>>::FIXED_WIDTH, None);
        assert_eq!(<(u64, String)>::FIXED_WIDTH, None);
        assert_eq!(<Vec<[u8; 4]>>::FIXED_WIDTH, None);
    }

    /// A sequence of fixed-width elements is its elements and nothing else.
    #[test]
    fn byte_sequences_encode_to_exactly_their_bytes() {
        let value = [9u8, 8, 7, 0, 255];
        let array = <[u8; 5]>::input_bytes(&value).unwrap();
        let vector = Vec::<u8>::input_bytes(&value).unwrap();
        assert!(core::ptr::eq(array.as_ref(), value.as_slice()));
        assert!(core::ptr::eq(vector.as_ref(), value.as_slice()));
        assert_eq!(<Vec<u8> as Storable>::bytes(&value).unwrap(), value);
        assert!(<Vec<u8> as Storable>::bytes(&[]).unwrap().is_empty());

        let words = vec![1u32, 2];
        assert_eq!(
            <Vec<u32> as Storable>::bytes(&words).unwrap(),
            [1u32.to_le_bytes(), 2u32.to_le_bytes()].concat(),
        );
    }

    #[test]
    fn malformed_frames_are_rejected_rather_than_read() {
        fn is_rejected<T: Storable>(bytes: &[u8]) -> bool {
            catch_unwind(|| T::view(bytes)).is_err()
        }

        assert!(is_rejected::<Vec<u32>>(&[0, 0, 0]));
        assert!(is_rejected::<[u8; 4]>(&[0, 0, 0]));
        assert!(is_rejected::<[u8; 4]>(&[0, 0, 0, 0, 0]));
        assert!(is_rejected::<Option<u64>>(&[]));
        assert!(is_rejected::<Option<u64>>(&[1]));
        assert!(is_rejected::<Option<u64>>(&[0, 123, 0, 0, 0, 0, 0, 0, 0]));
        assert!(is_rejected::<Option<u64>>(&[2, 0, 0, 0, 0, 0, 0, 0, 0]));
        assert!(is_rejected::<Option<String>>(&[0, b'a']));
        assert!(is_rejected::<Vec<String>>(&[9, b'a']));
        assert!(is_rejected::<u16>(&[1, 0, 0]));
        assert!(is_rejected::<core::num::NonZeroU16>(&[1, 0, 0]));
    }

    #[test]
    fn a_comparison_checks_only_what_it_reads() {
        let one = &[1];
        assert!(
            catch_unwind(|| bool::cmp_key_part(&StoredPart::root(&[2]), &StoredPart::root(one)))
                .is_err()
        );
        assert!(
            catch_unwind(|| core::num::NonZeroU8::cmp_key_part(
                &StoredPart::root(one),
                &StoredPart::root(&[0])
            ))
            .is_err()
        );

        // These keys end after their text, without a number.
        let compare = |left, right| catch_unwind(|| <(String, u64)>::cmp_key(left, right));
        assert!(compare(&[1, b'a'], &[1, b'b']).unwrap().is_lt());
        assert!(compare(&[1, b'a'], &[1, b'a']).is_err());
    }
}
