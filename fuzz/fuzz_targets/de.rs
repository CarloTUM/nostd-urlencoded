//! Fuzz: reading a form with serde, in place and from shared input, gives what
//! `serde_urlencoded` gives. Names and values that are not UTF-8 are left out
//! of the comparison: `serde_urlencoded` replaces what is broken, this crate
//! reports it.
#![no_main]

use libfuzzer_sys::fuzz_target;
use nostd_urlencoded::{from_bytes, from_bytes_mut, parse, Error};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Mode {
    Ap,
    Sta,
}

/// Compared through `Debug`, which also puts up with NaN.
#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct Form {
    a: String,
    b: Option<u32>,
    c: Option<bool>,
    d: Option<Mode>,
    e: Option<f64>,
    f: Option<char>,
    g: Option<i8>,
}

type Pairs = Vec<(String, String)>;

fuzz_target!(|data: &[u8]| {
    let utf8 = parse(data).all(|(name, value)| {
        String::from_utf8(name.bytes().collect()).is_ok()
            && String::from_utf8(value.bytes().collect()).is_ok()
    });
    let mut scratch = vec![0u8; data.len()];

    let in_place = from_bytes_mut::<Pairs>(&mut data.to_vec());
    assert_eq!(from_bytes::<Pairs>(data, &mut scratch), in_place);
    if utf8 {
        assert_eq!(in_place, Ok(serde_urlencoded::from_bytes::<Pairs>(data).unwrap()));
    } else {
        assert_eq!(in_place, Err(Error::Utf8));
    }

    let in_place = format!("{:?}", from_bytes_mut::<Form>(&mut data.to_vec()));
    let shared = format!("{:?}", from_bytes::<Form>(data, &mut scratch));
    assert_eq!(in_place, shared);
    if utf8 {
        let ours = format!("{:?}", from_bytes_mut::<Form>(&mut data.to_vec()).ok());
        let theirs = format!("{:?}", serde_urlencoded::from_bytes::<Form>(data).ok());
        assert_eq!(ours, theirs);
    }
});
