//! serde: hand-written cases, and differential tests against `serde_urlencoded`.
#![cfg(feature = "serde")]

use std::collections::BTreeMap;
use std::fmt;

use nostd_urlencoded::{from_bytes, from_bytes_mut, from_str, to_slice, Error};
use proptest::prelude::*;
use serde::de::{self, IgnoredAny, MapAccess, Visitor};
use serde::ser::{SerializeTuple, Serializer};
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Mode {
    Ap,
    Sta,
}

#[derive(Debug, PartialEq, Deserialize)]
struct Wifi<'a> {
    ssid: &'a str,
    password: &'a str,
    channel: Option<u8>,
    mode: Mode,
    hidden: bool,
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
struct One<T> {
    v: T,
}

/// The field `v` of a form, read in place.
fn one<'de, T: Deserialize<'de>>(input: &'de mut [u8]) -> Result<T, Error> {
    from_bytes_mut::<One<T>>(input).map(|one| one.v)
}

/// The same from input that stays as it is, with 16 bytes of scratch.
fn one_shared<'de, T: Deserialize<'de>>(input: &'de [u8]) -> Result<T, Error> {
    from_bytes::<One<T>>(input, &mut [0u8; 16]).map(|one| one.v)
}

/// Both ways, for types that borrow nothing.
fn both<T: de::DeserializeOwned + PartialEq + fmt::Debug>(input: &str) -> Result<T, Error> {
    let in_place = one::<T>(&mut input.as_bytes().to_vec());
    assert_eq!(
        one_shared::<T>(input.as_bytes()),
        in_place,
        "input {input:?}"
    );
    in_place
}

#[test]
fn in_place_borrows_from_the_input() {
    let mut body = *b"ssid=My+Wi-Fi&password=p%40ss%26word&mode=sta&hidden=true&extra=1";
    let range = body.as_ptr_range();
    let wifi: Wifi<'_> = from_bytes_mut(&mut body).unwrap();
    let expected = Wifi {
        ssid: "My Wi-Fi",
        password: "p@ss&word",
        channel: None,
        mode: Mode::Sta,
        hidden: true,
    };
    assert_eq!(wifi, expected);
    assert!(range.contains(&wifi.ssid.as_ptr()) && range.contains(&wifi.password.as_ptr()));
}

#[derive(Debug, PartialEq, Deserialize)]
struct Owned {
    ssid: heapless::String<16>,
    password: heapless::String<16>,
    channel: u8,
}

#[test]
fn shared_input_decodes_into_scratch() {
    let body = b"ssid=My+Wi-Fi&password=p%40ss&channel=11&%6Eote=never+decoded+as+nobody+asks";
    let owned: Owned = from_bytes(body, &mut [0u8; 8]).unwrap();
    assert_eq!(owned.ssid.as_str(), "My Wi-Fi");
    assert_eq!(owned.password.as_str(), "p@ss");
    assert_eq!(owned.channel, 11);
    // "My Wi-Fi" has eight bytes.
    assert_eq!(
        from_bytes::<Owned>(body, &mut [0u8; 7]),
        Err(Error::NoSpace)
    );
    // An escaped name needs room as well, even one that the struct does not have.
    assert_eq!(
        from_bytes::<Owned>(b"%6Eote=1&ssid=a&password=b&channel=1", &mut [0u8; 3]),
        Err(Error::NoSpace)
    );
}

#[test]
fn shared_input_lends_what_needs_no_decoding() {
    #[derive(Debug, Deserialize)]
    struct Query<'a> {
        page: u32,
        sort: &'a str,
    }
    let query = "sort=name&page=3";
    let read: Query<'_> = from_str(query, &mut []).unwrap();
    assert_eq!((read.page, read.sort), (3, "name"));
    assert!(query
        .as_bytes()
        .as_ptr_range()
        .contains(&read.sort.as_ptr()));
    // A value with an escape cannot be lent.
    let escaped = from_str::<Query<'_>>("sort=by+name&page=3", &mut [0u8; 16]);
    assert_eq!(escaped.unwrap_err(), Error::InvalidType);
}

