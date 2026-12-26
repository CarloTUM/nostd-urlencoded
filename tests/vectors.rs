//! Hand-written cases, and what Node's `URLSearchParams` makes of generated
//! forms (`tests/fixtures/urlsearchparams.tsv`).

use std::fmt;

use nostd_urlencoded::{decode_in_place, encode, encoded_len, get, parse, Encoded, Encoder, Error};

fn pairs(input: &[u8]) -> Vec<(Vec<u8>, Vec<u8>)> {
    parse(input)
        .map(|(name, value)| (name.bytes().collect(), value.bytes().collect()))
        .collect()
}

fn expect(input: &str, expected: &[(&str, &str)]) {
    let expected: Vec<(Vec<u8>, Vec<u8>)> = expected
        .iter()
        .map(|(name, value)| (name.as_bytes().to_vec(), value.as_bytes().to_vec()))
        .collect();
    assert_eq!(pairs(input.as_bytes()), expected, "input {input:?}");
}

#[test]
fn splitting() {
    expect("", &[]);
    expect("a=1", &[("a", "1")]);
    expect("a=1&b=2", &[("a", "1"), ("b", "2")]);
    expect("a", &[("a", "")]);
    expect("a=", &[("a", "")]);
    expect("=1", &[("", "1")]);
    expect("=", &[("", "")]);
    expect("a=b=c", &[("a", "b=c")]);
    expect("&", &[]);
    expect("&&a=1&&b=2&", &[("a", "1"), ("b", "2")]);
    expect("a=1&a=2", &[("a", "1"), ("a", "2")]);
    // A semicolon separated pairs in HTML 4. It no longer does.
    expect("a=1;b=2", &[("a", "1;b=2")]);
}

#[test]
fn decoding() {
    expect("a+b=c+d", &[("a b", "c d")]);
    expect("a%20b=%26%3D%2B%25", &[("a b", "&=+%")]);
    expect("caf%C3%A9=%E2%9C%93", &[("café", "✓")]);
    expect("%c3%a9=%4a%4A", &[("é", "JJ")]);
    // A `%` that is not followed by two hex digits is an ordinary byte.
    expect("%zz=%4", &[("%zz", "%4")]);
    expect("%=%%41&%4g=%g4", &[("%", "%A"), ("%4g", "%g4")]);
    // Decoding happens once: `%2541` is `%41`, not `A`.
    expect("%2541=%252B", &[("%41", "%2B")]);
    assert_eq!(pairs(b"%00=%FF%fe"), [(vec![0], vec![0xFF, 0xFE])]);
}

#[test]
fn a_value_can_be_read_in_four_ways() {
    let (name, value) = parse(b"greeting=Gr%C3%BC%C3%9F+dich").next().unwrap();
    assert_eq!(name.raw(), b"greeting");
    assert_eq!(name.as_str(), Some("greeting"));
    assert!(name.is_plain() && !value.is_plain());
    assert_eq!(value.as_str(), None);

    assert!(value == "Grüß dich" && value == *"Grüß dich");
    assert!(value == "Grüß dich".as_bytes() && value == *"Grüß dich".as_bytes());
    assert_eq!(value.decoded_len(), 11);
    let mut buf = [0u8; 11];
    assert_eq!(value.decode_str(&mut buf), Ok("Grüß dich"));
    assert_eq!(value.decode_into(&mut buf[..10]), None);
    assert_eq!(value.decode_str(&mut buf[..10]), Err(Error::NoSpace));

    let mut raw = *b"Gr%C3%BC%C3%9F+dich";
    assert_eq!(decode_in_place(&mut raw), "Grüß dich".as_bytes());
    assert_eq!(decode_in_place(&mut []), b"");
}

#[test]
fn bytes_that_are_not_utf8() {
    let value = Encoded::new(b"%FF");
    assert_eq!(value.bytes().collect::<Vec<u8>>(), [0xFF]);
    assert_eq!(value.decode_into(&mut [0u8; 1]), Some(&[0xFF][..]));
    assert_eq!(value.decode_str(&mut [0u8; 1]), Err(Error::Utf8));
    // Plain, but not a `str`.
    let raw = Encoded::new(&[0xC3]);
    assert!(raw.is_plain());
    assert_eq!(raw.as_str(), None);
}

#[test]
fn get_returns_the_first_match() {
    let query = b"page=2&q=caf%C3%A9&page=3&%71=x&empty";
    assert!(get(query, "page").unwrap() == "2");
    assert!(get(query, "q").unwrap() == "café");
    assert!(get(query, b"q".as_slice()).unwrap() == "café");
    assert!(get(query, "empty").unwrap() == "");
    assert!(get(query, "sort").is_none());
    assert!(get(b"a+b=1", "a b").unwrap() == "1");
}

#[test]
fn iterators_stay_empty() {
    let mut pairs = parse(b"a=1");
    assert!(pairs.next().is_some());
    assert!(pairs.next().is_none() && pairs.next().is_none());
    let pairs = parse(b"a=1&b=2");
    assert_eq!(pairs.clone().count(), 2);
    assert!(format!("{pairs:?}").contains("Pairs"));

    let mut bytes = Encoded::new(b"%41").bytes();
    assert_eq!(
        (bytes.next(), bytes.next(), bytes.next()),
        (Some(b'A'), None, None)
    );
    let mut bytes = encode(b" ");
    assert_eq!(
        (bytes.next(), bytes.next(), bytes.next()),
        (Some(b'+'), None, None)
    );
}

