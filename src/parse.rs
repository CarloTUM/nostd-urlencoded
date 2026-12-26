//! Splitting a form into pairs (WHATWG URL, the urlencoded parser).

use core::iter::FusedIterator;

use crate::Encoded;

/// `s` up to the first `byte`, and what follows that byte. Without the byte:
/// all of `s`, and nothing.
pub(crate) fn split_at_byte(s: &[u8], byte: u8) -> (&[u8], &[u8]) {
    match s.iter().position(|&b| b == byte) {
        Some(at) => {
            let (head, tail) = s.split_at_checked(at).unwrap_or_default();
            (head, tail.get(1..).unwrap_or_default())
        }
        None => (s, &[]),
    }
}

/// The pairs of a form body or of a query string (without its `?`).
///
/// Pairs are separated by `&` and a pair is split at its first `=`. A pair
/// without `=` has an empty value, and empty pairs (`a=1&&b=2`) are skipped.
/// Names and values come back as [`Encoded`] slices of `input`.
///
/// ```
/// let mut pairs = nostd_urlencoded::parse(b"ssid=My+Wi-Fi&channel=6");
/// let (name, value) = pairs.next().unwrap();
/// assert!(name == "ssid" && value == "My Wi-Fi");
/// let (name, value) = pairs.next().unwrap();
/// assert!(name == "channel");
/// assert_eq!(value.as_str().unwrap().parse(), Ok(6u8));
/// assert!(pairs.next().is_none());
/// ```
#[must_use]
pub const fn parse(input: &[u8]) -> Pairs<'_> {
    Pairs { rest: input }
}

/// The value of the first pair called `name`, or `None` if there is none.
///
/// ```
/// let query = b"page=2&q=caf%C3%A9";
/// assert!(nostd_urlencoded::get(query, "q").unwrap() == "café");
/// assert!(nostd_urlencoded::get(query, "sort").is_none());
/// ```
pub fn get(input: &[u8], name: impl AsRef<[u8]>) -> Option<Encoded<'_>> {
    let name = name.as_ref();
    parse(input)
        .find(|(candidate, _)| candidate.eq_bytes(name))
        .map(|(_, value)| value)
}

/// Iterator over the pairs of a form, made by [`parse`].
#[derive(Debug, Clone)]
pub struct Pairs<'a> {
    rest: &'a [u8],
}

impl<'a> Iterator for Pairs<'a> {
    type Item = (Encoded<'a>, Encoded<'a>);

    fn next(&mut self) -> Option<Self::Item> {
        while !self.rest.is_empty() {
            let (pair, rest) = split_at_byte(self.rest, b'&');
            self.rest = rest;
            if !pair.is_empty() {
                let (name, value) = split_at_byte(pair, b'=');
                return Some((Encoded::new(name), Encoded::new(value)));
            }
        }
        None
    }
}

impl FusedIterator for Pairs<'_> {}