#[test]
fn numbers_bools_and_chars() {
    #[derive(Debug, PartialEq, Deserialize)]
    struct Numbers {
        a: u8,
        b: u16,
        c: u32,
        d: u64,
        e: u128,
        f: i8,
        g: i16,
        h: i32,
        i: i64,
        j: i128,
        k: f32,
        l: f64,
        m: char,
        n: bool,
    }
    let input = "a=255&b=65535&c=4294967295&d=18446744073709551615\
                 &e=340282366920938463463374607431768211455&f=-128&g=-32768&h=-2147483648\
                 &i=-9223372036854775808&j=-170141183460469231731687303715884105728\
                 &k=0.5&l=-1e3&m=%C3%A9&n=false";
    let expected = Numbers {
        a: u8::MAX,
        b: u16::MAX,
        c: u32::MAX,
        d: u64::MAX,
        e: u128::MAX,
        f: i8::MIN,
        g: i16::MIN,
        h: i32::MIN,
        i: i64::MIN,
        j: i128::MIN,
        k: 0.5,
        l: -1000.0,
        m: 'é',
        n: false,
    };
    assert_eq!(from_bytes_mut(&mut input.as_bytes().to_vec()), Ok(expected));

    assert_eq!(both::<u8>("v=256"), Err(Error::InvalidValue));
    assert_eq!(both::<u8>("v=-1"), Err(Error::InvalidValue));
    assert_eq!(both::<u8>("v="), Err(Error::InvalidValue));
    // `+` is a space. A sign has to be escaped.
    assert_eq!(both::<u8>("v=+7"), Err(Error::InvalidValue));
    assert_eq!(both::<u8>("v=%2B7"), Ok(7));
    assert_eq!(both::<u8>("v=%37"), Ok(7));
    assert_eq!(both::<i16>("v=1.5"), Err(Error::InvalidValue));
    assert_eq!(both::<f64>("v=x"), Err(Error::InvalidValue));
    assert_eq!(both::<bool>("v=true"), Ok(true));
    assert_eq!(both::<bool>("v=on"), Err(Error::InvalidValue));
    assert_eq!(both::<char>("v=%E2%9C%93"), Ok('✓'));
    assert_eq!(both::<char>("v=ab"), Err(Error::InvalidValue));
    assert_eq!(both::<char>("v="), Err(Error::InvalidValue));
}

#[test]
fn options_and_newtypes() {
    #[derive(Debug, PartialEq, Deserialize)]
    struct Channel(u8);

    assert_eq!(both::<Option<u8>>("v=7"), Ok(Some(7)));
    assert_eq!(both::<Option<u8>>("x=7"), Ok(None));
    assert_eq!(both::<Option<u8>>(""), Ok(None));
    // An empty value is a value, as in `serde_urlencoded`.
    assert_eq!(both::<Option<u8>>("v="), Err(Error::InvalidValue));
    assert_eq!(both::<Option<String>>("v="), Ok(Some(String::new())));
    assert_eq!(both::<Option<Channel>>("v=11"), Ok(Some(Channel(11))));
    assert_eq!(both::<Channel>("v=1%31"), Ok(Channel(11)));
}

#[test]
fn enums() {
    #[derive(Debug, PartialEq, Deserialize)]
    enum WithData {
        Level(u8),
    }

    assert_eq!(both::<Mode>("v=ap"), Ok(Mode::Ap));
    assert_eq!(both::<Mode>("v=st%61"), Ok(Mode::Sta));
    assert_eq!(both::<Mode>("v=AP"), Err(Error::UnknownVariant));
    assert_eq!(both::<Mode>("v=%FF"), Err(Error::Utf8));
    assert_eq!(both::<WithData>("v=Level"), Err(Error::InvalidType));
}

