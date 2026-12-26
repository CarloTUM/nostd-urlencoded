//! serde: a struct, a map or a list of pairs into a form.

use serde::ser::{self, Impossible, Serialize};

use crate::{Encoder, Error};

/// Writes `value` as a form into `buf` and returns the written part.
///
/// `value` is a struct or a map, or a list of pairs such as
/// `[("q", "rust"), ("page", "2")]`. Values are strings, numbers, `bool`,
/// `char` and enums without data. A field that is `None` is left out.
///
/// ```
/// #[derive(serde::Serialize)]
/// struct Token<'a> {
///     grant_type: &'a str,
///     device_code: &'a str,
///     scope: Option<&'a str>,
/// }
///
/// let mut buf = [0u8; 96];
/// let token = Token { grant_type: "device_code", device_code: "a/b c", scope: None };
/// let body = nostd_urlencoded::to_slice(&token, &mut buf)?;
/// assert_eq!(body, "grant_type=device_code&device_code=a%2Fb+c");
/// # Ok::<(), nostd_urlencoded::Error>(())
/// ```
///
/// # Errors
///
/// [`Error::NoSpace`] if `buf` is too small, [`Error::InvalidType`] if `value`
/// is something a form cannot hold, [`Error::Custom`] if a `Serialize`
/// implementation fails.
pub fn to_slice<'b, T: Serialize + ?Sized>(value: &T, buf: &'b mut [u8]) -> Result<&'b str, Error> {
    let mut encoder = Encoder::counting(buf);
    value.serialize(Form(&mut encoder))?;
    encoder.fits()?;
    Ok(encoder.finish())
}

impl ser::Error for Error {
    fn custom<T: core::fmt::Display>(_msg: T) -> Self {
        Error::Custom
    }
}

/// Serializer methods for everything that has no place where it is.
macro_rules! unsupported {
    ($($method:ident($($arg:ty),*) -> $ok:ty;)*) => {$(
        fn $method(self $(, _: $arg)*) -> Result<$ok, Error> {
            Err(Error::InvalidType)
        }
    )*};
}

type Never = Impossible<(), Error>;

/// The whole form.
struct Form<'e, 'b>(&'e mut Encoder<'b>);

impl<'e, 'b> ser::Serializer for Form<'e, 'b> {
    type Ok = ();
    type Error = Error;
    type SerializeSeq = Self;
    type SerializeTuple = Self;
    type SerializeTupleStruct = Self;
    type SerializeTupleVariant = Never;
    type SerializeMap = Entries<'e, 'b>;
    type SerializeStruct = Entries<'e, 'b>;
    type SerializeStructVariant = Never;

    unsupported! {
        serialize_bool(bool) -> ();
        serialize_i8(i8) -> ();
        serialize_i16(i16) -> ();
        serialize_i32(i32) -> ();
        serialize_i64(i64) -> ();
        serialize_u8(u8) -> ();
        serialize_u16(u16) -> ();
        serialize_u32(u32) -> ();
        serialize_u64(u64) -> ();
        serialize_f32(f32) -> ();
        serialize_f64(f64) -> ();
        serialize_char(char) -> ();
        serialize_str(&str) -> ();
        serialize_bytes(&[u8]) -> ();
        serialize_unit_variant(&'static str, u32, &'static str) -> ();
        serialize_tuple_variant(&'static str, u32, &'static str, usize) -> Never;
        serialize_struct_variant(&'static str, u32, &'static str, usize) -> Never;
    }

    fn serialize_none(self) -> Result<(), Error> {
        Ok(())
    }

    fn collect_str<T: core::fmt::Display + ?Sized>(self, _value: &T) -> Result<(), Error> {
        Err(Error::InvalidType)
    }

    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<(), Error> {
        value.serialize(self)
    }

    fn serialize_unit(self) -> Result<(), Error> {
        Ok(())
    }

    fn serialize_unit_struct(self, _name: &'static str) -> Result<(), Error> {
        Ok(())
    }

    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        value: &T,
    ) -> Result<(), Error> {
        value.serialize(self)
    }

    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        _index: u32,
        _variant: &'static str,
        _value: &T,
    ) -> Result<(), Error> {
        Err(Error::InvalidType)
    }

    fn serialize_seq(self, _len: Option<usize>) -> Result<Self, Error> {
        Ok(self)
    }

    fn serialize_tuple(self, _len: usize) -> Result<Self, Error> {
        Ok(self)
    }

    fn serialize_tuple_struct(self, _name: &'static str, _len: usize) -> Result<Self, Error> {
        Ok(self)
    }

    fn serialize_map(self, _len: Option<usize>) -> Result<Entries<'e, 'b>, Error> {
        Ok(Entries {
            encoder: self.0,
            start: 0,
        })
    }

    fn serialize_struct(self, _name: &'static str, _len: usize) -> Result<Entries<'e, 'b>, Error> {
        self.serialize_map(None)
    }
}

