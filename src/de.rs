//! serde: a form into a struct, a map or a list of pairs.

use core::str::from_utf8;

use serde::de::value::{BorrowedStrDeserializer, StrDeserializer};
use serde::de::{self, DeserializeSeed, Visitor};
use serde::forward_to_deserialize_any;

use crate::parse::Pairs;
use crate::{decode_in_place, parse, Encoded, Error};

/// Reads a form into `T`, decoding the input where it is.
///
/// Because decoding never makes a value longer, `T` can borrow every string
/// from `input`, and no other memory is needed:
///
/// ```
/// #[derive(serde::Deserialize)]
/// struct Wifi<'a> {
///     ssid: &'a str,
///     password: &'a str,
///     channel: Option<u8>,
/// }
///
/// let mut body = *b"ssid=My+Wi-Fi&password=p%40ss";
/// let wifi: Wifi<'_> = nostd_urlencoded::from_bytes_mut(&mut body)?;
/// assert_eq!((wifi.ssid, wifi.password, wifi.channel), ("My Wi-Fi", "p@ss", None));
/// # Ok::<(), nostd_urlencoded::Error>(())
/// ```
///
/// `T` is a struct or a map, or a list of pairs such as `[(&str, &str); 2]`.
/// Values are strings, numbers, `bool`, `char`, enums without data, and
/// `Option`s and newtypes of those. A field that occurs twice is an error, and
/// so is a value that is not UTF-8 when it is read as a string.
///
/// Afterwards `input` holds the decoded pieces and is of no further use.
///
/// # Errors
///
/// Any [`Error`] except `NoSpace`.
pub fn from_bytes_mut<'de, T: de::Deserialize<'de>>(input: &'de mut [u8]) -> Result<T, Error> {
    T::deserialize(Form {
        input: Input::InPlace(input),
        scratch: &mut [],
    })
}

/// Reads a form into `T` from input that must not change.
///
/// A name or value that contains `+` or `%XX` is decoded into `scratch`, one at
/// a time, so `scratch` has to hold the longest of them. Such a value cannot be
/// borrowed: it fits a `heapless::String` or a number, but not a `&str`. Names
/// and values without escapes are borrowed from `input`, and the values of
/// names that `T` does not know are never decoded.
///
/// ```
/// #[derive(serde::Deserialize)]
/// struct Query<'a> {
///     page: u32,
///     sort: &'a str,
/// }
///
/// let q: Query<'_> = nostd_urlencoded::from_bytes(b"sort=name&page=3", &mut [])?;
/// assert_eq!((q.page, q.sort), (3, "name"));
/// # Ok::<(), nostd_urlencoded::Error>(())
/// ```
///
/// # Errors
///
/// Any [`Error`]. `NoSpace` means that `scratch` is too small.
pub fn from_bytes<'de, T: de::Deserialize<'de>>(
    input: &'de [u8],
    scratch: &mut [u8],
) -> Result<T, Error> {
    T::deserialize(Form {
        input: Input::Shared(parse(input)),
        scratch,
    })
}

/// [`from_bytes`] for a `str`, such as the query of a request path.
///
/// # Errors
///
/// Any [`Error`]. `NoSpace` means that `scratch` is too small.
pub fn from_str<'de, T: de::Deserialize<'de>>(
    input: &'de str,
    scratch: &mut [u8],
) -> Result<T, Error> {
    from_bytes(input.as_bytes(), scratch)
}

impl de::Error for Error {
    fn custom<T: core::fmt::Display>(_msg: T) -> Self {
        Error::Custom
    }

    fn invalid_type(_unexpected: de::Unexpected<'_>, _expected: &dyn de::Expected) -> Self {
        Error::InvalidType
    }

    fn invalid_value(_unexpected: de::Unexpected<'_>, _expected: &dyn de::Expected) -> Self {
        Error::InvalidValue
    }

    fn invalid_length(_len: usize, _expected: &dyn de::Expected) -> Self {
        Error::InvalidValue
    }

    fn unknown_variant(_variant: &str, _expected: &'static [&'static str]) -> Self {
        Error::UnknownVariant
    }

    fn unknown_field(_field: &str, _expected: &'static [&'static str]) -> Self {
        Error::UnknownField
    }

    fn missing_field(field: &'static str) -> Self {
        Error::MissingField(field)
    }

    fn duplicate_field(field: &'static str) -> Self {
        Error::DuplicateField(field)
    }
}

/// [`crate::parse::split_at_byte`] for a slice that will be decoded in place.
fn split_at_byte_mut(s: &mut [u8], byte: u8) -> (&mut [u8], &mut [u8]) {
    match s.iter().position(|&b| b == byte) {
        Some(at) => {
            let (head, tail) = s.split_at_mut_checked(at).unwrap_or_default();
            (head, tail.get_mut(1..).unwrap_or_default())
        }
        None => (s, &mut []),
    }
}

