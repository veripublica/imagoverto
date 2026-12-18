//! Converts still images between WebP, AVIF, JPEG XL, JPEG and PNG: reads
//! all five and writes all five.
//!
//! [`convert`] turns one image into another; [`inspect`] reads what a file's
//! header says.
//!
//! Failures come back as [`Error`] values. A panic inside a codec is caught
//! and returned as [`Error::Internal`], except on WebAssembly, where a panic
//! aborts the instance: wasm has no unwinding to catch it with.

mod avif;
mod cancel;
mod convert;
mod decode;
mod encode;
mod error;
mod format;
mod icc;
mod inspect;
mod jpeg_quality;
mod limits;
#[cfg(test)]
mod testimg;

pub use cancel::Cancel;
pub use convert::{Compression, Conversion, Finding, Options, Quality, Severity, convert};
pub use decode::decode_check;
pub use error::Error;
pub use format::Format;
pub use inspect::{Info, inspect};

/// The libjpeg quality (1–100) that a JPEG target at this `--quality`
/// writes: the scale of the `image` crate's encoder and of
/// [`Info::jpeg_quality`], so a caller can compare it with a JPEG source's
/// own quality before converting. The mapping is imagoverto's fit to WebP's
/// scale and may change between minor versions when it is refitted;
/// qualities outside 45–95 give the value at 45 or 95, as a conversion does.
///
/// ```
/// assert_eq!(imagoverto::jpeg_quality_for(80), 81);
/// assert_eq!(imagoverto::jpeg_quality_for(100), imagoverto::jpeg_quality_for(95));
/// ```
#[must_use]
pub fn jpeg_quality_for(quality: u8) -> u8 {
    encode::jpeg_quality(quality)
}
pub use limits::{MAX_DECODED_BYTES, MAX_DIMENSION};

/// The crate version, with a `+<short-hash>[.dirty]` suffix when built from a
/// git checkout (see `build.rs`).
pub const VERSION: &str = concat!(env!("CARGO_PKG_VERSION"), env!("IMAGOVERTO_BUILD"));
