//! Fuzz: `encode` and `Encoder` write what `form_urlencoded` writes, a pair
//! that does not fit changes nothing, and the parser reads the pairs back.
#![no_main]

use arbitrary::Arbitrary;
use libfuzzer_sys::fuzz_target;
use nostd_urlencoded::{encode, encoded_len, parse, Encoded, Encoder, Error};

#[derive(Debug, Arbitrary)]
struct Input {
    size: u8,
    pairs: Vec<(Vec<u8>, Vec<u8>)>,
}

fuzz_target!(|input: Input| {
    let mut buf = vec![0u8; usize::from(input.size)];
    let mut form = Encoder::new(&mut buf);
    let mut expected = String::new();
    let mut written = Vec::new();
    for (name, value) in &input.pairs {
        for part in [name, value] {
            let theirs: String = form_urlencoded::byte_serialize(part).collect();
            assert!(encode(part).eq(theirs.bytes()));
            assert_eq!(encode(part).to_string(), theirs);
            assert_eq!(encoded_len(part), theirs.len());
            assert!(Encoded::new(theirs.as_bytes()).eq_bytes(part));
        }
        let mut pair = String::new();
        if !expected.is_empty() {
            pair.push('&');
        }
        pair.extend(form_urlencoded::byte_serialize(name));
        pair.push('=');
        pair.extend(form_urlencoded::byte_serialize(value));
        match form.pair_bytes(name, value) {
            Ok(_) => {
                expected.push_str(&pair);
                written.push((name.clone(), value.clone()));
            }
            Err(error) => {
                assert_eq!(error, Error::NoSpace);
                assert!(expected.len() + pair.len() > usize::from(input.size));
            }
        }
        assert_eq!(form.as_str(), expected);
        assert_eq!(form.len(), expected.len());
    }
    let read: Vec<(Vec<u8>, Vec<u8>)> = parse(form.as_bytes())
        .map(|(name, value)| (name.bytes().collect(), value.bytes().collect()))
        .collect();
    assert_eq!(read, written);
});
