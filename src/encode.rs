//! Encoding pixels into each format, lossless or at a quality.

use std::io::Cursor;
use std::panic::{AssertUnwindSafe, catch_unwind};

use image::{ColorType, DynamicImage, ImageEncoder};

use crate::{Cancel, Compression, Error, Format};

/// How to encode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Lossless,
    /// Quality 1–100 on the WebP scale.
    Lossy(u8),
}

// Each encoder's setting per compression level, from a measurement of every
// setting's size and time on 60 photos and 60 drawings from Baris's shelf
// (2026-10-30; lossy compared at equal butteraugli distance). Where a higher
// setting bought nothing, a level keeps the lower one: JPEG XL lossy effort 5
// is as small as 7 and 2.4x quicker, WebP method 6 no smaller than 4.

/// Encode `img` to `format`. The caller has already settled what the format
/// cannot hold: no transparency for JPEG, no 16-bit for a lossless target that
/// stores 8 bits, no lossless JPEG. `img` carries no fully-opaque alpha
/// channel. WebP, AVIF and JPEG XL stop early, with [`Error::Cancelled`],
/// once `cancel` stops.
pub(crate) fn encode(
    img: &DynamicImage,
    icc: Option<&[u8]>,
    format: Format,
    mode: Mode,
    level: Compression,
    cancel: Option<&Cancel>,
) -> Result<Vec<u8>, Error> {
    let stop: &dyn enough::Stop = match cancel {
        Some(c) => c,
        None => &enough::Unstoppable,
    };
    let run = || match format {
        Format::Png => encode_png(img, icc, level),
        Format::Jpeg => match mode {
            Mode::Lossy(q) => encode_jpeg(img, icc, q),
            Mode::Lossless => unreachable!("JPEG has no lossless mode; refused before encoding"),
        },
        Format::WebP => encode_webp(img, icc, mode, level, stop),
        Format::Jxl => encode_jxl(img, icc, mode, level, stop),
        Format::Avif => encode_avif(img, icc, mode, level, cancel),
    };
    let res = catch_unwind(AssertUnwindSafe(run)).unwrap_or_else(|_| {
        Err(Error::Internal {
            format,
            reason: "the encoder panicked".into(),
        })
    });
    // Each codec reports a stop in its own error type; the token says why.
    match res {
        Err(_) if cancel.is_some_and(Cancel::is_cancelled) => Err(Error::Cancelled),
        res => res,
    }
}

/// JPEG → JPEG XL that keeps the JPEG itself: the JXL holds the original's
/// DCT coefficients and a reconstruction box, so a decoder can return the
/// original file byte for byte.
pub(crate) fn recompress_jpeg_to_jxl(jpeg: &[u8]) -> Result<Vec<u8>, Error> {
    let run = || {
        let fail = |e: &dyn std::fmt::Display| Error::Unsupported {
            format: Format::Jpeg,
            reason: format!("cannot be recompressed to JPEG XL: {e}"),
        };
        let data = jxl_encoder::jpeg::read_jpeg(jpeg, None, None).map_err(|e| fail(&e))?;
        jxl_encoder::jpeg::encode_jpeg_to_jxl_container(&data).map_err(|e| fail(&e))
    };
    catch_unwind(AssertUnwindSafe(run)).unwrap_or_else(|_| {
        Err(Error::Internal {
            format: Format::Jxl,
            reason: "the JPEG recompressor panicked".into(),
        })
    })
}

fn failed(format: Format) -> impl Fn(&dyn std::fmt::Display) -> Error {
    move |e| Error::Internal {
        format,
        reason: format!("the encoder failed: {e}"),
    }
}

fn is_gray(img: &DynamicImage) -> bool {
    !img.color().has_color()
}

/// PNG, lossless. 16-bit stays 16-bit. `Default` deflate is within 1% of
/// `Best` at a third of the time; `Fast` is about 30% larger.
fn encode_png(
    img: &DynamicImage,
    icc: Option<&[u8]>,
    level: Compression,
) -> Result<Vec<u8>, Error> {
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    let compression = match level {
        Compression::Smaller => CompressionType::Best,
        Compression::Balanced => CompressionType::Default,
        Compression::Faster => CompressionType::Fast,
    };
    let mut out = Vec::new();
    let mut enc =
        PngEncoder::new_with_quality(Cursor::new(&mut out), compression, FilterType::Adaptive);
    if let Some(icc) = icc {
        enc.set_icc_profile(icc.to_vec())
            .map_err(|e| failed(Format::Png)(&e))?;
    }
    img.write_with_encoder(enc)
        .map_err(|e| failed(Format::Png)(&e))?;
    Ok(out)
}

