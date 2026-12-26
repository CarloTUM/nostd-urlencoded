//! `#![no_std]` example for `thumbv7em-none-eabihf`: the handler of a Wi-Fi
//! setup form. It reads the posted body into a struct and answers with a
//! redirect that carries a query string. No `alloc`, no heap.
//!
//! Build with `cargo build --release` (the target is set in
//! `.cargo/config.toml`), and with `--no-default-features` for the same handler
//! without serde. The binary is not meant to run on hardware (no vector table,
//! no HAL). It shows that the crate links for a Cortex-M4F without `alloc`, and
//! how big it is.
#![no_std]
#![no_main]

use core::sync::atomic::{AtomicU32, Ordering};

use nostd_urlencoded::Encoder;

/// What the form's `<input>`s are called.
#[cfg_attr(feature = "serde", derive(serde::Deserialize))]
struct Wifi<'a> {
    ssid: &'a str,
    password: &'a str,
    channel: Option<u8>,
}

/// With serde: one call, and the strings are decoded where they are.
#[cfg(feature = "serde")]
fn read(body: &mut [u8]) -> Option<Wifi<'_>> {
    nostd_urlencoded::from_bytes_mut(body).ok()
}

/// Without serde: walk the pairs. The body is not changed, so the strings are
/// decoded into buffers of the caller.
#[cfg(not(feature = "serde"))]
fn read<'a>(body: &[u8], ssid: &'a mut [u8; 32], password: &'a mut [u8; 64]) -> Option<Wifi<'a>> {
    let (mut found_ssid, mut found_password, mut channel) = (None, None, None);
    for (name, value) in nostd_urlencoded::parse(body) {
        if name == "ssid" {
            found_ssid = Some(value);
        } else if name == "password" {
            found_password = Some(value);
        } else if name == "channel" {
            channel = Some(value.as_str()?.parse().ok()?);
        }
    }
    Some(Wifi {
        ssid: found_ssid?.decode_str(ssid).ok()?,
        password: found_password?.decode_str(password).ok()?,
        channel,
    })
}

/// Stands in for whatever stores the settings.
static STORED: AtomicU32 = AtomicU32::new(0);

fn store(wifi: &Wifi<'_>) {
    let sum = wifi
        .ssid
        .bytes()
        .chain(wifi.password.bytes())
        .fold(u32::from(wifi.channel.unwrap_or(0)), |sum, b| {
            sum.wrapping_mul(31).wrapping_add(u32::from(b))
        });
    STORED.store(sum, Ordering::Relaxed);
}

/// The `Location` of the answer: `/done?ssid=...&channel=...`.
fn redirect<'b>(wifi: &Wifi<'_>, out: &'b mut [u8]) -> Option<&'b str> {
    let mut query = Encoder::new(out);
    query.pair("ssid", wifi.ssid).ok()?;
    if let Some(channel) = wifi.channel {
        query.pair_display("channel", channel).ok()?;
    }
    Some(query.finish())
}

/// The request body arrives in `body[..len]`. Returns the length of the query
/// string written to `out`, or 0 if the form is not usable.
#[no_mangle]
pub extern "C" fn handle(body: &mut [u8; 256], len: usize, out: &mut [u8; 128]) -> usize {
    let Some(body) = body.get_mut(..len) else {
        return 0;
    };
    #[cfg(feature = "serde")]
    let wifi = read(body);
    #[cfg(not(feature = "serde"))]
    let (mut ssid, mut password) = ([0u8; 32], [0u8; 64]);
    #[cfg(not(feature = "serde"))]
    let wifi = read(body, &mut ssid, &mut password);
    let Some(wifi) = wifi else {
        return 0;
    };
    store(&wifi);
    redirect(&wifi, out).map_or(0, str::len)
}

#[no_mangle]
pub extern "C" fn _start() -> ! {
    let mut body = [0u8; 256];
    let mut out = [0u8; 128];
    // Keep the handler from being folded into a constant.
    let len = core::hint::black_box(0usize);
    STORED.store(handle(&mut body, len, &mut out) as u32, Ordering::Relaxed);
    loop {}
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    loop {}
}
