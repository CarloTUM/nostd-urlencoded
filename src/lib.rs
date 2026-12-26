//! Heap-free, panic-free `application/x-www-form-urlencoded` parser and encoder
//! for `#![no_std]`: HTML form bodies and URL query strings.
//!
//! Parsing and encoding follow the WHATWG URL standard, so the results are the
//! ones a browser's `URLSearchParams` and the `form_urlencoded` crate give.
//! Nothing is allocated: names and values are slices of your input that are
//! decoded when you ask.
//!
//! ```
//! let body = b"ssid=My+Wi-Fi&password=p%40ss&channel=6";
//! let mut ssid = [0u8; 32];
//! for (name, value) in nostd_urlencoded::parse(body) {
//!     if name == "ssid" {
//!         assert_eq!(value.decode_str(&mut ssid), Ok("My Wi-Fi"));
//!     } else if name == "channel" {
//!         assert_eq!(value.as_str().and_then(|s| s.parse().ok()), Some(6u8));
//!     }
//! }
//! ```
//!
//! With the `serde` feature, a form goes straight into a struct, see
//! [`from_bytes_mut`].
#![no_std]
#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(
        clippy::panic,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        clippy::unreachable,
        clippy::todo,
        clippy::unimplemented
    )
)]
#![deny(missing_docs, rust_2018_idioms, unused_must_use)]
#![warn(clippy::all, clippy::pedantic)]
#![allow(clippy::module_name_repetitions)]

mod decode;
mod encode;
mod error;
mod parse;

#[cfg(feature = "serde")]
mod de;
#[cfg(feature = "serde")]
mod ser;

#[cfg(kani)]
mod kani;

pub use decode::{decode_in_place, Decode, Encoded};
pub use encode::{encode, encoded_len, Encode, Encoder};
pub use error::Error;
pub use parse::{get, parse, Pairs};

#[cfg(feature = "serde")]
pub use de::{from_bytes, from_bytes_mut, from_str};
#[cfg(feature = "serde")]
pub use ser::to_slice;
