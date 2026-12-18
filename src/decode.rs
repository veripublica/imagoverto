//! Decoding any of the formats into pixels, under the always-on rules.

use std::io::Cursor;
use std::panic::{AssertUnwindSafe, catch_unwind};

use image::{DynamicImage, ImageDecoder};

use crate::limits::{MAX_DECODED_BYTES, MAX_DIMENSION};
use crate::{Error, Format, Info, inspect};

/// A decoded image, upright, with what must travel with its pixels.
#[derive(Debug, Clone)]
pub(crate) struct Decoded {
    /// The pixels, with EXIF orientation already applied. Gray images are
    /// `Luma`/`LumaA`; 16-bit sources stay 16-bit.
    pub image: DynamicImage,
    /// The ICC profile the pixels are in, if the file carried one.
    pub icc: Option<Vec<u8>>,
    /// A lossy WebP whose chroma lies within codec noise of neutral: gray to
    /// the eye, though not exactly R = G = B. Lossy WebP has no grayscale
    /// mode, so a gray source comes back slightly tinted. Whether to treat it
    /// as gray is the encoder's call: doing so changes pixel values, which a
    /// lossless conversion must not.
    pub near_gray: bool,
    /// The header facts, read before decoding.
    pub info: Info,
}

/// Decode `bytes`. Refuses animation and images past the limits, before any
/// pixel is allocated.
pub(crate) fn decode(bytes: &[u8]) -> Result<Decoded, Error> {
    let info = inspect(bytes)?;
    let format = info.format;
    if info.animated {
        return Err(Error::Animated { format });
    }
    if !info.within_limits() {
        return Err(Error::TooLarge {
            width: info.width,
            height: info.height,
        });
    }
    let (image, icc, near_gray) = guard(format, || match format {
        Format::Jpeg => decode_jpeg(bytes),
        Format::Png => decode_png(bytes),
        Format::WebP => decode_webp(bytes, &info),
        Format::Jxl => decode_jxl(bytes),
        Format::Avif => crate::avif::decode(bytes).map(|(img, icc)| (img, icc, false)),
    })?;
    // A colour profile describes RGB; collapsing to gray would orphan it.
    let image = if icc.is_none() {
        collapse_exact_gray(image)
    } else {
        image
    };
    Ok(Decoded {
        image,
        icc,
        near_gray,
        info,
    })
}

/// Decode `bytes` fully, under the same rules as a conversion, and return
/// the header facts: the answer to "does this image actually decode?". The
/// pixels are discarded.
pub fn decode_check(bytes: &[u8]) -> Result<Info, Error> {
    decode(bytes).map(|d| d.info)
}

type Pixels = (DynamicImage, Option<Vec<u8>>, bool);

/// Run a codec so that a panic inside it comes back as an error, never as a
/// crash of the caller.
fn guard(format: Format, f: impl FnOnce() -> Result<Pixels, Error>) -> Result<Pixels, Error> {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| {
        Err(Error::Internal {
            format,
            reason: "the decoder panicked".into(),
        })
    })
}

fn image_limits() -> image::Limits {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_DIMENSION);
    limits.max_image_height = Some(MAX_DIMENSION);
    limits.max_alloc = Some(MAX_DECODED_BYTES);
    limits
}

/// JPEG and PNG through the `image` crate's decoders.
fn decode_with_image(format: Format, mut d: impl ImageDecoder) -> Result<Pixels, Error> {
    let malformed = |e: image::ImageError| Error::Malformed {
        format,
        reason: e.to_string(),
    };
    d.set_limits(image_limits()).map_err(malformed)?;
    let icc = d.icc_profile().map_err(malformed)?;
    let orientation = d.orientation().map_err(malformed)?;
    let mut img = DynamicImage::from_decoder(d).map_err(malformed)?;
    img.apply_orientation(orientation);
    Ok((img, icc, false))
}

fn decode_jpeg(bytes: &[u8]) -> Result<Pixels, Error> {
    if let Some(reason) = jpeg_frame(bytes).and_then(|f| f.unsupported()) {
        return Err(Error::Unsupported {
            format: Format::Jpeg,
            reason: reason.into(),
        });
    }
    let d = image::codecs::jpeg::JpegDecoder::new(Cursor::new(bytes)).map_err(|e| {
        Error::Malformed {
            format: Format::Jpeg,
            reason: e.to_string(),
        }
    })?;
    decode_with_image(Format::Jpeg, d)
}

