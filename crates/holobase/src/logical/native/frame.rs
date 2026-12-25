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
//! before the order is decided, and malformed bytes surface as a codec error
//! rather than as unchecked archived access.
//!
//! Elements remain rkyv-archived when a container is a *field* rather than a
//! column: the frame is the root encoding only. That is why every container
//! keeps both comparators, and why the two must agree.

use super::*;

/// Writes a length that is read back by [`read_length`].
///
/// Short lengths cost one byte, which is the common case for the element
/// counts and small payloads a frame is made of.
fn write_length(value: usize, output: &mut Vec<u8>) {
    if value < 254 {
        output.push(value as u8);
    } else if value <= u16::MAX as usize {
        output.push(254);
        output.extend_from_slice(&(value as u16).to_le_bytes());
    } else {
        output.push(255);
        output.extend_from_slice(&(value as u32).to_le_bytes());
    }
}

/// Reads a length, returning it with the bytes it consumed.
fn read_length(bytes: &[u8]) -> Result<(usize, usize), CodecErr> {
    let malformed = || CodecErr::new(CodecPhase::View, "frame length is truncated".to_owned());

    match *bytes.first().ok_or_else(malformed)? {
        marker @ 0..=253 => Ok((marker as usize, 1)),
        254 => {
            let field = bytes.get(1..3).ok_or_else(malformed)?;
            Ok((u16::from_le_bytes(field.try_into().unwrap()) as usize, 3))
        }
        _ => {
            let field = bytes.get(1..5).ok_or_else(malformed)?;
            Ok((u32::from_le_bytes(field.try_into().unwrap()) as usize, 5))
        }
    }
}

/// Appends one element's root encoding, prefixed when its type needs it.
pub(super) fn push<T: Storable>(value: &T::Input, output: &mut Vec<u8>) -> Result<(), CodecErr> {
    let bytes = T::bytes(value)?;
    let bytes = bytes.as_ref();

    match T::fixed_width() {
        Some(width) if bytes.len() != width => {
            return Err(CodecErr::new(
                CodecPhase::Bytes,
                format!(
                    "element encoded {} bytes against its fixed width {width}",
                    bytes.len(),
                ),
            ));
        }
        Some(_) => {}
        None => write_length(bytes.len(), output),
    }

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
    pub(super) fn take<T: Storable>(&mut self) -> Result<&'a [u8], CodecErr> {
        let (offset, width) = match T::fixed_width() {
            Some(width) => (0, width),
            None => {
                let (width, consumed) = read_length(self.remaining)?;
                (consumed, width)
            }
        };

        let end = offset + width;
        let element = self.remaining.get(offset..end).ok_or_else(|| {
            CodecErr::new(
                CodecPhase::View,
                format!(
                    "frame element of {width} bytes runs past its {} remaining",
                    self.remaining.len().saturating_sub(offset),
                ),
            )
        })?;

        self.remaining = &self.remaining[end..];
        Ok(element)
    }

    /// Rejects trailing bytes no element claimed.
    pub(super) fn finish(self) -> Result<(), CodecErr> {
        if self.remaining.is_empty() {
            Ok(())
        } else {
            Err(CodecErr::new(
                CodecPhase::View,
                format!(
                    "frame has {} unclaimed trailing bytes",
                    self.remaining.len()
                ),
            ))
        }
    }
}

