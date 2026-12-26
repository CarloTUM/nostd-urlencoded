# nostd-urlencoded

`application/x-www-form-urlencoded` for `#![no_std]`: read and write HTML form
bodies and URL query strings without a heap.

Names and values come back as slices of your input and are only decoded when
you ask for it, so parsing itself needs no buffer. There is no `unsafe` and no
dependency (serde is optional). The behaviour follows the WHATWG URL standard,
so you get what a browser's `URLSearchParams` or the `form_urlencoded` crate
would give you. The one difference is input that is not UTF-8 after decoding.
Those two replace the broken bytes with U+FFFD, here `decode_str` returns
`Error::Utf8` and `decode_into` hands you the bytes as they are.

```toml
[dependencies]
nostd-urlencoded = "0.1"
```

## Parsing

```rust
let body = b"ssid=My+Wi-Fi&password=p%40ss&channel=6";
let mut ssid = [0u8; 32];
for (name, value) in nostd_urlencoded::parse(body) {
    if name == "ssid" {
        assert_eq!(value.decode_str(&mut ssid), Ok("My Wi-Fi"));
    } else if name == "channel" {
        assert_eq!(value.as_str().and_then(|s| s.parse().ok()), Some(6u8));
    }
}
```

`name == "ssid"` compares with the decoded name and copies nothing. If you
only want one field, there is `nostd_urlencoded::get(body, "ssid")`.

## Writing

```rust
use nostd_urlencoded::Encoder;

let mut buf = [0u8; 64];
let mut form = Encoder::new(&mut buf);
form.pair("ssid", "My Wi-Fi").unwrap();
form.pair_display("channel", 6).unwrap();
assert_eq!(form.as_str(), "ssid=My+Wi-Fi&channel=6");
```

A pair that doesn't fit is not written halfway. You get `Error::NoSpace` and
the form stays as it was. For a single value inside a URL, `encode(bytes)`
returns an iterator that can also be printed with `{}`.

## serde

With the `serde` feature a form can be read into a struct:

```rust
#[derive(serde::Deserialize)]
struct Wifi<'a> {
    ssid: &'a str,
    password: &'a str,
    channel: Option<u8>,
}

let mut body = *b"ssid=My+Wi-Fi&password=p%40ss";
let wifi: Wifi = nostd_urlencoded::from_bytes_mut(&mut body).unwrap();
assert_eq!((wifi.ssid, wifi.password, wifi.channel), ("My Wi-Fi", "p@ss", None));
```

`from_bytes_mut` decodes in place, which is why the struct can borrow its
strings from the body. If the input has to stay untouched, use `from_bytes`
with a scratch buffer; values that contain escapes then can't be borrowed as
`&str` and have to go into something owned, like a number or a
`heapless::String`. `to_slice` goes the other way and writes a struct as a
form.

Flat structs, maps and lists of pairs work. Nested structs and lists inside a
value don't, a form has no way to express them.

## Testing

The results are compared with `form_urlencoded` and `serde_urlencoded`, on
every input of up to six bytes over a small alphabet and on random ones, and
with output recorded from Node's `URLSearchParams`. There are also fuzz
targets, and Kani proofs (`src/kani.rs`) that the core functions cannot panic
on short inputs.

Needs Rust 1.81.

## License

MIT or Apache-2.0, at your option.