#[test]
fn encode_set() {
    for b in 0..=255u8 {
        let expected = match b {
            b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'*' | b'-' | b'.' | b'_' => {
                char::from(b).to_string()
            }
            b' ' => "+".to_string(),
            _ => format!("%{b:02X}"),
        };
        assert_eq!(encode(&[b]).to_string(), expected);
        assert_eq!(encode(&[b]).collect::<Vec<u8>>(), expected.as_bytes());
        assert_eq!(encoded_len(&[b]), expected.len());
        assert!(Encoded::new(expected.as_bytes()).eq_bytes(&[b]));
    }
    assert_eq!(
        encode("a b&c=d/é".as_bytes()).to_string(),
        "a+b%26c%3Dd%2F%C3%A9"
    );
    assert_eq!(encoded_len(b""), 0);
}

struct Broken;

impl fmt::Display for Broken {
    fn fmt(&self, _: &mut fmt::Formatter<'_>) -> fmt::Result {
        Err(fmt::Error)
    }
}

#[test]
fn encoder() {
    let mut buf = [0u8; 40];
    let mut form = Encoder::new(&mut buf);
    assert!(form.is_empty());
    assert_eq!(form.as_str(), "");
    form.pair("ssid", "My Wi-Fi")
        .unwrap()
        .pair_display("channel", 6)
        .unwrap()
        .pair_display("gain", -1.5)
        .unwrap()
        .pair_bytes(b"\xFF", b"")
        .unwrap();
    assert_eq!(form.as_str(), "ssid=My+Wi-Fi&channel=6&gain=-1.5&%FF=");
    assert_eq!(form.len(), 38);
    assert!(format!("{form:?}").contains("Encoder"));

    // No room for the next pair, whichever way it is written: nothing changes.
    assert_eq!(form.pair("a", "b").unwrap_err(), Error::NoSpace);
    assert_eq!(form.pair_bytes(b"a", b"b").unwrap_err(), Error::NoSpace);
    assert_eq!(form.pair_display("a", 1).unwrap_err(), Error::NoSpace);
    assert_eq!(form.pair_display("", 12).unwrap_err(), Error::NoSpace);
    assert_eq!(form.as_str(), "ssid=My+Wi-Fi&channel=6&gain=-1.5&%FF=");
    assert_eq!(form.finish(), "ssid=My+Wi-Fi&channel=6&gain=-1.5&%FF=");

    let mut form = Encoder::new(&mut buf);
    form.pair("", "").unwrap().pair("", "").unwrap();
    assert_eq!(form.as_str(), "=&=");
    // A value whose `Display` fails is taken back out, too.
    assert_eq!(form.pair_display("x", Broken).unwrap_err(), Error::Custom);
    assert_eq!(form.as_str(), "=&=");
    form.pair_display("x", format_args!("{}/{}", 1, "ä"))
        .unwrap();
    assert_eq!(form.as_str(), "=&=&x=1%2F%C3%A4");

    let mut none = Encoder::new(&mut []);
    assert_eq!(none.pair("", "").unwrap_err(), Error::NoSpace);
    assert_eq!(none.finish(), "");
}

#[test]
fn errors_say_what_happened() {
    let texts = [
        (Error::NoSpace, "buffer too small"),
        (Error::Utf8, "decoded bytes are not UTF-8"),
        (
            Error::InvalidValue,
            "value does not parse as the field's type",
        ),
        (Error::InvalidType, "type cannot be represented in a form"),
        (Error::MissingField("ssid"), "missing field `ssid`"),
        (Error::DuplicateField("ssid"), "duplicate field `ssid`"),
        (Error::UnknownField, "unknown field"),
        (Error::UnknownVariant, "unknown enum variant"),
        (
            Error::Custom,
            "error from a Display or serde implementation",
        ),
    ];
    for (error, text) in texts {
        assert_eq!(error.to_string(), text);
        let _: &dyn std::error::Error = &error;
    }
}

fn unhex(hex: &str) -> Vec<u8> {
    assert!(hex.len() % 2 == 0);
    (0..hex.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap())
        .collect()
}

/// The fixture is written by `tests/fixtures/capture/urlsearchparams.mjs`.
#[test]
fn agrees_with_urlsearchparams() {
    let fixture = include_str!("fixtures/urlsearchparams.tsv");
    let (mut parsed, mut serialized) = (0, 0);
    for line in fixture.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        match fields[..] {
            ["parse", input, ref expected @ ..] => {
                let input = unhex(input);
                let expected: Vec<String> = expected
                    .iter()
                    .map(|hex| String::from_utf8(unhex(hex)).unwrap())
                    .collect();
                // `URLSearchParams` hands out strings, with U+FFFD for what is
                // not UTF-8.
                let ours: Vec<String> = pairs(&input)
                    .into_iter()
                    .flat_map(|(name, value)| [name, value])
                    .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
                    .collect();
                assert_eq!(
                    ours,
                    expected,
                    "input {:?}",
                    String::from_utf8_lossy(&input)
                );
                parsed += 1;
            }
            ["serialize", name, value, expected] => {
                let (name, value) = (unhex(name), unhex(value));
                let mut buf = [0u8; 256];
                let mut form = Encoder::new(&mut buf);
                form.pair_bytes(&name, &value).unwrap();
                assert_eq!(form.as_str(), expected);
                serialized += 1;
            }
            _ => panic!("unexpected line {line:?}"),
        }
    }
    assert_eq!((parsed, serialized), (587, 400));
}
