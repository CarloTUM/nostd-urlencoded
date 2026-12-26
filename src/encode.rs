//! Encoding (WHATWG URL, the urlencoded serializer).

use core::fmt;
use core::iter::FusedIterator;

use crate::Error;

/// Bytes that are written as they are: ASCII letters, digits and `*-._`.
const fn is_unreserved(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'*' | b'-' | b'.' | b'_')
}

/// Upper-case hex digit of the low four bits.
const fn hex_digit(nibble: u8) -> u8 {
    match nibble & 0x0f {
        n @ 0..=9 => b'0'.wrapping_add(n),
        n => b'A'.wrapping_add(n).wrapping_sub(10),
    }
}

/// The first encoded byte of `b` and the two that follow it, if any.
const fn encode_byte(b: u8) -> (u8, Option<[u8; 2]>) {
    if is_unreserved(b) {
        (b, None)
    } else if b == b' ' {
        (b'+', None)
    } else {
        (b'%', Some([hex_digit(b.wrapping_shr(4)), hex_digit(b)]))
    }
}

/// Number of bytes that [`encode`] produces for `input`.
#[must_use]
pub fn encoded_len(input: &[u8]) -> usize {
    input.iter().fold(0usize, |len, &b| {
        len.saturating_add(if encode_byte(b).1.is_some() { 3 } else { 1 })
    })
}

/// Encodes one name or value.
///
/// Letters, digits and `*-._` stay, a space becomes `+`, and every other byte
/// becomes `%XX`. The result is an iterator over bytes that can also be
/// printed, which is all a query string in a URL needs:
///
/// ```
/// use nostd_urlencoded::encode;
///
/// let url = format!("/search?q={}", encode("crème brûlée".as_bytes()));
/// assert_eq!(url, "/search?q=cr%C3%A8me+br%C3%BBl%C3%A9e");
/// ```
#[must_use]
pub const fn encode(input: &[u8]) -> Encode<'_> {
    Encode {
        rest: input,
        queue: [0; 2],
        queued: 0,
    }
}

/// Iterator over the encoded bytes of a name or value, made by [`encode`].
#[derive(Debug, Clone)]
pub struct Encode<'a> {
    rest: &'a [u8],
    /// The two hex digits of an escape whose `%` has been returned.
    queue: [u8; 2],
    /// How many of them are still to come.
    queued: u8,
}

impl Iterator for Encode<'_> {
    type Item = u8;

    fn next(&mut self) -> Option<u8> {
        let [high, low] = self.queue;
        match self.queued {
            2 => {
                self.queued = 1;
                return Some(high);
            }
            1 => {
                self.queued = 0;
                return Some(low);
            }
            _ => {}
        }
        let (&b, rest) = self.rest.split_first()?;
        self.rest = rest;
        let (first, escape) = encode_byte(b);
        if let Some(digits) = escape {
            self.queue = digits;
            self.queued = 2;
        }
        Some(first)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let queued = usize::from(self.queued);
        let rest = self.rest.len();
        (
            rest.saturating_add(queued),
            rest.checked_mul(3).and_then(|n| n.checked_add(queued)),
        )
    }
}

impl FusedIterator for Encode<'_> {}

impl fmt::Display for Encode<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use fmt::Write;
        self.clone().try_for_each(|b| f.write_char(char::from(b)))
    }
}

/// Writes a form body or a query string into a byte slice.
///
/// ```
/// use nostd_urlencoded::Encoder;
///
/// let mut buf = [0u8; 64];
/// let mut form = Encoder::new(&mut buf);
/// form.pair("ssid", "My Wi-Fi")?.pair_display("channel", 6)?;
/// assert_eq!(form.as_str(), "ssid=My+Wi-Fi&channel=6");
/// # Ok::<(), nostd_urlencoded::Error>(())
/// ```
///
/// A pair that does not fit is not written at all: the call returns
/// [`Error::NoSpace`] and the encoder is as it was before.
#[derive(Debug)]
pub struct Encoder<'b> {
    buf: &'b mut [u8],
    len: usize,
    /// Count the bytes that do not fit instead of failing, see `counting`.
    counting: bool,
}

impl<'b> Encoder<'b> {
    /// Starts an empty form in `buf`.
    #[must_use]
    pub fn new(buf: &'b mut [u8]) -> Self {
        Encoder {
            buf,
            len: 0,
            counting: false,
        }
    }

    /// An encoder that keeps counting when `buf` is full.
    ///
    /// serde hands over a field's name before its value. If the value turns
    /// out to be `None`, the name is taken back out, so a name that does not
    /// fit is no error yet. [`fits`](Self::fits) tells afterwards.
    #[cfg(feature = "serde")]
    pub(crate) fn counting(buf: &'b mut [u8]) -> Self {
        Encoder {
            buf,
            len: 0,
            counting: true,
        }
    }