#[test]
fn struct_errors() {
    #[derive(Debug, PartialEq, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Strict {
        v: u8,
    }

    let read = |input: &str| from_bytes_mut::<Wifi<'_>>(&mut input.as_bytes().to_vec()).map(drop);
    assert_eq!(read("password=x"), Err(Error::MissingField("ssid")));
    assert_eq!(
        read("ssid=a&password=b&mode=ap"),
        Err(Error::MissingField("hidden"))
    );
    assert_eq!(read("ssid=a&ssid=b"), Err(Error::DuplicateField("ssid")));
    assert_eq!(read("ssid=a&password=b&mode=ap&hidden=true"), Ok(()));
    assert_eq!(
        read("ssid=%FF&password=b&mode=ap&hidden=true"),
        Err(Error::Utf8)
    );

    assert_eq!(
        from_bytes_mut::<Strict>(&mut b"v=1&w=2".to_vec()),
        Err(Error::UnknownField)
    );
    assert_eq!(from_bytes::<Strict>(b"v=1", &mut []), Ok(Strict { v: 1 }));

    // A value that is too long for its field.
    assert_eq!(both::<heapless::String<2>>("v=ab").unwrap().as_str(), "ab");
    assert!(both::<heapless::String<2>>("v=abc").is_err());
    // A string that is not UTF-8, decoded in place or into scratch.
    assert_eq!(both::<String>("v=%FF"), Err(Error::Utf8));
    assert_eq!(both::<String>("v=%C3"), Err(Error::Utf8));
}

#[test]
fn names_that_are_not_utf8_are_unknown_fields() {
    #[derive(Debug, PartialEq, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Strict {
        v: u8,
    }

    // An escaped name is still that name.
    assert_eq!(one::<u8>(&mut b"%76=3".to_vec()), Ok(3));
    assert_eq!(one_shared::<u8>(b"%76=3"), Ok(3));
    // Escaped, and as a raw byte.
    for input in [&b"%FF=1&v=2"[..], &b"\xFF=1&v=2"[..]] {
        assert_eq!(one::<u8>(&mut input.to_vec()), Ok(2));
        assert_eq!(one_shared::<u8>(input), Ok(2));
        assert_eq!(
            from_bytes_mut::<Strict>(&mut input.to_vec()),
            Err(Error::UnknownField)
        );
        assert_eq!(
            from_bytes::<Strict>(input, &mut [0u8; 4]),
            Err(Error::UnknownField)
        );
    }
}

#[test]
fn values_nobody_asks_for_are_not_decoded() {
    // Not UTF-8, and longer than the scratch buffer: fine, as `x` is no field.
    let input = b"x=%FF+and+a+lot+more+than+sixteen+bytes&v=1";
    assert_eq!(one::<u8>(&mut input.to_vec()), Ok(1));
    assert_eq!(one_shared::<u8>(input), Ok(1));
    assert!(from_bytes_mut::<IgnoredAny>(&mut input.to_vec()).is_ok());
    assert!(from_bytes::<One<IgnoredAny>>(b"v=%FF", &mut []).is_ok());
}

/// Bytes, read through `deserialize_byte_buf`.
#[derive(Debug, PartialEq)]
struct Blob(Vec<u8>);

impl<'de> Deserialize<'de> for Blob {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct BlobVisitor;
        impl Visitor<'_> for BlobVisitor {
            type Value = Blob;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("bytes")
            }
            fn visit_bytes<E: de::Error>(self, bytes: &[u8]) -> Result<Blob, E> {
                Ok(Blob(bytes.to_vec()))
            }
        }
        deserializer.deserialize_byte_buf(BlobVisitor)
    }
}

#[test]
fn bytes_need_not_be_utf8() {
    let mut input = *b"v=%FF%00+a";
    assert_eq!(one::<&[u8]>(&mut input), Ok(&[0xFF, 0, b' ', b'a'][..]));
    assert_eq!(one_shared::<&[u8]>(b"v=\xFFa"), Ok(&[0xFF, b'a'][..]));
    assert_eq!(one_shared::<&[u8]>(b"v=%FFa"), Err(Error::InvalidType));
    assert_eq!(both::<Blob>("v=%FF+a"), Ok(Blob(vec![0xFF, b' ', b'a'])));
    assert_eq!(both::<Blob>("v=plain"), Ok(Blob(b"plain".to_vec())));
}