/// A JPEG's frame header: the SOF marker's second byte (C0–CF, less C4, C8
/// and CC), the sample precision, the size and the number of components.
pub(crate) struct JpegFrame {
    pub sof: u8,
    pub precision: u8,
    pub width: u32,
    pub height: u32,
    pub components: u8,
}

impl JpegFrame {
    /// Why this JPEG is not converted, if it is not. `image` (0.25.10)
    /// decodes through zune-jpeg, which reads 8-bit Huffman-coded sequential
    /// and progressive JPEG only, and reports a CMYK or YCCK JPEG as RGB,
    /// converting it without the profile, so the colours would shift.
    pub fn unsupported(&self) -> Option<&'static str> {
        Some(match self.sof {
            0xC3 | 0xC7 | 0xCB | 0xCF => "lossless JPEG is not converted",
            0xC5 | 0xC6 | 0xCD | 0xCE => "hierarchical JPEG is not converted",
            0xC9..=0xCF => "arithmetic-coded JPEG is not converted",
            _ if self.precision != 8 => "JPEG with more than 8 bits a sample is not converted",
            _ if self.components == 4 => "CMYK images are not converted",
            _ => return None,
        })
    }
}

/// Whether an APP2 `ICC_PROFILE` segment comes before the first scan.
pub(crate) fn jpeg_has_icc(bytes: &[u8]) -> bool {
    fn find(bytes: &[u8]) -> Option<bool> {
        let mut i = 2; // past SOI
        while let [0xFF, marker, ..] = *bytes.get(i..)? {
            if marker == 0xFF {
                i += 1; // fill byte
                continue;
            }
            if marker == 0xDA {
                return Some(false); // SOS
            }
            if marker == 0xE2 && bytes.get(i + 4..i + 16) == Some(b"ICC_PROFILE\0") {
                return Some(true);
            }
            let len = u16::from_be_bytes([*bytes.get(i + 2)?, *bytes.get(i + 3)?]);
            i += 2 + usize::from(len);
        }
        Some(false)
    }
    find(bytes).unwrap_or(false)
}

/// The frame header, or `None` when none comes before the first scan.
pub(crate) fn jpeg_frame(bytes: &[u8]) -> Option<JpegFrame> {
    let mut i = 2; // past SOI
    while let [0xFF, marker, ..] = *bytes.get(i..)? {
        if marker == 0xFF {
            i += 1; // fill byte
            continue;
        }
        // SOF0–SOF15, except DHT (C4), JPG (C8) and DAC (CC).
        if (0xC0..=0xCF).contains(&marker) && !matches!(marker, 0xC4 | 0xC8 | 0xCC) {
            let h = bytes.get(i + 4..i + 10)?;
            return Some(JpegFrame {
                sof: marker,
                precision: h[0],
                height: u32::from(u16::from_be_bytes([h[1], h[2]])),
                width: u32::from(u16::from_be_bytes([h[3], h[4]])),
                components: h[5],
            });
        }
        if marker == 0xDA {
            return None; // SOS
        }
        let len = u16::from_be_bytes([*bytes.get(i + 2)?, *bytes.get(i + 3)?]);
        i += 2 + usize::from(len);
    }
    None
}

fn decode_png(bytes: &[u8]) -> Result<Pixels, Error> {
    let d =
        image::codecs::png::PngDecoder::new(Cursor::new(bytes)).map_err(|e| Error::Malformed {
            format: Format::Png,
            reason: e.to_string(),
        })?;
    decode_with_image(Format::Png, d)
}

fn decode_webp(bytes: &[u8], info: &Info) -> Result<Pixels, Error> {
    let malformed = |e: &dyn std::fmt::Display| Error::Malformed {
        format: Format::WebP,
        reason: e.to_string(),
    };
    let meta = zenwebp::ImageInfo::from_webp(bytes).map_err(|e| malformed(&e))?;
    let short = || Error::Internal {
        format: Format::WebP,
        reason: "the decoder returned a short buffer".into(),
    };
    let mut img = if info.has_alpha {
        let (px, w, h) = zenwebp::oneshot::decode_rgba(bytes).map_err(|e| malformed(&e))?;
        DynamicImage::ImageRgba8(image::RgbaImage::from_raw(w, h, px).ok_or_else(short)?)
    } else {
        let (px, w, h) = zenwebp::oneshot::decode_rgb(bytes).map_err(|e| malformed(&e))?;
        DynamicImage::ImageRgb8(image::RgbImage::from_raw(w, h, px).ok_or_else(short)?)
    };
    if let Some(o) = meta
        .orientation
        .and_then(|o| image::metadata::Orientation::from_exif(o as u8))
    {
        img.apply_orientation(o);
    }
    let near_gray = !info.has_alpha && info.lossless == Some(false) && lossy_webp_is_gray(bytes);
    Ok((img, meta.icc_profile, near_gray))
}