/// Baseline JPEG. Gray is written as one channel.
fn encode_jpeg(img: &DynamicImage, icc: Option<&[u8]>, quality: u8) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    let mut enc =
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, jpeg_quality(quality));
    if let Some(icc) = icc {
        enc.set_icc_profile(icc.to_vec())
            .map_err(|e| failed(Format::Jpeg)(&e))?;
    }
    let res = if is_gray(img) {
        img.to_luma8().write_with_encoder(enc)
    } else {
        img.to_rgb8().write_with_encoder(enc)
    };
    res.map_err(|e| failed(Format::Jpeg)(&e))?;
    Ok(out)
}

/// The `image` crate's JPEG quality for a WebP-scale quality: the JPEG quality
/// whose mean butteraugli distance (3-norm) matches WebP's, fitted over 60
/// photos and 60 drawings from Baris's shelf (measured 2026-10-30,
/// `examples/calibrate.rs`; photos match about 5 below the curve, drawings
/// about 5 above). Clamped to the fitted range, as for [`jxl_distance`].
pub(crate) fn jpeg_quality(webp_quality: u8) -> u8 {
    let q = f32::from(webp_quality).clamp(45.0, 95.0);
    (0.004615 * q * q - 0.17453 * q + 65.691).round() as u8
}

/// WebP, 8-bit. Lossless keeps RGB under fully transparent pixels (`exact`).
///
/// Gray goes in as RGB: zenwebp 0.4.6's lossy path copies L8 into the
/// limited-range Y plane unscaled (contrast-stretched, clipped; fixed on
/// upstream main only), and its lossless L8 path skips the full VP8L
/// encoder (imazen/zenwebp#57). WebP stores no gray mode either way.
fn encode_webp(
    img: &DynamicImage,
    icc: Option<&[u8]>,
    mode: Mode,
    level: Compression,
    stop: &dyn enough::Stop,
) -> Result<Vec<u8>, Error> {
    use zenwebp::{EncodeRequest, LosslessConfig, LossyConfig, PixelLayout};
    let (px, layout) = if img.color().has_alpha() {
        (img.to_rgba8().into_raw(), PixelLayout::Rgba8)
    } else {
        (img.to_rgb8().into_raw(), PixelLayout::Rgb8)
    };
    let (w, h) = (img.width(), img.height());
    // Lossless: libwebp's -z presets 9, 6 (the default) and 2 as (method,
    // effort); -z 9 is 2% smaller at 12-23x the time. Lossy: method 4 (the
    // default) or 2, whose quality is mapped onto method 4's (`webp_m2_quality`).
    let ((z_method, z_effort), method) = match level {
        Compression::Smaller => ((6, 100.0), 4),
        Compression::Balanced => ((4, 75.0), 4),
        Compression::Faster => ((2, 25.0), 2),
    };
    let mut lossless = LosslessConfig::new().with_exact(true).with_method(z_method);
    lossless.quality = z_effort;
    let lossy;
    let mut req = match mode {
        Mode::Lossless => EncodeRequest::lossless(&lossless, &px, layout, w, h),
        Mode::Lossy(q) => {
            let quality = if method == 2 {
                webp_m2_quality(q)
            } else {
                f32::from(q)
            };
            lossy = LossyConfig::new().with_quality(quality).with_method(method);
            EncodeRequest::lossy(&lossy, &px, layout, w, h)
        }
    };
    if let Some(icc) = icc {
        req = req.with_icc_profile(icc);
    }
    req.with_stop(stop)
        .encode()
        .map_err(|e| failed(Format::WebP)(&e))
}

/// The WebP method-2 quality whose mean butteraugli distance (3-norm)
/// matches method 4's at `q`: 2-3 higher from zenwebp 0.5 on (fitted over
/// 60 photos and 60 drawings from Baris's shelf, 2026-12-18; worst point 0.94
/// from the curve).
fn webp_m2_quality(q: u8) -> f32 {
    let q = f32::from(q);
    (-0.000325 * q * q + 1.00629 * q + 3.3318).clamp(q, 100.0)
}

/// The JPEG XL lossy effort and lossless effort per level. Lossless effort 6
/// and below is 40-80% larger than 7 (larger than PNG on drawings), so
/// `Faster` keeps 7; effort 9 is 5% smaller than 7 at 6x the time.
fn jxl_effort(level: Compression) -> (u8, u8) {
    match level {
        Compression::Smaller => (5, 9),
        Compression::Balanced => (5, 7),
        Compression::Faster => (3, 7),
    }
}