#[test]
fn lists_of_pairs() {
    #[derive(Debug, PartialEq, Deserialize)]
    struct Two<'a>(#[serde(borrow)] (&'a str, &'a str), (&'a str, u8));
    #[derive(Debug, PartialEq, Deserialize)]
    struct Kv(String, u8);

    let mut input = *b"a+b=1&c=%32";
    assert_eq!(from_bytes_mut(&mut input), Ok([("a b", "1"), ("c", "2")]));
    let mut input = *b"a+b=1&c=%32";
    assert_eq!(from_bytes_mut(&mut input), Ok(Two(("a b", "1"), ("c", 2))));
    let mut input = *b"a+b=1&c=%32";
    let list: heapless::Vec<(&str, u8), 4> = from_bytes_mut(&mut input).unwrap();
    assert_eq!(list.as_slice(), [("a b", 1), ("c", 2)]);
    let list: heapless::Vec<(heapless::String<4>, u8), 4> =
        from_bytes(b"a+b=1&c=%32", &mut [0u8; 3]).unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].0.as_str(), "a b");
    // More pairs than the list has room for.
    assert!(from_bytes::<heapless::Vec<(&str, u8), 1>>(b"a=1&b=2", &mut []).is_err());

    let read = |input: &str| input.as_bytes().to_vec();
    assert_eq!(
        from_bytes_mut::<Vec<Kv>>(&mut read("a=1&b=2")),
        Ok(vec![Kv("a".into(), 1), Kv("b".into(), 2)])
    );
    assert_eq!(
        from_bytes_mut::<Vec<[String; 2]>>(&mut read("a=1")),
        Ok(vec![["a".to_string(), "1".to_string()]])
    );
    assert_eq!(
        from_bytes_mut::<Vec<Vec<String>>>(&mut read("a=1&b")),
        Ok(vec![
            vec!["a".to_string(), "1".to_string()],
            vec!["b".to_string(), String::new()]
        ])
    );
    // A pair is two things: not one, not three, and not a string.
    assert_eq!(
        from_bytes_mut::<Vec<(String,)>>(&mut read("a=1")),
        Err(Error::InvalidType)
    );
    assert_eq!(
        from_bytes_mut::<Vec<(String, String, String)>>(&mut read("a=1")),
        Err(Error::InvalidType)
    );
    assert_eq!(
        from_bytes_mut::<Vec<String>>(&mut read("a=1")),
        Err(Error::InvalidType)
    );
    assert_eq!(
        from_bytes_mut::<Vec<(String, u8)>>(&mut read("a=x")),
        Err(Error::InvalidValue)
    );
}

#[test]
fn maps_units_and_wrappers() {
    #[derive(Debug, PartialEq, Deserialize)]
    struct Nothing;
    #[derive(Debug, PartialEq, Deserialize)]
    struct Wrapper<'a>(#[serde(borrow)] Wifi<'a>);

    let read = |input: &str| input.as_bytes().to_vec();
    let map: BTreeMap<String, u8> = from_bytes_mut(&mut read("b=2&a+=1")).unwrap();
    assert_eq!(
        map,
        BTreeMap::from([("a ".to_string(), 1), ("b".to_string(), 2)])
    );
    let map: heapless::LinearMap<&str, u8, 4> = from_str("b=2&a=1", &mut []).unwrap();
    assert_eq!(
        (map.get("a"), map.get("b"), map.len()),
        (Some(&1), Some(&2), 2)
    );
    // A map's names are strings, so here a name has to be UTF-8.
    assert_eq!(
        from_bytes_mut::<BTreeMap<String, u8>>(&mut read("%FF=1")),
        Err(Error::Utf8)
    );

    assert_eq!(from_bytes_mut::<()>(&mut read("")), Ok(()));
    assert_eq!(from_bytes_mut::<()>(&mut read("&&")), Ok(()));
    assert_eq!(
        from_bytes_mut::<()>(&mut read("a=1")),
        Err(Error::InvalidType)
    );
    assert_eq!(from_bytes::<Nothing>(b"", &mut []), Ok(Nothing));
    assert_eq!(
        from_bytes::<Nothing>(b"a", &mut []),
        Err(Error::InvalidType)
    );

    let mut input = read("ssid=a&password=b&mode=ap&hidden=false&channel=1");
    let Wrapper(wifi) = from_bytes_mut(&mut input).unwrap();
    assert_eq!(
        (wifi.ssid, wifi.channel, wifi.mode),
        ("a", Some(1), Mode::Ap)
    );
}