/// Whether a lossy WebP's chroma planes are within codec noise of neutral.
/// zenwebp, encoding a gray source lossily, leaves U and V up to 4 away from
/// 128 (measured by epublift at quality 30, 50, 80 and 95), so ±4 is that
/// noise; a tinted scan sits well outside it.
fn lossy_webp_is_gray(bytes: &[u8]) -> bool {
    const NEUTRAL: i16 = 128;
    const NOISE: i16 = 4;
    zenwebp::oneshot::decode_yuv420(bytes).is_ok_and(|p| {
        p.u.iter()
            .chain(&p.v)
            .all(|&c| (i16::from(c) - NEUTRAL).abs() <= NOISE)
    })
}

/// JPEG XL. The decoder applies the orientation itself.
fn decode_jxl(bytes: &[u8]) -> Result<Pixels, Error> {
    use zenjxl_decoder::api::{
        ExtraChannel, JxlBitDepth, JxlCodestreamLevel, JxlColorProfile, JxlColorType,
        JxlDataFormat, JxlDecoder, JxlDecoderLimits, JxlDecoderOptions, JxlOutputBuffer,
        JxlPixelFormat, ProcessingResult,
    };
    let bad = |e: &dyn std::fmt::Display| Error::Malformed {
        format: Format::Jxl,
        reason: e.to_string(),
    };
    let short = |what: &str| Error::Malformed {
        format: Format::Jxl,
        reason: format!("JXL: insufficient data for {what}"),
    };
    let max_pixels = u64::from(MAX_DIMENSION) * u64::from(MAX_DIMENSION);
    // Level 10, as libjxl: the default Level 5 refuses 16-bit lossless
    // (32-bit Modular buffers), which imagoverto itself writes.
    let options = JxlDecoderOptions::default()
        .with_dither_u8(false)
        .with_limits(
            JxlDecoderLimits::default()
                .with_max_pixels(usize::try_from(max_pixels).unwrap_or(usize::MAX))
                .with_max_codestream_level(JxlCodestreamLevel::Level10),
        );
    let mut input = bytes;
    let mut dec = match JxlDecoder::new(options)
        .process(&mut input)
        .map_err(|e| bad(&e))?
    {
        ProcessingResult::Complete { result } => result,
        ProcessingResult::NeedsMoreInput { .. } => return Err(short("header")),
    };
    let info = dec.basic_info().clone();
    let (w, h) = info.size;
    let has_alpha = info
        .extra_channels
        .iter()
        .any(|ec| ec.ec_type == ExtraChannel::Alpha);
    let profile = dec.embedded_color_profile().clone();
    let gray = matches!(
        profile,
        JxlColorProfile::Simple(zenjxl_decoder::api::JxlColorEncoding::GrayscaleColorSpace { .. })
    );
    let icc = match &profile {
        JxlColorProfile::Icc(icc) => Some(icc.clone()),
        p => p.try_as_icc().map(std::borrow::Cow::into_owned),
    };
    let bps = info.bit_depth.bits_per_sample();
    if matches!(info.bit_depth, JxlBitDepth::Float { .. }) || bps > 16 {
        return Err(unsupported_layout(format!(
            "F32 (float or {bps}-bit samples)"
        )));
    }
    let wide = bps > 8;
    let color_type = match (gray, has_alpha) {
        (true, false) => JxlColorType::Grayscale,
        (true, true) => JxlColorType::GrayscaleAlpha,
        (false, false) => JxlColorType::Rgb,
        (false, true) => JxlColorType::Rgba,
    };
    let channels = color_type.samples_per_pixel();
    let sample = if wide { 2 } else { 1 };
    let row = w * channels * sample;
    let (w32, h32) = (
        u32::try_from(w).unwrap_or(u32::MAX),
        u32::try_from(h).unwrap_or(u32::MAX),
    );
    if !crate::limits::within(w32, h32, (channels * sample) as u64) {
        return Err(Error::TooLarge {
            width: w32,
            height: h32,
        });
    }
    let data_format = if wide {
        JxlDataFormat::U16 {
            endianness: zenjxl_decoder::api::Endianness::native(),
            bit_depth: 16,
        }
    } else {
        JxlDataFormat::U8 { bit_depth: 8 }
    };
    dec.set_pixel_format(JxlPixelFormat {
        color_type,
        color_data_format: Some(data_format),
        extra_channel_format: vec![None; info.extra_channels.len()],
    });
    let dec = match dec.process(&mut input).map_err(|e| bad(&e))? {
        ProcessingResult::Complete { result } => result,
        ProcessingResult::NeedsMoreInput { .. } => return Err(short("frame")),
    };
    let mut buf = vec![0u8; row * h];
    match dec
        .process(&mut input, &mut [JxlOutputBuffer::new(&mut buf, h, row)])
        .map_err(|e| bad(&e))?
    {
        ProcessingResult::Complete { .. } => {}
        ProcessingResult::NeedsMoreInput { .. } => return Err(short("pixels")),
    }
    let (w, h) = (w as u32, h as u32);
    let internal = || Error::Internal {
        format: Format::Jxl,
        reason: "the decoder returned a short buffer".into(),
    };
    let img = if wide {
        let px: Vec<u16> = buf
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| u16::from_ne_bytes(c))
            .collect();
        match color_type {
            JxlColorType::Grayscale => DynamicImage::ImageLuma16(
                image::ImageBuffer::from_raw(w, h, px).ok_or_else(internal)?,
            ),
            JxlColorType::GrayscaleAlpha => DynamicImage::ImageLumaA16(
                image::ImageBuffer::from_raw(w, h, px).ok_or_else(internal)?,
            ),
            JxlColorType::Rgb => DynamicImage::ImageRgb16(
                image::ImageBuffer::from_raw(w, h, px).ok_or_else(internal)?,
            ),
            _ => DynamicImage::ImageRgba16(
                image::ImageBuffer::from_raw(w, h, px).ok_or_else(internal)?,
            ),
        }
    } else {
        match color_type {
            JxlColorType::Grayscale => DynamicImage::ImageLuma8(
                image::GrayImage::from_raw(w, h, buf).ok_or_else(internal)?,
            ),
            JxlColorType::GrayscaleAlpha => DynamicImage::ImageLumaA8(
                image::GrayAlphaImage::from_raw(w, h, buf).ok_or_else(internal)?,
            ),
            JxlColorType::Rgb => {
                DynamicImage::ImageRgb8(image::RgbImage::from_raw(w, h, buf).ok_or_else(internal)?)
            }
            _ => DynamicImage::ImageRgba8(
                image::RgbaImage::from_raw(w, h, buf).ok_or_else(internal)?,
            ),
        }
    };
    // The decoder may hand a gray image back as RGB; the header says it is gray.
    let img = if gray { collapse_exact_gray(img) } else { img };
    Ok((img, icc, false))
}

