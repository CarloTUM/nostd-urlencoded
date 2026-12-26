use core::fmt;

/// Every failure the crate can report.
///
/// Parsing itself cannot fail: every byte string is a valid form. Errors come
/// from buffers that are too small, from asking for a `str` that is not UTF-8,
/// and from serde.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Error {
    /// The output or scratch buffer is too small.
    NoSpace,
    /// A decoded name or value is not valid UTF-8 where a `str` is needed.
    Utf8,
    /// serde: a value is not the number, `bool` or `char` that the field asks for.
    InvalidValue,
    /// serde: the type has no place in a form, such as a nested struct or a
    /// list inside a value.
    InvalidType,
    /// serde: the form has no pair for this field.
    MissingField(&'static str),
    /// serde: the form has more than one pair for this field.
    DuplicateField(&'static str),
    /// serde: a name that the struct does not have, and the struct denies those.
    UnknownField,
    /// serde: a value that is none of the enum's variants.
    UnknownVariant,
    /// A `Display`, `Serialize` or `Deserialize` implementation failed for a
    /// reason of its own. The message is dropped, as there is no heap to keep it.
    Custom,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Error::NoSpace => "buffer too small",
            Error::Utf8 => "decoded bytes are not UTF-8",
            Error::InvalidValue => "value does not parse as the field's type",
            Error::InvalidType => "type cannot be represented in a form",
            Error::MissingField(name) => return write!(f, "missing field `{name}`"),
            Error::DuplicateField(name) => return write!(f, "duplicate field `{name}`"),
            Error::UnknownField => "unknown field",
            Error::UnknownVariant => "unknown enum variant",
            Error::Custom => "error from a Display or serde implementation",
        };
        f.write_str(text)
    }
}

impl core::error::Error for Error {}