    /// Whether everything written so far had room.
    #[cfg(feature = "serde")]
    pub(crate) fn fits(&self) -> Result<(), Error> {
        if self.len <= self.buf.len() {
            Ok(())
        } else {
            Err(Error::NoSpace)
        }
    }

    /// Appends `name=value`.
    ///
    /// # Errors
    ///
    /// [`Error::NoSpace`] if the pair does not fit.
    pub fn pair(&mut self, name: &str, value: &str) -> Result<&mut Self, Error> {
        self.pair_bytes(name.as_bytes(), value.as_bytes())
    }

    /// Appends `name=value` for a name and a value that need not be UTF-8.
    ///
    /// # Errors
    ///
    /// [`Error::NoSpace`] if the pair does not fit.
    pub fn pair_bytes(&mut self, name: &[u8], value: &[u8]) -> Result<&mut Self, Error> {
        let start = self.len;
        let written = self
            .begin_pair(name)
            .and_then(|()| self.push_encoded(value));
        self.keep_or_undo(start, written)
    }

    /// Appends `name=value` for any value that can be printed, such as a
    /// number, without a buffer of its own.
    ///
    /// # Errors
    ///
    /// [`Error::NoSpace`] if the pair does not fit, [`Error::Custom`] if the
    /// value's `Display` fails.
    pub fn pair_display(
        &mut self,
        name: &str,
        value: impl fmt::Display,
    ) -> Result<&mut Self, Error> {
        let start = self.len;
        let written = self
            .begin_pair(name.as_bytes())
            .and_then(|()| self.push_display(value));
        self.keep_or_undo(start, written)
    }

    /// What has been written so far.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        self.buf.get(..self.len).unwrap_or_default()
    }

    /// What has been written so far. The encoder only writes ASCII.
    #[must_use]
    pub fn as_str(&self) -> &str {
        core::str::from_utf8(self.as_bytes()).unwrap_or_default()
    }

    /// Number of bytes written so far.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.len
    }

    /// Whether no pair has been written.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Ends the form and returns it for as long as the buffer lives.
    #[must_use]
    pub fn finish(self) -> &'b str {
        let Encoder { buf, len, .. } = self;
        core::str::from_utf8(buf.get(..len).unwrap_or_default()).unwrap_or_default()
    }

    /// Forgets everything written after the first `len` bytes.
    #[cfg(feature = "serde")]
    pub(crate) fn truncate(&mut self, len: usize) {
        self.len = self.len.min(len);
    }

    fn keep_or_undo(
        &mut self,
        start: usize,
        written: Result<(), Error>,
    ) -> Result<&mut Self, Error> {
        match written {
            Ok(()) => Ok(self),
            Err(error) => {
                self.len = start;
                Err(error)
            }
        }
    }

    pub(crate) fn push(&mut self, byte: u8) -> Result<(), Error> {
        match self.buf.get_mut(self.len) {
            Some(slot) => *slot = byte,
            None if self.counting => {}
            None => return Err(Error::NoSpace),
        }
        self.len = self.len.saturating_add(1);
        Ok(())
    }

    /// The separator, if a pair has been written before.
    pub(crate) fn separator(&mut self) -> Result<(), Error> {
        if self.len == 0 {
            Ok(())
        } else {
            self.push(b'&')
        }
    }

    pub(crate) fn push_encoded(&mut self, bytes: &[u8]) -> Result<(), Error> {
        encode(bytes).try_for_each(|b| self.push(b))
    }

    pub(crate) fn push_display(&mut self, value: impl fmt::Display) -> Result<(), Error> {
        self.push_fmt(format_args!("{value}"))
    }

    fn push_fmt(&mut self, args: fmt::Arguments<'_>) -> Result<(), Error> {
        let mut sink = Sink {
            encoder: self,
            full: false,
        };
        match fmt::Write::write_fmt(&mut sink, args) {
            Ok(()) => Ok(()),
            Err(fmt::Error) if sink.full => Err(Error::NoSpace),
            Err(fmt::Error) => Err(Error::Custom),
        }
    }

    fn begin_pair(&mut self, name: &[u8]) -> Result<(), Error> {
        self.separator()?;
        self.push_encoded(name)?;
        self.push(b'=')
    }
}

/// Encodes what `core::fmt` writes, and remembers why a write failed.
struct Sink<'e, 'b> {
    encoder: &'e mut Encoder<'b>,
    full: bool,
}

impl fmt::Write for Sink<'_, '_> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.encoder.push_encoded(s.as_bytes()).map_err(|_| {
            self.full = true;
            fmt::Error
        })
    }
}