fn unsupported_layout(what: String) -> Error {
    Error::Unsupported {
        format: Format::Jxl,
        reason: format!("decoded pixel format {what}"),
    }
}

/// An RGB(A) image whose every pixel has R = G = B, as gray. Exact, so no
/// value changes: the encoder that follows just stops spending bits on
/// empty colour channels.
pub(crate) fn collapse_exact_gray(img: DynamicImage) -> DynamicImage {
    fn gray<P: Copy + PartialEq>(px: &[P], channels: usize) -> bool {
        px.chunks_exact(channels)
            .all(|p| p[0] == p[1] && p[1] == p[2])
    }
    fn keep<P: Copy>(px: &[P], channels: usize, alpha: bool) -> Vec<P> {
        px.chunks_exact(channels)
            .flat_map(|p| {
                let a = if alpha { Some(p[3]) } else { None };
                std::iter::once(p[0]).chain(a)
            })
            .collect()
    }
    let (w, h) = (img.width(), img.height());
    match &img {
        DynamicImage::ImageRgb8(i) if gray(i.as_raw(), 3) => DynamicImage::ImageLuma8(
            image::ImageBuffer::from_raw(w, h, keep(i.as_raw(), 3, false)).unwrap(),
        ),
        DynamicImage::ImageRgba8(i) if gray(i.as_raw(), 4) => DynamicImage::ImageLumaA8(
            image::ImageBuffer::from_raw(w, h, keep(i.as_raw(), 4, true)).unwrap(),
        ),
        DynamicImage::ImageRgb16(i) if gray(i.as_raw(), 3) => DynamicImage::ImageLuma16(
            image::ImageBuffer::from_raw(w, h, keep(i.as_raw(), 3, false)).unwrap(),
        ),
        DynamicImage::ImageRgba16(i) if gray(i.as_raw(), 4) => DynamicImage::ImageLumaA16(
            image::ImageBuffer::from_raw(w, h, keep(i.as_raw(), 4, true)).unwrap(),
        ),
        _ => img,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testimg;
    use image::ColorType;

    fn png(img: &DynamicImage) -> Vec<u8> {
        let mut out = Vec::new();
        img.write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
            .unwrap();
        out
    }

    fn webp_lossy(rgb: &image::RgbImage, q: f32) -> Vec<u8> {
        let cfg = zenwebp::LossyConfig::new().with_quality(q);
        zenwebp::EncodeRequest::lossy(
            &cfg,
            rgb,
            zenwebp::PixelLayout::Rgb8,
            rgb.width(),
            rgb.height(),
        )
        .encode()
        .unwrap()
    }

    /// Arithmetic-coded, lossless, hierarchical and 12-bit JPEGs are valid
    /// files `image` cannot decode: refused as such, not as malformed, and
    /// `inspect` still reports what the frame header says.
    #[test]
    fn jpeg_kinds_zune_cannot_read_are_unsupported() {
        for (sof, precision, what) in [
            (0xC9, 8, "arithmetic"),
            (0xCA, 8, "arithmetic"),
            (0xC3, 8, "lossless"),
            (0xC5, 8, "hierarchical"),
            (0xC1, 12, "more than 8 bits"),
            (0xC2, 12, "more than 8 bits"),
        ] {
            let jpeg = testimg::jpeg_8x8_frame(3, sof, precision);
            let info = inspect(&jpeg).unwrap_or_else(|e| panic!("{sof:X}: {e}"));
            assert_eq!((info.width, info.height, info.bit_depth), (8, 8, precision));
            match decode(&jpeg) {
                Err(Error::Unsupported { reason, .. }) => {
                    assert!(reason.contains(what), "{sof:X}: {reason}");
                }
                other => panic!("{sof:X}: {:?}", other.map(|_| ())),
            }
        }
        // Extended sequential (SOF1) at 8 bits is ordinary.
        assert!(decode(&testimg::jpeg_8x8_frame(3, 0xC1, 8)).is_ok());
    }

    #[test]
    fn cmyk_jpeg_is_refused() {
        let cmyk = testimg::jpeg_8x8(4);
        // The header reads, and `image` alone would decode it as RGB.
        assert!(inspect(&cmyk).is_ok());
        assert!(image::load_from_memory(&cmyk).is_ok());
        assert!(matches!(
            decode(&cmyk),
            Err(Error::Unsupported {
                format: Format::Jpeg,
                ..
            })
        ));
        let components = |b: &[u8]| jpeg_frame(b).map(|f| f.components);
        assert_eq!(components(&testimg::jpeg_8x8(3)), Some(3));
        assert!(decode(&testimg::jpeg_8x8(3)).is_ok());
        assert_eq!(components(&testimg::jpeg_8x8(1)), Some(1));
        assert!(jpeg_frame(b"\xFF\xD8").is_none());
    }

    #[test]
    fn png_round_trips_exactly_and_keeps_depth() {
        let rgba = DynamicImage::ImageRgba8(testimg::gradient_rgba(31, 17));
        let d = decode(&png(&rgba)).unwrap();
        assert_eq!(d.image, rgba);
        assert!(d.icc.is_none() && !d.near_gray);

        let rgb16 = DynamicImage::ImageRgb16(
            DynamicImage::ImageRgb8(testimg::gradient_rgb(8, 8)).to_rgb16(),
        );
        assert_eq!(
            decode(&png(&rgb16)).unwrap().image.color(),
            ColorType::Rgb16
        );
    }

    #[test]
    fn gray_stays_gray() {
        let gray = testimg::gray_noise(16, 9);
        // Stored as gray.
        let d = decode(&png(&DynamicImage::ImageLuma8(gray.clone()))).unwrap();
        assert_eq!(d.image, DynamicImage::ImageLuma8(gray.clone()));
        // Stored as RGB with R = G = B: collapsed, values unchanged.
        let as_rgb = DynamicImage::ImageLuma8(gray.clone()).to_rgb8();
        let d = decode(&png(&DynamicImage::ImageRgb8(as_rgb))).unwrap();
        assert_eq!(d.image, DynamicImage::ImageLuma8(gray));
        // Not gray: one pixel off.
        let mut tinted = testimg::gradient_rgb(4, 4);
        for p in tinted.pixels_mut() {
            p.0 = [p.0[0], p.0[0], p.0[0]];
        }
        tinted.get_pixel_mut(1, 1).0[2] ^= 1;
        let d = decode(&png(&DynamicImage::ImageRgb8(tinted))).unwrap();
        assert_eq!(d.image.color(), ColorType::Rgb8);
    }

    #[test]
    fn lossy_webp_of_a_gray_source_is_near_gray() {
        let gray = DynamicImage::ImageLuma8(testimg::gray_noise(32, 32)).to_rgb8();
        for q in [30.0, 80.0, 95.0] {
            let d = decode(&webp_lossy(&gray, q)).unwrap();
            assert!(d.near_gray, "q{q}");
        }
        let d = decode(&webp_lossy(&testimg::gradient_rgb(32, 32), 80.0)).unwrap();
        assert!(!d.near_gray);
    }

    #[test]
    fn webp_lossless_round_trips_exactly() {
        let rgba = testimg::gradient_rgba(19, 23);
        // `exact`: by default the encoder zeroes RGB under fully transparent
        // pixels, which is invisible but not lossless.
        let cfg = zenwebp::LosslessConfig::new().with_exact(true);
        let webp =
            zenwebp::EncodeRequest::lossless(&cfg, &rgba, zenwebp::PixelLayout::Rgba8, 19, 23)
                .encode()
                .unwrap();
        assert_eq!(decode(&webp).unwrap().image, DynamicImage::ImageRgba8(rgba));
    }

    #[test]
    fn jxl_lossless_round_trips_exactly() {
        let rgb = testimg::gradient_rgb(27, 11);
        let jxl = jxl_encoder::LosslessConfig::new()
            .encode(&rgb, 27, 11, jxl_encoder::PixelLayout::Rgb8)
            .unwrap();
        assert_eq!(decode(&jxl).unwrap().image, DynamicImage::ImageRgb8(rgb));
    }

    #[test]
    fn jpeg_orientation_is_applied() {
        // A 2x1 JPEG with EXIF orientation 6 (rotate 90° clockwise) decodes 1x2.
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 90)
            .encode_image(&testimg::gradient_rgb(16, 8))
            .unwrap();
        let exif: &[u8] =
            b"Exif\0\0MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0";
        let mut app1 = vec![0xFF, 0xE1];
        app1.extend_from_slice(&((exif.len() + 2) as u16).to_be_bytes());
        app1.extend_from_slice(exif);
        jpeg.splice(2..2, app1);
        let d = decode(&jpeg).unwrap();
        assert_eq!((d.image.width(), d.image.height()), (8, 16));
    }

    #[test]
    fn refusals() {
        // Past the limits, refused from the header.
        let mut big = png(&DynamicImage::ImageLuma8(testimg::gray_noise(1, 1)));
        big[16..20].copy_from_slice(&20_000u32.to_be_bytes());
        assert!(matches!(
            decode(&big),
            Err(Error::TooLarge { .. }) | Err(Error::Malformed { .. })
        ));
        // Garbage after a valid signature.
        let mut bad = png(&DynamicImage::ImageLuma8(testimg::gray_noise(8, 8)));
        let n = bad.len();
        bad.truncate(n / 2);
        assert!(decode(&bad).is_err());
    }

    #[test]
    fn animated_webp_is_refused() {
        let frame = testimg::gradient_rgba(8, 8);
        let mut anim = zenwebp::mux::AnimationEncoder::new(8, 8, Default::default()).unwrap();
        let cfg = zenwebp::EncoderConfig::new_lossless();
        anim.add_frame(frame.as_raw(), zenwebp::PixelLayout::Rgba8, 0, &cfg)
            .unwrap();
        anim.add_frame(frame.as_raw(), zenwebp::PixelLayout::Rgba8, 100, &cfg)
            .unwrap();
        let webp = anim.finalize(100).unwrap();
        assert_eq!(
            decode(&webp).unwrap_err(),
            Error::Animated {
                format: Format::WebP
            }
        );
    }
}
