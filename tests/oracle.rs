//! Differential tests on random input against `form_urlencoded`, the parser and
//! serializer of the `url` crate.

use nostd_urlencoded::{decode_in_place, encode, encoded_len, parse, Encoded, Encoder, Error};
use proptest::prelude::*;

/// Bytes that make interesting forms: separators, whole and broken escapes,
/// and arbitrary bytes for the UTF-8 cases.
fn form_bytes() -> impl Strategy<Value = Vec<u8>> {
    let byte = prop_oneof![
        4 => any::<u8>(),
        3 => prop::sample::select(b"&=+%".to_vec()),
        3 => prop::sample::select(b"0123456789abcdefABCDEF".to_vec()),
        2 => prop::sample::select(b"gz ~*-._!'()/?#;".to_vec()),
    ];
    prop::collection::vec(byte, 0..48)
}

fn lossy(part: Encoded<'_>) -> String {
    String::from_utf8_lossy(&part.bytes().collect::<Vec<u8>>()).into_owned()
}

/// Every way of reading one name or value gives the same bytes.
fn check_part(part: Encoded<'_>) -> Result<(), TestCaseError> {
    let decoded: Vec<u8> = part.bytes().collect();
    prop_assert_eq!(decoded.len(), part.decoded_len());
    prop_assert!(decoded.len() <= part.raw().len());
    prop_assert!(part.eq_bytes(&decoded));
    prop_assert!(part == decoded.as_slice());

    let mut walk = part.bytes();
    for left in (0..=decoded.len()).rev() {
        let (low, high) = walk.size_hint();
        prop_assert!(low <= left && left <= high.unwrap());
        prop_assert_eq!(walk.next().is_some(), left > 0);
    }
    prop_assert_eq!(walk.next(), None);

    let mut buf = vec![0u8; decoded.len()];
    prop_assert_eq!(part.decode_into(&mut buf), Some(&decoded[..]));
    if let Some(short) = decoded.len().checked_sub(1) {
        prop_assert_eq!(part.decode_into(&mut buf[..short]), None);
        prop_assert_eq!(part.decode_str(&mut buf[..short]), Err(Error::NoSpace));
    }
    let mut copy = part.raw().to_vec();
    prop_assert_eq!(&*decode_in_place(&mut copy), &decoded[..]);

    let utf8 = std::str::from_utf8(&decoded).ok();
    prop_assert_eq!(part.is_plain(), decoded == part.raw());
    prop_assert_eq!(part.as_str(), utf8.filter(|_| part.is_plain()));
    prop_assert_eq!(part.decode_str(&mut buf).ok(), utf8);
    if let Some(text) = utf8 {
        prop_assert!(part == text && part == *text);
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4096))]

    #[test]
    fn parse_agrees(input in form_bytes()) {
        let ours: Vec<(String, String)> =
            parse(&input).map(|(name, value)| (lossy(name), lossy(value))).collect();
        let theirs: Vec<(String, String)> = form_urlencoded::parse(&input).into_owned().collect();
        prop_assert_eq!(ours, theirs);
    }

    #[test]
    fn every_way_of_decoding_agrees(input in form_bytes()) {
        for (name, value) in parse(&input) {
            check_part(name)?;
            check_part(value)?;
        }
        check_part(Encoded::new(&input))?;
    }

    #[test]
    fn encode_agrees(input in prop::collection::vec(any::<u8>(), 0..48)) {
        let ours: Vec<u8> = encode(&input).collect();
        let theirs: String = form_urlencoded::byte_serialize(&input).collect();
        prop_assert_eq!(&ours, theirs.as_bytes());
        prop_assert_eq!(ours.len(), encoded_len(&input));
        prop_assert_eq!(encode(&input).to_string(), theirs);
        prop_assert!(Encoded::new(&ours).eq_bytes(&input));

        let mut walk = encode(&input);
        for left in (0..=ours.len()).rev() {
            let (low, high) = walk.size_hint();
            prop_assert!(low <= left && left <= high.unwrap());
            prop_assert_eq!(walk.next().is_some(), left > 0);
        }
        prop_assert_eq!(walk.next(), None);
    }

    /// The encoder writes what `form_urlencoded::Serializer` writes, and a pair
    /// that does not fit changes nothing.
    #[test]
    fn encoder_agrees(
        pairs in prop::collection::vec((".{0,6}", ".{0,6}"), 0..6),
        size in 0usize..80,
    ) {
        let mut buf = vec![0u8; size];
        let mut form = Encoder::new(&mut buf);
        let mut theirs = form_urlencoded::Serializer::new(String::new());
        let mut expected = String::new();
        prop_assert!(form.is_empty());
        for (name, value) in &pairs {
            match form.pair(name, value) {
                Ok(_) => {
                    theirs.append_pair(name, value);
                    expected = theirs.finish();
                    theirs = form_urlencoded::Serializer::for_suffix(expected.clone(), 0);
                }
                Err(error) => {
                    prop_assert_eq!(error, Error::NoSpace);
                    let need = expected.len()
                        + usize::from(!expected.is_empty())
                        + encoded_len(name.as_bytes())
                        + 1
                        + encoded_len(value.as_bytes());
                    prop_assert!(need > size);
                }
            }
            prop_assert_eq!(form.as_str(), &expected);
            prop_assert_eq!(form.as_bytes(), expected.as_bytes());
            prop_assert_eq!(form.len(), expected.len());
            prop_assert_eq!(form.is_empty(), expected.is_empty());
        }
        prop_assert_eq!(form.finish(), expected);
    }

    /// What the encoder writes, the parser reads back.
    #[test]
    fn round_trip(pairs in prop::collection::vec(
        (prop::collection::vec(any::<u8>(), 0..6), prop::collection::vec(any::<u8>(), 0..6)),
        0..6,
    )) {
        let mut buf = [0u8; 6 * (2 * 6 * 3 + 2)];
        let mut form = Encoder::new(&mut buf);
        for (name, value) in &pairs {
            form.pair_bytes(name, value).unwrap();
        }
        let read: Vec<(Vec<u8>, Vec<u8>)> = parse(form.as_bytes())
            .map(|(name, value)| (name.bytes().collect(), value.bytes().collect()))
            .collect();
        prop_assert_eq!(read, pairs);
    }
}