#[test]
fn types_a_form_cannot_hold() {
    #[derive(Debug, PartialEq, Deserialize)]
    struct Inner {
        x: u8,
    }

    assert_eq!(
        from_bytes_mut::<u8>(&mut b"a=1".to_vec()),
        Err(Error::InvalidType)
    );
    assert_eq!(
        from_bytes::<String>(b"a=1", &mut []),
        Err(Error::InvalidType)
    );
    assert_eq!(
        from_bytes::<Option<u8>>(b"a=1", &mut []),
        Err(Error::InvalidType)
    );
    assert_eq!(from_bytes::<Mode>(b"ap", &mut []), Err(Error::InvalidType));
    assert_eq!(both::<[u8; 2]>("v=ab"), Err(Error::InvalidType));
    assert_eq!(both::<Vec<u8>>("v=ab"), Err(Error::InvalidType));
    assert_eq!(both::<Inner>("v=x"), Err(Error::InvalidType));
    assert_eq!(both::<(u8, u8)>("v=12"), Err(Error::InvalidType));
    assert_eq!(both::<()>("v="), Err(Error::InvalidType));
    assert_eq!(both::<BTreeMap<String, u8>>("v=a"), Err(Error::InvalidType));
}

/// Deserialize implementations that fail by themselves, or ask for a value
/// before a name.
#[derive(Debug)]
struct Refuses;

impl<'de> Deserialize<'de> for Refuses {
    fn deserialize<D: Deserializer<'de>>(_: D) -> Result<Self, D::Error> {
        Err(de::Error::custom("no"))
    }
}

#[derive(Debug)]
struct ValueFirst;

impl<'de> Deserialize<'de> for ValueFirst {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ValueFirstVisitor;
        impl<'de> Visitor<'de> for ValueFirstVisitor {
            type Value = ValueFirst;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a map")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<ValueFirst, A::Error> {
                map.next_value::<IgnoredAny>().map(|_| ValueFirst)
            }
        }
        deserializer.deserialize_map(ValueFirstVisitor)
    }
}

#[test]
fn errors_of_other_implementations() {
    assert_eq!(
        from_bytes::<Refuses>(b"a=1", &mut []).unwrap_err(),
        Error::Custom
    );
    assert_eq!(one_shared::<Refuses>(b"v=1").unwrap_err(), Error::Custom);
    assert_eq!(
        from_bytes::<ValueFirst>(b"a=1", &mut []).unwrap_err(),
        Error::Custom
    );
}

#[derive(Debug, PartialEq, Serialize)]
struct Settings<'a> {
    ssid: &'a str,
    channel: Option<u8>,
    mode: Mode,
    hidden: bool,
    gain: f32,
    tag: char,
    offset: i64,
    id: u128,
    low: i128,
}

const SETTINGS: Settings<'static> = Settings {
    ssid: "My Wi-Fi & more",
    channel: Some(6),
    mode: Mode::Ap,
    hidden: false,
    gain: -1.5,
    tag: 'é',
    offset: -42,
    id: u128::MAX,
    low: i128::MIN,
};
const SETTINGS_FORM: &str = "ssid=My+Wi-Fi+%26+more&channel=6&mode=ap&hidden=false&gain=-1.5\
    &tag=%C3%A9&offset=-42&id=340282366920938463463374607431768211455\
    &low=-170141183460469231731687303715884105728";

#[test]
fn a_struct_becomes_a_form() {
    let mut buf = [0u8; 256];
    assert_eq!(to_slice(&SETTINGS, &mut buf), Ok(SETTINGS_FORM));
    // Exactly as much room as it takes, and one byte less at every length.
    let mut exact = vec![0u8; SETTINGS_FORM.len()];
    assert_eq!(to_slice(&SETTINGS, &mut exact), Ok(SETTINGS_FORM));
    for size in 0..SETTINGS_FORM.len() {
        assert_eq!(to_slice(&SETTINGS, &mut exact[..size]), Err(Error::NoSpace));
    }
}

#[test]
fn none_leaves_the_pair_out() {
    #[derive(Serialize)]
    struct Three {
        a: Option<u8>,
        b: Option<&'static str>,
        c: Option<Option<bool>>,
    }
    let form = |a, b, c| {
        let mut buf = [0u8; 32];
        to_slice(&Three { a, b, c }, &mut buf).unwrap().to_owned()
    };
    assert_eq!(form(None, None, None), "");
    assert_eq!(form(Some(1), None, None), "a=1");
    assert_eq!(form(None, Some(""), None), "b=");
    assert_eq!(form(None, None, Some(Some(true))), "c=true");
    assert_eq!(form(Some(1), None, Some(Some(false))), "a=1&c=false");
    assert_eq!(form(Some(1), Some("x y"), Some(None)), "a=1&b=x+y");
    assert_eq!(form(None, Some("x"), Some(Some(true))), "b=x&c=true");
}