/// Compares the next element of each frame through the element's own order.
///
/// The element is decoded only when it is reached, so a comparison that is
/// already decided never looks at what follows it.
pub(super) fn cmp_next<T: Orderable>(
    left: &mut Frame<'_>,
    right: &mut Frame<'_>,
) -> core::cmp::Ordering {
    let left = T::view_or_raise(left.take::<T>().unwrap_or_else(|error| panic!("{error}")));
    let right = T::view_or_raise(right.take::<T>().unwrap_or_else(|error| panic!("{error}")));

    T::cmp_view(&left, &right)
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
pub(super) fn reject_zero_width<T: Storable>(phase: CodecPhase) -> Result<(), CodecErr> {
    if T::fixed_width() == Some(0) {
        return Err(CodecErr::new(
            phase,
            "a sequence cannot record its length in zero-width elements".to_owned(),
        ));
    }

    Ok(())
}

/// Checks that a frame holds exactly the elements a homogeneous container
/// claims, without decoding any of them.
pub(super) fn validate_sequence<T: Storable>(bytes: &[u8]) -> Result<(), CodecErr> {
    reject_zero_width::<T>(CodecPhase::View)?;

    let mut frame = Frame::new(bytes);
    while !frame.is_empty() {
        frame.take::<T>()?;
    }

    Ok(())
}

/// Counts a homogeneous frame's elements.
pub(super) fn sequence_len<T: Storable>(bytes: &[u8]) -> Result<usize, CodecErr> {
    reject_zero_width::<T>(CodecPhase::View)?;

    if let Some(width) = T::fixed_width() {
        if bytes.len() % width != 0 {
            return Err(CodecErr::new(
                CodecPhase::View,
                format!(
                    "sequence of {} bytes is not a whole number of {width}-byte elements",
                    bytes.len(),
                ),
            ));
        }

        return Ok(bytes.len() / width);
    }

    let mut frame = Frame::new(bytes);
    let mut count = 0;
    while !frame.is_empty() {
        frame.take::<T>()?;
        count += 1;
    }

    Ok(count)
}

#[cfg(test)]
mod tests {
    //! The frame's own layout has no public surface: a caller sees `Storable`
    //! and never the byte ranges underneath. What is checked here is that
    //! layout, and the invariant no type system holds up for us — that a
    //! container ordered as a column through its frame and ordered as a field
    //! through its archived form produce the same answer.

    use super::*;
    use ::rkyv::rancor::Error;

    type Serializer<'a> = ::rkyv::api::high::HighSerializer<
        ::rkyv::util::AlignedVec,
        ::rkyv::ser::allocator::ArenaHandle<'a>,
        Error,
    >;

    fn roundtrip<T: Storable<Owned = T> + PartialEq + core::fmt::Debug>(value: T) {
        let bytes = T::bytes(value.as_input()).unwrap();
        let view = T::view(bytes.as_ref()).unwrap();
        assert_eq!(T::to_owned(view).unwrap(), value);

        if let Some(width) = T::fixed_width() {
            assert_eq!(
                bytes.as_ref().len(),
                width,
                "a type reporting a fixed width must encode to exactly that width",
            );
        }
    }

    fn agree<T>(left: T, right: T, expected: core::cmp::Ordering)
    where
        T: Orderable + for<'a> ::rkyv::Serialize<Serializer<'a>>,
    {
        let left_frame = T::bytes(left.as_input()).unwrap();
        let right_frame = T::bytes(right.as_input()).unwrap();
        let from_frame = T::cmp_view(
            &T::view(left_frame.as_ref()).unwrap(),
            &T::view(right_frame.as_ref()).unwrap(),
        );
        assert_eq!(from_frame, expected, "frame comparator");

        let left_archived = ::rkyv::to_bytes::<Error>(&left).unwrap();
        let right_archived = ::rkyv::to_bytes::<Error>(&right).unwrap();
        let from_archived = T::cmp_archived(
            ::rkyv::access::<::rkyv::Archived<T>, Error>(&left_archived).unwrap(),
            ::rkyv::access::<::rkyv::Archived<T>, Error>(&right_archived).unwrap(),
        );
        assert_eq!(from_archived, expected, "archived comparator");
    }

    #[test]
    fn containers_roundtrip_through_their_frame() {
        roundtrip([1u8, 2, 3, 4]);
        roundtrip([1u64, 2]);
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
        assert_eq!(<[u8; 32]>::fixed_width(), Some(32));
        assert_eq!(<[u64; 4]>::fixed_width(), Some(32));
        assert_eq!(<Option<u64>>::fixed_width(), Some(9));
        assert_eq!(<(u32, u64)>::fixed_width(), Some(12));

        assert_eq!(<Vec<u8>>::fixed_width(), None);
        assert_eq!(<(u64, String)>::fixed_width(), None);
        assert_eq!(<Vec<[u8; 4]>>::fixed_width(), None);
    }

    /// A sequence of fixed-width elements is its elements and nothing else.
    #[test]
    fn byte_sequences_encode_to_exactly_their_bytes() {
        let value = vec![9u8, 8, 7, 0, 255];
        assert_eq!(<Vec<u8> as Storable>::bytes(&value).unwrap(), value);
        assert!(<Vec<u8> as Storable>::bytes(&[]).unwrap().is_empty());

        let words = vec![1u32, 2];
        assert_eq!(
            <Vec<u32> as Storable>::bytes(&words).unwrap(),
            [1u32.to_le_bytes(), 2u32.to_le_bytes()].concat(),
        );
    }

    /// Every length of a zero-width sequence encodes to the same empty frame,
    /// so the length could not be read back. Both directions refuse it, while
    /// a fixed arity keeps its count in the type and stays legal.
    #[test]
    fn zero_width_sequences_are_refused() {
        assert!(<Vec<()> as Storable>::bytes(&[(), ()]).is_err());
        assert!(<Vec<()> as Storable>::view(&[]).is_err());

        roundtrip([(), ()]);
    }

    #[test]
    fn malformed_frames_are_rejected_rather_than_read() {
        assert!(<Vec<u32> as Storable>::view(&[0, 0, 0]).is_err());
        assert!(<[u8; 4] as Storable>::view(&[0, 0, 0]).is_err());
        assert!(<[u8; 4] as Storable>::view(&[0, 0, 0, 0, 0]).is_err());
        assert!(<Option<u64> as Storable>::view(&[]).is_err());
        assert!(<Option<u64> as Storable>::view(&[2, 0, 0, 0, 0, 0, 0, 0, 0]).is_err());
        assert!(<Vec<String> as Storable>::view(&[9, b'a']).is_err());
    }

    #[test]
    fn both_comparators_agree() {
        use core::cmp::Ordering::{Equal, Greater, Less};

        agree(vec![1u32, 2], vec![1u32, 3], Less);
        agree(vec![1u32, 2], vec![1u32, 2], Equal);
        agree(vec![1u32, 2], vec![1u32], Greater);
        agree(Vec::<u32>::new(), vec![0u32], Less);
        agree(vec!["a".to_owned()], vec!["b".to_owned()], Less);
        agree(vec!["a".to_owned()], vec!["ab".to_owned()], Less);
        agree(vec![9u8, 1], vec![9u8, 2], Less);
        agree([1u8, 2], [1u8, 3], Less);
        agree([2u64, 0], [1u64, 9], Greater);
        agree(Some(1u64), Some(2u64), Less);
        agree(None::<u64>, Some(0u64), Less);
        agree(None::<u64>, None::<u64>, Equal);
        agree(Ok::<u32, u32>(5), Err::<u32, u32>(0), Less);
        agree(Err::<u32, u32>(1), Err::<u32, u32>(2), Less);
        agree((1u64, 5u32), (1u64, 6u32), Less);
        agree((1u64, "b".to_owned()), (1u64, "a".to_owned()), Greater);
        agree(Box::new(1u32), Box::new(2u32), Less);
        agree(vec![Some(1u64)], vec![Some(2u64)], Less);
        agree(vec![vec![1u8]], vec![vec![1u8, 0]], Less);
    }
}
