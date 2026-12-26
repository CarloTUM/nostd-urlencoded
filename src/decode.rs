//! Decoding of one name or value: `+` is a space and `%XX` is a byte
//! (WHATWG URL, "percent-decode" and the urlencoded parser).

use core::iter::FusedIterator;

use crate::Error;

/// Value of an ASCII hex digit.
const fn hex(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b.wrapping_sub(b'0')),
        b'a'..=b'f' => Some(b.wrapping_sub(b'a').wrapping_add(10)),
        b'A'..=b'F' => Some(b.wrapping_sub(b'A').wrapping_add(10)),
        _ => None,
    }
}

/// The decoded byte at the start of `s` and the number of input bytes it took
/// (1 or 3). A `%` that is not followed by two hex digits stands for itself.
const fn step(s: &[u8]) -> Option<(u8, usize)> {
    match s {
        [] => None,
        [b'+', ..] => Some((b' ', 1)),
        [b'%', high, low, ..] => match (hex(*high), hex(*low)) {
            (Some(high), Some(low)) => Some((high.wrapping_mul(16) | low, 3)),
            _ => Some((b'%', 1)),
        },
        [b, ..] => Some((*b, 1)),
    }
}

/// Decodes one name or value where it is and returns the decoded part of `buf`.
///
/// Decoding never makes a name or value longer, so no second buffer is needed.
/// What is left behind the returned slice has no meaning. Do not call this on a
/// whole form: `&` and `=` are ordinary bytes here.
///
/// ```
/// let mut value = *b"Caf%C3%A9+au+lait";
/// assert_eq!(nostd_urlencoded::decode_in_place(&mut value), "Café au lait".as_bytes());
/// ```
pub fn decode_in_place(buf: &mut [u8]) -> &mut [u8] {
    let (mut read, mut write) = (0usize, 0usize);
    while let Some((byte, used)) = step(buf.get(read..).unwrap_or_default()) {
        if let Some(slot) = buf.get_mut(write) {
            *slot = byte;
        }
        read = read.saturating_add(used);
        write = write.saturating_add(1);
    }
    buf.get_mut(..write).unwrap_or_default()
}

/// One name or value as it stands in the input, not decoded yet.
///
/// Nothing is copied until you ask for it. Compare it with `==`, walk the
/// decoded bytes with [`bytes`](Self::bytes), or copy them out with
/// [`decode_into`](Self::decode_into).
#[derive(Debug, Clone, Copy)]
pub struct Encoded<'a>(&'a [u8]);

impl<'a> Encoded<'a> {
    /// Wraps a name or value that is still encoded.
    #[must_use]
    pub const fn new(raw: &'a [u8]) -> Self {
        Encoded(raw)
    }

    /// The bytes as they stand in the input.
    #[must_use]
    pub const fn raw(&self) -> &'a [u8] {
        self.0
    }

    /// The decoded bytes, one at a time.
    #[must_use]
    pub const fn bytes(&self) -> Decode<'a> {
        Decode { rest: self.0 }
    }

    /// Number of bytes after decoding. Never more than `raw().len()`.
    #[must_use]
    pub fn decoded_len(&self) -> usize {
        self.bytes().count()
    }

    /// Whether decoding changes nothing, so that [`raw`](Self::raw) already is
    /// the decoded value.
    #[must_use]
    pub fn is_plain(&self) -> bool {
        self.eq_bytes(self.0)
    }

    /// The value as a `str` without copying. `None` if it needs decoding or is
    /// not UTF-8.
    ///
    /// Numbers and identifiers are plain in practice, so
    /// `value.as_str()?.parse::<u16>()` costs no buffer.
    #[must_use]
    pub fn as_str(&self) -> Option<&'a str> {
        if self.is_plain() {
            core::str::from_utf8(self.0).ok()
        } else {
            None
        }
    }

    /// Decodes into `out` and returns the written part. `None` if it does not
    /// fit; `out` may then be partly overwritten.
    pub fn decode_into<'o>(&self, out: &'o mut [u8]) -> Option<&'o [u8]> {
        let mut len = 0usize;
        let mut slots = out.iter_mut();
        for byte in self.bytes() {
            *slots.next()? = byte;
            len = len.saturating_add(1);
        }
        out.get(..len)
    }

    /// Decodes into `out` and returns the result as a `str`.
    ///
    /// # Errors
    ///
    /// [`Error::NoSpace`] if `out` is too small, [`Error::Utf8`] if the decoded
    /// bytes are not UTF-8.
    pub fn decode_str<'o>(&self, out: &'o mut [u8]) -> Result<&'o str, Error> {
        let bytes = self.decode_into(out).ok_or(Error::NoSpace)?;
        core::str::from_utf8(bytes).map_err(|_| Error::Utf8)
    }

    /// Whether the decoded bytes equal `other`. Needs no buffer.
    #[must_use]
    pub fn eq_bytes(&self, other: &[u8]) -> bool {
        self.bytes().eq(other.iter().copied())
    }
}

impl PartialEq<[u8]> for Encoded<'_> {
    fn eq(&self, other: &[u8]) -> bool {
        self.eq_bytes(other)
    }
}

impl PartialEq<&[u8]> for Encoded<'_> {
    fn eq(&self, other: &&[u8]) -> bool {
        self.eq_bytes(other)
    }
}

impl PartialEq<str> for Encoded<'_> {
    fn eq(&self, other: &str) -> bool {
        self.eq_bytes(other.as_bytes())
    }
}

impl PartialEq<&str> for Encoded<'_> {
    fn eq(&self, other: &&str) -> bool {
        self.eq_bytes(other.as_bytes())
    }
}

/// Iterator over the decoded bytes of an [`Encoded`] name or value.
#[derive(Debug, Clone)]
pub struct Decode<'a> {
    rest: &'a [u8],
}

impl Iterator for Decode<'_> {
    type Item = u8;

    fn next(&mut self) -> Option<u8> {
        let (byte, used) = step(self.rest)?;
        self.rest = self.rest.get(used..).unwrap_or_default();
        Some(byte)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        // Every decoded byte takes one to three input bytes.
        (self.rest.len().div_ceil(3), Some(self.rest.len()))
    }
}

impl FusedIterator for Decode<'_> {}