/// Bytes, written through `serialize_bytes`.
struct Raw<'a>(&'a [u8]);

impl Serialize for Raw<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_bytes(self.0)
    }
}

#[test]
fn lists_maps_and_wrappers_become_forms() {
    #[derive(Serialize)]
    struct Two((&'static str, u8), (&'static str, bool));
    #[derive(Serialize)]
    struct Nothing;
    #[derive(Serialize)]
    struct Wrapper<T>(T);

    let mut buf = [0u8; 64];
    assert_eq!(
        to_slice(&[("q", "rust lang"), ("page", "2")], &mut buf),
        Ok("q=rust+lang&page=2")
    );
    assert_eq!(
        to_slice(&[("a", Some(1)), ("b", None), ("c", Some(3))], &mut buf),
        Ok("a=1&c=3")
    );
    assert_eq!(
        to_slice(&(("a", 1), ("b", true)), &mut buf),
        Ok("a=1&b=true")
    );
    assert_eq!(
        to_slice(&Two(("a", 1), ("b", true)), &mut buf),
        Ok("a=1&b=true")
    );
    assert_eq!(
        to_slice(&vec![(1u8, 'x'), (2, 'y')], &mut buf),
        Ok("1=x&2=y")
    );
    let list: heapless::Vec<(&str, f64), 2> = heapless::Vec::from_slice(&[("t", 21.5)]).unwrap();
    assert_eq!(to_slice(&list, &mut buf), Ok("t=21.5"));

    assert_eq!(
        to_slice(&BTreeMap::from([("b", 2), ("a", 1)]), &mut buf),
        Ok("a=1&b=2")
    );
    assert_eq!(
        to_slice(&BTreeMap::from([(1u8, Some(true)), (2, None)]), &mut buf),
        Ok("1=true")
    );
    assert_eq!(
        to_slice(&BTreeMap::from([(Mode::Sta, Mode::Ap)]), &mut buf),
        Ok("sta=ap")
    );

    assert_eq!(to_slice(&(), &mut buf), Ok(""));
    assert_eq!(to_slice(&Nothing, &mut buf), Ok(""));
    assert_eq!(to_slice(&None::<One<u8>>, &mut buf), Ok(""));
    assert_eq!(to_slice(&Some(One { v: 1 }), &mut buf), Ok("v=1"));
    assert_eq!(
        to_slice(&Wrapper(One { v: Wrapper(1) }), &mut buf),
        Ok("v=1")
    );
    assert_eq!(
        to_slice(&One { v: Raw(b"\xFF a") }, &mut buf),
        Ok("v=%FF+a")
    );
    assert_eq!(to_slice(&[(Raw(b"\xFF"), Raw(b""))], &mut buf), Ok("%FF="));
    assert_eq!(
        to_slice(
            &One {
                v: format_args!("{}-{}", 1, "ä")
            },
            &mut buf
        ),
        Ok("v=1-%C3%A4")
    );
}

/// A pair that claims two parts and writes `parts`.
struct Parts(usize);

impl Serialize for Parts {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut pair = serializer.serialize_tuple(2)?;
        for _ in 0..self.0 {
            pair.serialize_element("x")?;
        }
        pair.end()
    }
}

struct RefusesToSerialize;

impl Serialize for RefusesToSerialize {
    fn serialize<S: Serializer>(&self, _: S) -> Result<S::Ok, S::Error> {
        Err(serde::ser::Error::custom("no"))
    }
}