impl ser::SerializeSeq for Form<'_, '_> {
    type Ok = ();
    type Error = Error;

    fn serialize_element<T: Serialize + ?Sized>(&mut self, pair: &T) -> Result<(), Error> {
        pair.serialize(Pair(&mut *self.0))
    }

    fn end(self) -> Result<(), Error> {
        Ok(())
    }
}

impl ser::SerializeTuple for Form<'_, '_> {
    type Ok = ();
    type Error = Error;

    fn serialize_element<T: Serialize + ?Sized>(&mut self, pair: &T) -> Result<(), Error> {
        pair.serialize(Pair(&mut *self.0))
    }

    fn end(self) -> Result<(), Error> {
        Ok(())
    }
}

impl ser::SerializeTupleStruct for Form<'_, '_> {
    type Ok = ();
    type Error = Error;

    fn serialize_field<T: Serialize + ?Sized>(&mut self, pair: &T) -> Result<(), Error> {
        pair.serialize(Pair(&mut *self.0))
    }

    fn end(self) -> Result<(), Error> {
        Ok(())
    }
}

/// The fields of a struct or the entries of a map.
struct Entries<'e, 'b> {
    encoder: &'e mut Encoder<'b>,
    /// Where the current pair starts, to drop it again if its value is `None`.
    start: usize,
}

impl Entries<'_, '_> {
    fn name<T: Serialize + ?Sized>(&mut self, name: &T) -> Result<(), Error> {
        self.start = self.encoder.len();
        self.encoder.separator()?;
        name.serialize(Part {
            encoder: &mut *self.encoder,
            undo: None,
        })?;
        self.encoder.push(b'=')
    }

    fn value<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Error> {
        value.serialize(Part {
            encoder: &mut *self.encoder,
            undo: Some(self.start),
        })?;
        self.encoder.fits()
    }
}

impl ser::SerializeMap for Entries<'_, '_> {
    type Ok = ();
    type Error = Error;

    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<(), Error> {
        self.name(key)
    }

    fn serialize_value<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Error> {
        self.value(value)
    }

    fn end(self) -> Result<(), Error> {
        Ok(())
    }
}

impl ser::SerializeStruct for Entries<'_, '_> {
    type Ok = ();
    type Error = Error;

    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        name: &'static str,
        value: &T,
    ) -> Result<(), Error> {
        self.name(name)?;
        self.value(value)
    }

    fn end(self) -> Result<(), Error> {
        Ok(())
    }
}

/// One element of a list of pairs: it has to be a tuple of two.
struct Pair<'e, 'b>(&'e mut Encoder<'b>);

impl<'e, 'b> ser::Serializer for Pair<'e, 'b> {
    type Ok = ();
    type Error = Error;
    type SerializeSeq = Never;
    type SerializeTuple = PairParts<'e, 'b>;
    type SerializeTupleStruct = Never;
    type SerializeTupleVariant = Never;
    type SerializeMap = Never;
    type SerializeStruct = Never;
    type SerializeStructVariant = Never;

    unsupported! {
        serialize_bool(bool) -> ();
        serialize_i8(i8) -> ();
        serialize_i16(i16) -> ();
        serialize_i32(i32) -> ();
        serialize_i64(i64) -> ();
        serialize_u8(u8) -> ();
        serialize_u16(u16) -> ();
        serialize_u32(u32) -> ();
        serialize_u64(u64) -> ();
        serialize_f32(f32) -> ();
        serialize_f64(f64) -> ();
        serialize_char(char) -> ();
        serialize_str(&str) -> ();
        serialize_bytes(&[u8]) -> ();
        serialize_none() -> ();
        serialize_unit() -> ();
        serialize_unit_struct(&'static str) -> ();
        serialize_unit_variant(&'static str, u32, &'static str) -> ();
        serialize_seq(Option<usize>) -> Never;
        serialize_tuple_struct(&'static str, usize) -> Never;
        serialize_tuple_variant(&'static str, u32, &'static str, usize) -> Never;
        serialize_map(Option<usize>) -> Never;
        serialize_struct(&'static str, usize) -> Never;
        serialize_struct_variant(&'static str, u32, &'static str, usize) -> Never;
    }

    fn serialize_some<T: Serialize + ?Sized>(self, _value: &T) -> Result<(), Error> {
        Err(Error::InvalidType)
    }

    fn collect_str<T: core::fmt::Display + ?Sized>(self, _value: &T) -> Result<(), Error> {
        Err(Error::InvalidType)
    }

    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        _value: &T,
    ) -> Result<(), Error> {
        Err(Error::InvalidType)
    }

    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        _index: u32,
        _variant: &'static str,
        _value: &T,
    ) -> Result<(), Error> {
        Err(Error::InvalidType)
    }

    fn serialize_tuple(self, len: usize) -> Result<PairParts<'e, 'b>, Error> {
        if len == 2 {
            Ok(PairParts {
                start: self.0.len(),
                encoder: self.0,
                written: 0,
            })
        } else {
            Err(Error::InvalidType)
        }
    }
}

/// The name and the value of a pair that is written as a tuple.
struct PairParts<'e, 'b> {
    encoder: &'e mut Encoder<'b>,
    start: usize,
    written: u8,
}

impl ser::SerializeTuple for PairParts<'_, '_> {
    type Ok = ();
    type Error = Error;

