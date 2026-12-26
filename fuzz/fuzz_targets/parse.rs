//! Fuzz: the pairs are the ones `form_urlencoded` finds, and every way of
//! decoding a name or value gives the same bytes.
#![no_main]

use libfuzzer_sys::fuzz_target;
use nostd_urlencoded::{decode_in_place, get, parse, Encoded};

fn check(part: Encoded<'_>) -> Vec<u8> {
    let decoded: Vec<u8> = part.bytes().collect();
    assert_eq!(decoded.len(), part.decoded_len());
    assert!(decoded.len() <= part.raw().len());
    assert!(part.eq_bytes(&decoded));
    assert_eq!(part.is_plain(), decoded == part.raw());
    let mut buf = vec![0u8; decoded.len()];
    assert_eq!(part.decode_into(&mut buf), Some(&decoded[..]));
    if !decoded.is_empty() {
        assert_eq!(part.decode_into(&mut buf[..decoded.len() - 1]), None);
    }
    let mut copy = part.raw().to_vec();
    assert_eq!(decode_in_place(&mut copy), &decoded[..]);
    let utf8 = std::str::from_utf8(&decoded).ok();
    assert_eq!(part.as_str(), utf8.filter(|_| part.is_plain()));
    assert_eq!(part.decode_str(&mut buf).ok(), utf8);
    decoded
}

fuzz_target!(|data: &[u8]| {
    let ours: Vec<(Vec<u8>, Vec<u8>)> = parse(data)
        .map(|(name, value)| (check(name), check(value)))
        .collect();
    let theirs: Vec<(String, String)> = form_urlencoded::parse(data).into_owned().collect();
    assert_eq!(ours.len(), theirs.len());
    for ((name, value), (their_name, their_value)) in ours.iter().zip(&theirs) {
        assert_eq!(&String::from_utf8_lossy(name), their_name);
        assert_eq!(&String::from_utf8_lossy(value), their_value);
    }
    if let Some((name, value)) = ours.first() {
        assert!(get(data, name).unwrap().eq_bytes(value));
    }
    check(Encoded::new(data));
});
