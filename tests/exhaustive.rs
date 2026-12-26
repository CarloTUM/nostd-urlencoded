//! Exhaustive: every input of up to six bytes over an alphabet that holds one
//! byte of each kind the parser tells apart, 1,111,111 inputs in all, against
//! `form_urlencoded` (and `serde_urlencoded` with the `serde` feature).

use nostd_urlencoded::{decode_in_place, parse, Encoded};

/// A letter, the separators, the escape characters, two hex digits, a letter
/// that is no hex digit, and the two bytes of "é", which are UTF-8 only together.
const ALPHABET: [u8; 10] = [b'a', b'&', b'=', b'+', b'%', b'4', b'F', b'g', 0xC3, 0xA9];

fn for_each_input(max_len: usize, mut check: impl FnMut(&[u8])) -> usize {
    let mut count = 0;
    for len in 0..=max_len {
        let mut digits = vec![0usize; len];
        'inputs: loop {
            let input: Vec<u8> = digits.iter().map(|&d| ALPHABET[d]).collect();
            check(&input);
            count += 1;
            for digit in &mut digits {
                *digit += 1;
                if *digit < ALPHABET.len() {
                    continue 'inputs;
                }
                *digit = 0;
            }
            break;
        }
    }
    count
}

fn decoded(part: Encoded<'_>) -> Vec<u8> {
    part.bytes().collect()
}

#[test]
fn parse_agrees_on_every_short_input() {
    let count = for_each_input(6, |input| {
        let ours: Vec<(String, String)> = parse(input)
            .map(|(name, value)| {
                (
                    String::from_utf8_lossy(&decoded(name)).into_owned(),
                    String::from_utf8_lossy(&decoded(value)).into_owned(),
                )
            })
            .collect();
        let theirs: Vec<(String, String)> = form_urlencoded::parse(input).into_owned().collect();
        assert_eq!(ours, theirs, "input {input:?}");
    });
    assert_eq!(count, 1_111_111);
}

#[test]
fn in_place_agrees_on_every_short_input() {
    for_each_input(6, |input| {
        let part = Encoded::new(input);
        let expected = decoded(part);
        let mut copy = input.to_vec();
        assert_eq!(decode_in_place(&mut copy), expected, "input {input:?}");
        assert_eq!(part.decoded_len(), expected.len());
        assert_eq!(part.is_plain(), expected == input);
    });
}

/// A list of pairs has no field names, so every input is a valid one, and the
/// result has to be what `serde_urlencoded` gives. It only differs for names
/// and values that are not UTF-8: `serde_urlencoded` replaces what is broken,
/// this crate reports it.
#[cfg(feature = "serde")]
#[test]
fn serde_agrees_on_every_short_input() {
    use nostd_urlencoded::{from_bytes, from_bytes_mut, Error};

    type Pairs = Vec<(String, String)>;
    for_each_input(5, |input| {
        let utf8 = parse(input).all(|(name, value)| {
            String::from_utf8(decoded(name)).is_ok() && String::from_utf8(decoded(value)).is_ok()
        });
        let expected = if utf8 {
            Ok(serde_urlencoded::from_bytes::<Pairs>(input).unwrap())
        } else {
            Err(Error::Utf8)
        };
        let mut copy = input.to_vec();
        assert_eq!(
            from_bytes_mut::<Pairs>(&mut copy),
            expected,
            "input {input:?}"
        );
        let mut scratch = [0u8; 5];
        assert_eq!(
            from_bytes::<Pairs>(input, &mut scratch),
            expected,
            "input {input:?}"
        );
    });
}