/// A name or value that has not been looked at yet.
enum Raw<'de> {
    /// Already decoded in place.
    Decoded(&'de [u8]),
    /// Still as it stands in the input.
    Encoded(Encoded<'de>),
}

/// Where the pairs come from.
enum Input<'de> {
    InPlace(&'de mut [u8]),
    Shared(Pairs<'de>),
}

impl<'de> Input<'de> {
    fn next(&mut self) -> Option<(Raw<'de>, Raw<'de>)> {
        match self {
            Input::Shared(pairs) => pairs
                .next()
                .map(|(name, value)| (Raw::Encoded(name), Raw::Encoded(value))),
            Input::InPlace(rest) => {
                while !rest.is_empty() {
                    let (pair, tail) = split_at_byte_mut(core::mem::take(rest), b'&');
                    *rest = tail;
                    if !pair.is_empty() {
                        let (name, value) = split_at_byte_mut(pair, b'=');
                        return Some((
                            Raw::Decoded(decode_in_place(name)),
                            Raw::Decoded(decode_in_place(value)),
                        ));
                    }
                }
                None
            }
        }
    }
}

/// The whole form: the deserializer that [`from_bytes`] starts with, and its
/// list of pairs.
struct Form<'de, 's> {
    input: Input<'de>,
    scratch: &'s mut [u8],
}

impl<'de> de::Deserializer<'de> for Form<'de, '_> {
    type Error = Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.deserialize_map(visitor)
    }

    fn deserialize_map<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        visitor.visit_map(Map {
            form: self,
            value: None,
        })
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        self.deserialize_map(visitor)
    }

    fn deserialize_seq<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        visitor.visit_seq(self)
    }

    fn deserialize_tuple<V: Visitor<'de>>(
        self,
        _len: usize,
        visitor: V,
    ) -> Result<V::Value, Error> {
        visitor.visit_seq(self)
    }

    fn deserialize_tuple_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _len: usize,
        visitor: V,
    ) -> Result<V::Value, Error> {
        visitor.visit_seq(self)
    }

    fn deserialize_unit<V: Visitor<'de>>(mut self, visitor: V) -> Result<V::Value, Error> {
        match self.input.next() {
            None => visitor.visit_unit(),
            Some(_) => Err(Error::InvalidType),
        }
    }

    fn deserialize_unit_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value, Error> {
        self.deserialize_unit(visitor)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value, Error> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        visitor.visit_unit()
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
        bytes byte_buf option enum identifier
    }
}

/// The form as a list of `(name, value)` pairs.
impl<'de> de::SeqAccess<'de> for Form<'de, '_> {
    type Error = Error;

    fn next_element_seed<T: DeserializeSeed<'de>>(
        &mut self,
        seed: T,
    ) -> Result<Option<T::Value>, Error> {
        let Some((name, value)) = self.input.next() else {
            return Ok(None);
        };
        let pair = Pair {
            name: Some(name),
            value: Some(value),
            scratch: &mut *self.scratch,
        };
        seed.deserialize(pair).map(Some)
    }
}

/// The form as a map from names to values.
struct Map<'de, 's> {
    form: Form<'de, 's>,
    /// The value of the pair whose name was handed out last.
    value: Option<Raw<'de>>,
}

impl<'de> de::MapAccess<'de> for Map<'de, '_> {
    type Error = Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> Result<Option<K::Value>, Error> {
        let Some((name, value)) = self.form.input.next() else {
            return Ok(None);
        };
        self.value = Some(value);
        let name = Part {
            raw: name,
            scratch: &mut *self.form.scratch,
        };
        seed.deserialize(name).map(Some)
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value, Error> {
        // serde asks for a value only after a name.
        let raw = self.value.take().ok_or(Error::Custom)?;
        seed.deserialize(Part {
            raw,
            scratch: &mut *self.form.scratch,
        })
    }
}

/// A pair fits a tuple of two and nothing else.
fn two_parts(len: usize) -> Result<(), Error> {
    if len == 2 {
        Ok(())
    } else {
        Err(Error::InvalidType)
    }
}

/// One pair as a tuple of two.
struct Pair<'de, 't> {
    name: Option<Raw<'de>>,
    value: Option<Raw<'de>>,
    scratch: &'t mut [u8],
}

impl<'de> de::Deserializer<'de> for Pair<'de, '_> {
    type Error = Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        visitor.visit_seq(self)
    }

    fn deserialize_tuple<V: Visitor<'de>>(self, len: usize, visitor: V) -> Result<V::Value, Error> {
        two_parts(len)?;
        visitor.visit_seq(self)
    }

    fn deserialize_tuple_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        len: usize,
        visitor: V,
    ) -> Result<V::Value, Error> {
        self.deserialize_tuple(len, visitor)
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
        bytes byte_buf option unit unit_struct newtype_struct seq map struct
        enum identifier ignored_any
    }
}