/// The JPEG XL butteraugli distance for a WebP-scale quality at a lossy
/// effort: the distance whose mean butteraugli distance (3-norm) matches
/// WebP's, fitted over 60 photos and 60 drawings from Baris's shelf
/// (jxl-encoder 0.4 and zenwebp 0.5, measured 2026-12-18 on an even spread;
/// worst point 0.18 from the curve at effort 5, 0.65 at effort 3). Clamped
/// to the fitted range.
fn jxl_distance(webp_quality: u8, effort: u8) -> f32 {
    let q = f32::from(webp_quality).clamp(45.0, 95.0);
    let d = match effort {
        3 => -0.000412 * q * q + 0.00535 * q + 4.0201,
        _ => -0.000610 * q * q + 0.03087 * q + 3.4833,
    };
    d.clamp(0.4, 15.0)
}

/// JPEG XL. 16-bit stays 16-bit, lossless or lossy.
fn encode_jxl(
    img: &DynamicImage,
    icc: Option<&[u8]>,
    mode: Mode,
    level: Compression,
    stop: &dyn enough::Stop,
) -> Result<Vec<u8>, Error> {
    use jxl_encoder::PixelLayout as L;
    let (px, layout): (Vec<u8>, L) = match img.color() {
        ColorType::L8 => (img.to_luma8().into_raw(), L::Gray8),
        ColorType::La8 => (img.to_luma_alpha8().into_raw(), L::GrayAlpha8),
        ColorType::Rgb8 => (img.to_rgb8().into_raw(), L::Rgb8),
        ColorType::Rgba8 => (img.to_rgba8().into_raw(), L::Rgba8),
        ColorType::L16 => (ne_bytes(img.to_luma16().into_raw()), L::Gray16),
        ColorType::La16 => (ne_bytes(img.to_luma_alpha16().into_raw()), L::GrayAlpha16),
        ColorType::Rgb16 => (ne_bytes(img.to_rgb16().into_raw()), L::Rgb16),
        _ => (ne_bytes(img.to_rgba16().into_raw()), L::Rgba16),
    };
    let (w, h) = (img.width(), img.height());
    let meta = icc.map(|icc| jxl_encoder::ImageMetadata::new().with_icc_profile(icc));
    let res = match mode {
        Mode::Lossless => {
            let cfg = jxl_encoder::LosslessConfig::new().with_effort(jxl_effort(level).1);
            let mut req = cfg.encode_request(w, h, layout).with_stop(stop);
            if let Some(meta) = &meta {
                req = req.with_metadata(meta);
            }
            req.encode(&px)
        }
        Mode::Lossy(q) => {
            let effort = jxl_effort(level).0;
            let cfg = jxl_encoder::LossyConfig::new(jxl_distance(q, effort)).with_effort(effort);
            let mut req = cfg.encode_request(w, h, layout).with_stop(stop);
            if let Some(meta) = &meta {
                req = req.with_metadata(meta);
            }
            req.encode(&px)
        }
    };
    res.map_err(|e| failed(Format::Jxl)(&e))
}

fn ne_bytes(px: Vec<u16>) -> Vec<u8> {
    px.into_iter().flat_map(u16::to_ne_bytes).collect()
}

/// The zenravif speed per level (60 photos and 60 drawings from Baris's
/// shelf, 2026-12-18, at the distance WebP reaches at q45-95). Lossy: speed
/// 8 is 10-25% smaller than ravif's 6 at about 2x its time (2.4-2.9 s per
/// MP); 6 is only 2-4% smaller than 8 for 1.5x the time; 4 is 6% (photos)
/// to 29% (drawings) smaller than 8 at 5x the time; 10 takes a quarter of
/// 8's time for 35% (photos) to 80% (drawings) more. QM is on (its
/// default: 2-3% smaller for 8% more time); VAQ and still-image tuning
/// change nothing measurable and stay off. Lossless AVIF is already 1.6-5x
/// lossless WebP, so only `Faster` leaves speed 4 there.
fn avif_speed(level: Compression, mode: Mode) -> u8 {
    match (level, mode) {
        // Lossless AVIF is already 1.6-5x lossless WebP: only `Faster` leaves 4.
        (Compression::Faster, Mode::Lossless) => 7,
        (_, Mode::Lossless) | (Compression::Smaller, _) => 4,
        (Compression::Balanced, _) => 8,
        (Compression::Faster, _) => 10,
    }
}

