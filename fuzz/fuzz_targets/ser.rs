//! Fuzz: writing a struct or a list of pairs with serde gives the text that
//! `serde_urlencoded` gives, in exactly the room it needs, and reading it
//! gives the value back.
#![no_main]

use arbitrary::Arbitrary;
use libfuzzer_sys::fuzz_target;
use nostd_urlencoded::{from_bytes_mut, to_slice, Error};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Arbitrary, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Mode {
    Ap,
    Sta,
}

#[derive(Debug, Clone, PartialEq, Arbitrary, Deserialize, Serialize)]
struct Record {
    name: String,
    count: Option<u32>,
    on: bool,
    mode: Mode,
    tag: char,
    small: i8,
    big: u64,
    wide: i128,
    note: Option<String>,
}

#[derive(Debug, Arbitrary)]
struct Input {
    record: Record,
    pairs: Vec<(String, Option<i64>)>,
}

fn check<T: Serialize>(value: &T) -> Vec<u8> {
    let theirs = serde_urlencoded::to_string(value).unwrap();
    let mut buf = vec![0u8; theirs.len()];
    assert_eq!(to_slice(value, &mut buf), Ok(theirs.as_str()));
    if let Some(short) = theirs.len().checked_sub(1) {
        assert_eq!(to_slice(value, &mut vec![0u8; short]), Err(Error::NoSpace));
    }
    buf
}

fuzz_target!(|input: Input| {
    let mut form = check(&input.record);
    assert_eq!(from_bytes_mut::<Record>(&mut form), Ok(input.record));

    let mut form = check(&input.pairs);
    let written: Vec<(String, i64)> = input
        .pairs
        .into_iter()
        .filter_map(|(name, value)| Some((name, value?)))
        .collect();
    assert_eq!(from_bytes_mut::<Vec<(String, i64)>>(&mut form), Ok(written));
});
