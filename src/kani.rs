//! Kani proof harnesses (`cargo kani --all-features`). Compiled only under `cfg(kani)`.
//!
//! Each harness fixes the input length and leaves every input byte symbolic,
//! so it covers all inputs of that length. Kani checks every arithmetic
//! operation, index and unwrap on the way, which is the "cannot panic" part.
//! The asserts add:
//!
//! * `decode_*`: the iterator, `decode_into` and `decode_in_place` agree, and
//!   decoding never makes a value longer.
//! * `pairs_*`: names and values are disjoint parts of the input and hold no
//!   separator.
//! * `roundtrip_*`: decoding what `encode` wrote gives the input back, and the
//!   encoded form holds no separator.
//! * `encoder_is_atomic`: a pair that does not fit leaves the encoder as it was.

use crate::{decode_in_place, encode, encoded_len, parse, Encoded, Encoder};

macro_rules! decode_harness {
    ($name:ident, $len:literal, $unwind:literal) => {
        #[kani::proof]
        #[kani::unwind($unwind)]
        fn $name() {
            let input: [u8; $len] = kani::any();
            let value = Encoded::new(&input);
            let mut copy = [0u8; $len];
            let decoded = value.decode_into(&mut copy).unwrap();
            assert!(decoded.len() == value.decoded_len());
            assert!(value.eq_bytes(decoded));
            let mut in_place = input;
            let same = decode_in_place(&mut in_place);
            assert!(same.len() == decoded.len());
            assert!(same.iter().zip(decoded).all(|(a, b)| a == b));
        }
    };
}
decode_harness!(decode_len3, 3, 6);
decode_harness!(decode_len6, 6, 9);
decode_harness!(decode_len9, 9, 12);

macro_rules! pairs_harness {
    ($name:ident, $len:literal, $unwind:literal) => {
        #[kani::proof]
        #[kani::unwind($unwind)]
        fn $name() {
            let input: [u8; $len] = kani::any();
            let (mut bytes, mut pairs) = (0usize, 0usize);
            for (name, value) in parse(&input) {
                assert!(name.raw().iter().all(|&b| b != b'&' && b != b'='));
                assert!(value.raw().iter().all(|&b| b != b'&'));
                bytes += name.raw().len() + value.raw().len();
                pairs += 1;
            }
            assert!(bytes <= $len);
            assert!(pairs <= ($len + 1) / 2);
        }
    };
}
pairs_harness!(pairs_len4, 4, 7);

macro_rules! roundtrip_harness {
    ($name:ident, $len:literal, $unwind:literal) => {
        #[kani::proof]
        #[kani::unwind($unwind)]
        fn $name() {
            let input: [u8; $len] = kani::any();
            let mut buf = [0u8; 3 * $len];
            let mut len = 0usize;
            for byte in encode(&input) {
                buf[len] = byte;
                len += 1;
            }
            assert!(len == encoded_len(&input));
            let written = &buf[..len];
            assert!(written.iter().all(|&b| b != b'&' && b != b'='));
            assert!(Encoded::new(written).eq_bytes(&input));
        }
    };
}
roundtrip_harness!(roundtrip_len2, 2, 9);
roundtrip_harness!(roundtrip_len3, 3, 12);

#[kani::proof]
#[kani::unwind(10)]
fn encoder_is_atomic() {
    let name: [u8; 1] = kani::any();
    let value: [u8; 1] = kani::any();
    let size: usize = kani::any();
    kani::assume(size <= 8);
    let mut buf = [0u8; 8];
    let mut form = Encoder::new(&mut buf[..size]);
    let first = form.pair_bytes(&name, &value).is_ok();
    let before = form.len();
    assert!(first == (before > 0));
    if form.pair_bytes(&name, &value).is_err() {
        assert!(form.len() == before);
    }
    assert!(form.len() <= size);
}