impl<'de> de::SeqAccess<'de> for Pair<'de, '_> {
    type Error = Error;

    fn next_element_seed<T: DeserializeSeed<'de>>(
        &mut self,
        seed: T,
    ) -> Result<Option<T::Value>, Error> {
        let Some(raw) = self.name.take().or_else(|| self.value.take()) else {
            return Ok(None);
        };
        seed.deserialize(Part {
            raw,
            scratch: &mut *self.scratch,
        })
        .map(Some)
    }
}

/// Decoded bytes that live as long as the input, or only in the scratch buffer.
enum Bytes<'de, 't> {
    Borrowed(&'de [u8]),
    Transient(&'t [u8]),
}

/// The same for bytes that are UTF-8.
enum Text<'de, 't> {
    Borrowed(&'de str),
    Transient(&'t str),
}

/// One name or value.
struct Part<'de, 't> {
    raw: Raw<'de>,
    scratch: &'t mut [u8],
}

impl<'de, 't> Part<'de, 't> {
    fn bytes(self) -> Result<Bytes<'de, 't>, Error> {
        match self.raw {
            Raw::Decoded(bytes) => Ok(Bytes::Borrowed(bytes)),
            Raw::Encoded(encoded) if encoded.is_plain() => Ok(Bytes::Borrowed(encoded.raw())),
            Raw::Encoded(encoded) => encoded
                .decode_into(self.scratch)
                .map(Bytes::Transient)
                .ok_or(Error::NoSpace),
        }
    }

    fn text(self) -> Result<Text<'de, 't>, Error> {
        match self.bytes()? {
            Bytes::Borrowed(bytes) => from_utf8(bytes).map(Text::Borrowed),
            Bytes::Transient(bytes) => from_utf8(bytes).map(Text::Transient),
        }
        .map_err(|_| Error::Utf8)
    }

    fn parsed<T: core::str::FromStr>(self) -> Result<T, Error> {
        match self.text()? {
            Text::Borrowed(text) | Text::Transient(text) => text.parse(),
        }
        .map_err(|_| Error::InvalidValue)
    }
}

macro_rules! parsed {
    ($($method:ident => $visit:ident,)*) => {$(
        fn $method<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
            visitor.$visit(self.parsed()?)
        }
    )*};
}

impl<'de> de::Deserializer<'de> for Part<'de, '_> {
    type Error = Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        match self.text()? {
            Text::Borrowed(text) => visitor.visit_borrowed_str(text),
            Text::Transient(text) => visitor.visit_str(text),
        }
    }

    parsed! {
        deserialize_bool => visit_bool,
        deserialize_i8 => visit_i8,
        deserialize_i16 => visit_i16,
        deserialize_i32 => visit_i32,
        deserialize_i64 => visit_i64,
        deserialize_i128 => visit_i128,
        deserialize_u8 => visit_u8,
        deserialize_u16 => visit_u16,
        deserialize_u32 => visit_u32,
        deserialize_u64 => visit_u64,
        deserialize_u128 => visit_u128,
        deserialize_f32 => visit_f32,
        deserialize_f64 => visit_f64,
    }

    fn deserialize_bytes<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        match self.bytes()? {
            Bytes::Borrowed(bytes) => visitor.visit_borrowed_bytes(bytes),
            Bytes::Transient(bytes) => visitor.visit_bytes(bytes),
        }
    }

    fn deserialize_byte_buf<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.deserialize_bytes(visitor)
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        visitor.visit_some(self)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value, Error> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        match self.text()? {
            Text::Borrowed(text) => visitor.visit_enum(BorrowedStrDeserializer::new(text)),
            Text::Transient(text) => visitor.visit_enum(StrDeserializer::new(text)),
        }
    }

    /// A struct field. A name that is not UTF-8 is handed over as bytes, so it
    /// counts as an unknown field and not as an error.
    fn deserialize_identifier<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        match self.bytes()? {
            Bytes::Borrowed(bytes) => match from_utf8(bytes) {
                Ok(text) => visitor.visit_borrowed_str(text),
                Err(_) => visitor.visit_borrowed_bytes(bytes),
            },
            Bytes::Transient(bytes) => match from_utf8(bytes) {
                Ok(text) => visitor.visit_str(text),
                Err(_) => visitor.visit_bytes(bytes),
            },
        }
    }

    /// The value of a field that the struct does not have: not decoded at all.
    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        visitor.visit_unit()
    }

    forward_to_deserialize_any! {
        char str string unit unit_struct seq tuple tuple_struct map struct
    }
}