#[test]
fn what_cannot_become_a_form() {
    #[derive(Serialize)]
    enum Data {
        Unit,
        Newtype(u8),
        Tuple(u8, u8),
        Struct { x: u8 },
    }
    #[derive(Serialize)]
    struct Nothing;
    #[derive(Serialize)]
    struct Pairish(&'static str, u8);
    #[derive(Serialize)]
    struct Newtype<T>(T);

    let mut buf = [0u8; 64];
    macro_rules! invalid {
        ($($value:expr),* $(,)?) => {$(
            assert_eq!(to_slice(&$value, &mut buf), Err(Error::InvalidType), "{}", stringify!($value));
        )*};
    }

    // As the form itself.
    invalid!(
        true,
        1i8,
        1i16,
        1i32,
        1i64,
        1u8,
        1u16,
        1u32,
        1u64,
        1f32,
        1f64,
        'x',
        "x",
        Raw(b"x")
    );
    invalid!(
        Data::Unit,
        Data::Newtype(1),
        Data::Tuple(1, 2),
        Data::Struct { x: 1 }
    );
    invalid!(format_args!("x"));

    // As a pair in a list.
    invalid!(
        [true],
        [1i8],
        [1i16],
        [1i32],
        [1i64],
        [1u8],
        [1u16],
        [1u32],
        [1u64],
        [1f32],
        [1f64]
    );
    invalid!(
        ['x'],
        ["x"],
        [Raw(b"x")],
        [None::<u8>],
        [Some(1u8)],
        [()],
        [Nothing]
    );
    invalid!(
        [Data::Unit],
        [Data::Newtype(1)],
        [Data::Tuple(1, 2)],
        [Data::Struct { x: 1 }]
    );
    invalid!(
        [vec![1u8]],
        [BTreeMap::from([(1u8, 1u8)])],
        [One { v: 1u8 }],
        [Pairish("a", 1)]
    );
    invalid!(
        [One { v: 1u8 }.v].map(|v| (v,)),
        [(1u8, 2u8, 3u8)],
        [format_args!("x")]
    );
    invalid!([Newtype(("a", 1u8))], [Parts(1)], [Parts(3)]);
    assert_eq!(to_slice(&[Parts(2)], &mut buf), Ok("x=x"));

    // As a name.
    invalid!([(None::<u8>, 1u8)], [((), 1u8)], [(vec![1u8], 1u8)]);

    // As a value.
    macro_rules! invalid_value {
        ($($value:expr),* $(,)?) => {$( invalid!(One { v: $value }); )*};
    }
    invalid_value!(
        (),
        Nothing,
        vec![1u8],
        (1u8, 2u8),
        Pairish("a", 1),
        One { v: 1u8 }
    );
    invalid_value!(BTreeMap::from([(1u8, 1u8)]));
    invalid_value!(Data::Newtype(1), Data::Tuple(1, 2), Data::Struct { x: 1 });
    assert_eq!(to_slice(&One { v: Data::Unit }, &mut buf), Ok("v=Unit"));

    assert_eq!(to_slice(&RefusesToSerialize, &mut buf), Err(Error::Custom));
    assert_eq!(
        to_slice(
            &One {
                v: RefusesToSerialize
            },
            &mut buf
        ),
        Err(Error::Custom)
    );
}

// ----- Differential tests against `serde_urlencoded`. -----

/// Compared through `Debug`, which also puts up with NaN.
#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct Loose {
    name: String,
    count: Option<u32>,
    on: Option<bool>,
    mode: Option<Mode>,
    ratio: Option<f64>,
    tag: Option<char>,
    small: Option<i8>,
}

const NAMES: [&str; 9] = [
    "name", "name", "count", "on", "mode", "ratio", "tag", "small", "näme",
];
const VALUES: [&str; 28] = [
    "0",
    "7",
    "42",
    "-1",
    "127",
    "-129",
    "256",
    "4294967295",
    "4294967296",
    "1e3",
    "0.5",
    "-0.0",
    "NaN",
    "inf",
    "+5",
    " 5",
    "",
    "true",
    "false",
    "True",
    "on",
    "ap",
    "sta",
    "Ap",
    "é",
    "ab",
    "a&b=c",
    "100%",
];

fn pair() -> impl Strategy<Value = (String, String)> {
    let name = prop::sample::select(NAMES.to_vec()).prop_map(String::from);
    let value = prop_oneof![
        3 => prop::sample::select(VALUES.to_vec()).prop_map(String::from),
        1 => ".{0,5}",
    ];
    (name, value)
}