/// The WebP qualities the AVIF mapping was measured at.
const AVIF_FIT_AT: [f32; 6] = [45.0, 55.0, 65.0, 75.0, 85.0, 95.0];

/// The zenravif quality for a WebP-scale quality at a speed: the one whose
/// mean butteraugli distance (3-norm) matches WebP's, measured at
/// [`AVIF_FIT_AT`] over 60 photos and 60 drawings from Baris's shelf with
/// zenravif 0.2.0 (2026-12-18, an even spread; the midpoint of the photo
/// and drawing values, which lie 1-4 apart), and interpolated linearly
/// between them. Clamped to the measured range, as for [`jxl_distance`].
fn avif_quality(webp_quality: u8, speed: u8) -> f32 {
    let at: [f32; 6] = match speed {
        4 => [50.2, 53.7, 56.9, 59.9, 71.0, 82.5],
        8 => [53.5, 56.8, 59.7, 62.6, 72.4, 83.4],
        _ => [60.0, 63.5, 67.0, 70.0, 78.3, 88.6],
    };
    let q = f32::from(webp_quality).clamp(AVIF_FIT_AT[0], AVIF_FIT_AT[5]);
    let i = AVIF_FIT_AT[1..].iter().position(|&x| q <= x).unwrap_or(4);
    let (x0, x1) = (AVIF_FIT_AT[i], AVIF_FIT_AT[i + 1]);
    at[i] + (at[i + 1] - at[i]) * (q - x0) / (x1 - x0)
}

/// AVIF with zenravif, 8-bit. Lossy is YCbCr 4:4:4; alpha is coded at a
/// quality halfway from the colour's to 100 (as cavif does), with the colour
/// under fully transparent pixels free to change (`UnassociatedClean`).
/// Lossless is quantizer 0 on RGB planes (identity matrix, 4:4:4, full
/// range), with the colour under transparent pixels kept, as WebP's `exact`.
/// Gray without alpha is written monochrome (one plane). One thread; the
/// token is checked during the encode.
fn encode_avif(
    img: &DynamicImage,
    icc: Option<&[u8]>,
    mode: Mode,
    level: Compression,
    cancel: Option<&Cancel>,
) -> Result<Vec<u8>, Error> {
    use rgb::FromSlice;
    use zenravif::{AlphaColorMode, BitDepth, ColorModel, Encoder};
    let speed = avif_speed(level, mode);
    let mut enc = Encoder::new()
        .with_speed(speed)
        .with_bit_depth(BitDepth::Eight)
        .with_num_threads(Some(1));
    enc = match mode {
        Mode::Lossless => enc
            .with_lossless(true)
            .with_internal_color_model(ColorModel::RGB)
            .with_alpha_color_mode(AlphaColorMode::UnassociatedDirty),
        Mode::Lossy(q) => {
            let quality = avif_quality(q, speed);
            enc.with_quality(quality)
                .with_alpha_quality(f32::midpoint(quality, 100.0))
                .with_internal_color_model(ColorModel::YCbCr)
                .with_alpha_color_mode(AlphaColorMode::UnassociatedClean)
        }
    };
    if let Some(icc) = icc {
        enc = enc.with_icc_profile(icc.to_vec());
    }
    if let Some(cancel) = cancel {
        enc = enc.with_stop(almost_enough::StopToken::new(cancel.clone()));
    }
    let (w, h) = (img.width() as usize, img.height() as usize);
    let res = if img.color().has_alpha() {
        let px = img.to_rgba8();
        enc.encode_rgba(imgref::Img::new(px.as_raw().as_rgba(), w, h))
    } else if !img.color().has_color() {
        let px = img.to_luma8();
        enc.encode_gray8(imgref::Img::new(px.as_raw().as_slice(), w, h))
    } else {
        let px = img.to_rgb8();
        enc.encode_rgb(imgref::Img::new(px.as_raw().as_rgb(), w, h))
    };
    res.map(|e| e.avif_file)
        .map_err(|e| failed(Format::Avif)(&e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn avif_quality_follows_the_measured_points() {
        for speed in [4, 8, 10] {
            assert_eq!(avif_quality(45, speed), avif_quality(1, speed));
            assert_eq!(avif_quality(95, speed), avif_quality(100, speed));
            let mut last = 0.0;
            for q in 45..=95 {
                let v = avif_quality(q, speed);
                assert!(v >= last, "speed {speed} q {q}");
                last = v;
            }
        }
        assert_eq!(avif_quality(75, 4), 59.9);
        assert!((avif_quality(80, 8) - 67.5).abs() < 1e-4);
    }
}