    fn serialize_element<T: Serialize + ?Sized>(&mut self, part: &T) -> Result<(), Error> {
        match self.written {
            0 => {
                self.encoder.separator()?;
                part.serialize(Part {
                    encoder: &mut *self.encoder,
                    undo: None,
                })?;
                self.encoder.push(b'=')?;
            }
            1 => {
                part.serialize(Part {
                    encoder: &mut *self.encoder,
                    undo: Some(self.start),
                })?;
                self.encoder.fits()?;
            }
            _ => return Err(Error::InvalidType),
        }
        self.written = self.written.saturating_add(1);
        Ok(())
    }

    fn end(self) -> Result<(), Error> {
        if self.written == 2 {
            Ok(())
        } else {
            Err(Error::InvalidType)
        }
    }
}

/// One name or value.
struct Part<'e, 'b> {
    encoder: &'e mut Encoder<'b>,
    /// For a value: where its pair starts. A value that is `None` takes the
    /// pair back out. A name cannot be `None`.
    undo: Option<usize>,
}

macro_rules! display {
    ($($method:ident($ty:ty);)*) => {$(
        fn $method(self, value: $ty) -> Result<(), Error> {
            self.encoder.push_display(value)
        }
    )*};
}

impl ser::Serializer for Part<'_, '_> {
    type Ok = ();
    type Error = Error;
    type SerializeSeq = Never;
    type SerializeTuple = Never;
    type SerializeTupleStruct = Never;
    type SerializeTupleVariant = Never;
    type SerializeMap = Never;
    type SerializeStruct = Never;
    type SerializeStructVariant = Never;

    display! {
        serialize_i8(i8);
        serialize_i16(i16);
        serialize_i32(i32);
        serialize_i64(i64);
        serialize_i128(i128);
        serialize_u8(u8);
        serialize_u16(u16);
        serialize_u32(u32);
        serialize_u64(u64);
        serialize_u128(u128);
        serialize_f32(f32);
        serialize_f64(f64);
    }

    unsupported! {
        serialize_unit() -> ();
        serialize_unit_struct(&'static str) -> ();
        serialize_seq(Option<usize>) -> Never;
        serialize_tuple(usize) -> Never;
        serialize_tuple_struct(&'static str, usize) -> Never;
        serialize_tuple_variant(&'static str, u32, &'static str, usize) -> Never;
        serialize_map(Option<usize>) -> Never;
        serialize_struct(&'static str, usize) -> Never;
        serialize_struct_variant(&'static str, u32, &'static str, usize) -> Never;
    }

    fn serialize_bool(self, value: bool) -> Result<(), Error> {
        self.encoder
            .push_encoded(if value { b"true" } else { b"false" })
    }

    fn serialize_char(self, value: char) -> Result<(), Error> {
        self.encoder
            .push_encoded(value.encode_utf8(&mut [0; 4]).as_bytes())
    }

    fn serialize_str(self, value: &str) -> Result<(), Error> {
        self.encoder.push_encoded(value.as_bytes())
    }

    fn serialize_bytes(self, value: &[u8]) -> Result<(), Error> {
        self.encoder.push_encoded(value)
    }

    fn collect_str<T: core::fmt::Display + ?Sized>(self, value: &T) -> Result<(), Error> {
        self.encoder.push_display(value)
    }

    fn serialize_none(self) -> Result<(), Error> {
        let start = self.undo.ok_or(Error::InvalidType)?;
        self.encoder.truncate(start);
        Ok(())
    }

    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<(), Error> {
        value.serialize(self)
    }

    fn serialize_unit_variant(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
    ) -> Result<(), Error> {
        self.encoder.push_encoded(variant.as_bytes())
    }

    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        value: &T,
    ) -> Result<(), Error> {
        value.serialize(self)
    }

    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        _index: u32,
        _variant: &'static str,
        _value: &T,
    ) -> Result<(), Error> {
        Err(Error::InvalidType)
    }
}