/// The pairs as a form in which every byte is written in one of three ways:
/// as the serializer writes it, or as an escape with lower or upper hex digits.
fn render(pairs: &[(String, String)], how: &[u8]) -> Vec<u8> {
    let mut how = how.iter().cycle();
    let mut out = Vec::new();
    for (at, (name, value)) in pairs.iter().enumerate() {
        if at > 0 {
            out.push(b'&');
        }
        for (part, separator) in [(name, None), (value, Some(b'='))] {
            out.extend(separator);
            for &b in part.as_bytes() {
                match how.next().copied().unwrap_or(0) % 4 {
                    0 => out.extend(format!("%{b:02x}").bytes()),
                    1 => out.extend(format!("%{b:02X}").bytes()),
                    _ => out.extend(form_urlencoded::byte_serialize(&[b]).flat_map(str::bytes)),
                }
            }
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
struct Record {
    name: String,
    count: Option<u32>,
    on: bool,
    mode: Mode,
    tag: char,
    small: i8,
    big: u64,
    note: Option<String>,
}

fn record() -> impl Strategy<Value = Record> {
    (
        ".{0,8}",
        any::<Option<u32>>(),
        any::<bool>(),
        prop::sample::select(vec![Mode::Ap, Mode::Sta]),
        any::<char>(),
        any::<i8>(),
        any::<u64>(),
        prop::option::of(".{0,8}"),
    )
        .prop_map(|(name, count, on, mode, tag, small, big, note)| Record {
            name,
            count,
            on,
            mode,
            tag,
            small,
            big,
            note,
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4096))]

    /// A struct read from a form: the same fields, or an error where
    /// `serde_urlencoded` reports one.
    #[test]
    fn reading_a_struct_agrees(
        pairs in prop::collection::vec(pair(), 0..6),
        how in prop::collection::vec(any::<u8>(), 1..24),
    ) {
        let input = render(&pairs, &how);
        let theirs = format!("{:?}", serde_urlencoded::from_bytes::<Loose>(&input).ok());
        let in_place = from_bytes_mut::<Loose>(&mut input.clone()).ok();
        prop_assert_eq!(&format!("{in_place:?}"), &theirs);
        let shared = from_bytes::<Loose>(&input, &mut [0u8; 32]).ok();
        prop_assert_eq!(&format!("{shared:?}"), &theirs);
    }

    #[test]
    fn reading_pairs_agrees(
        pairs in prop::collection::vec((".{0,5}", ".{0,5}"), 0..6),
        how in prop::collection::vec(any::<u8>(), 1..24),
    ) {
        type Pairs = Vec<(String, String)>;
        let input = render(&pairs, &how);
        let theirs = serde_urlencoded::from_bytes::<Pairs>(&input).unwrap();
        prop_assert_eq!(from_bytes_mut::<Pairs>(&mut input.clone()), Ok(theirs.clone()));
        prop_assert_eq!(from_bytes::<Pairs>(&input, &mut [0u8; 32]), Ok(theirs));
    }

    /// A struct written as a form: the same text, in exactly the room it
    /// needs, and reading it gives the struct back.
    #[test]
    fn writing_a_struct_agrees(record in record()) {
        let theirs = serde_urlencoded::to_string(&record).unwrap();
        let mut buf = vec![0u8; theirs.len()];
        prop_assert_eq!(to_slice(&record, &mut buf), Ok(theirs.as_str()));
        prop_assert_eq!(from_bytes_mut::<Record>(&mut buf), Ok(record.clone()));
        let short = theirs.len() - 1;
        prop_assert_eq!(to_slice(&record, &mut buf[..short]), Err(Error::NoSpace));
    }

    #[test]
    fn writing_pairs_and_maps_agrees(
        pairs in prop::collection::vec((".{0,5}", any::<Option<i64>>()), 0..6),
        map in prop::collection::btree_map(".{0,5}", ".{0,5}", 0..6),
    ) {
        let mut buf = [0u8; 512];
        let theirs = serde_urlencoded::to_string(&pairs).unwrap();
        prop_assert_eq!(to_slice(&pairs, &mut buf), Ok(theirs.as_str()));
        let theirs = serde_urlencoded::to_string(&map).unwrap();
        prop_assert_eq!(to_slice(&map, &mut buf), Ok(theirs.as_str()));
    }
}
