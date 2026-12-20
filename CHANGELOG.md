# Changelog

All notable changes to `imagoverto` are documented here.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.0.0/).
imagoverto is pre-1.0, so breaking changes land as minor-version bumps
(`0.x.0`), per [Cargo's SemVer compatibility
rules](https://doc.rust-lang.org/cargo/reference/semver.html).

## [0.2.2] - 2026-12-20

### Changed

- Dependency round 2026-12-20, lock-only: no manifest changed, and no
  dependency moved past the round's targets: `cc` 1.15.0, `generator` 0.8.17
  and `smallvec` 1.16.7. No library or CLI behaviour changed.

## [0.2.1] - 2026-12-18

### Added

- `jpeg_quality_for(quality) -> u8`: the libjpeg quality that a JPEG target
  at this quality writes, on the same scale as `Info::jpeg_quality`. A
  caller can compare it with a JPEG source's own quality before converting,
  without copying imagoverto's curve. The values are unchanged; a test checks
  that a converted JPEG carries exactly this quality.

### Documentation

- `AGENTS.md` measures how soon a cancelled encode returns: AVIF (every
  level) and JPEG XL within 0.03 s, WebP lossless `smaller` within 2.6 s at
  worst. Its Limits section still said that a started AVIF or JPEG XL encode
  runs to its end; that has not been true since 0.2.0.
- `AGENTS.md` notes that JPEG XL is 26–44% larger than WebP from JPEG
  sources under 5 KB, at the same distance.

## [0.2.0] - 2026-12-18

### Changed

- **AVIF output moves to `zenravif` 0.2.0** (Imazen's fork of ravif, on
  zenrav1e), from crates.io. On 60 photos and 60 drawings from a shelf of
  e-books, at the same distance from the source, it writes 8–11% (photos)
  and 23–33% (drawings) smaller files than ravif 0.13, wrote no broken
  image, and is about twice as slow at the same speed setting.
- **AVIF without `--quality` is lossless** (RGB planes, quantizer 0) instead
  of refused, like WebP, JPEG XL and PNG. It is exact, and 1.6–5× the size
  of lossless WebP.
- **AVIF keeps the ICC profile.** The pixels are no longer converted to
  sRGB, and `IMG-010` (`convert.converted_to_srgb`) is no longer emitted;
  the code and `Finding::ConvertedToSrgb` stay, reserved.
- **AVIF compression levels:** lossy `smaller` / `balanced` / `faster` are
  zenravif speed 4 / 8 / 10 (was ravif 4 / 6 / 8); lossless 4 / 4 / 7.
  The quality mapping is refitted on the WebP scale. At the same quality,
  against 0.1.9: `balanced` is 9–14% (photos) and about 25% (drawings)
  smaller and takes about 2.4–2.9 s per megapixel (was 1.5); `smaller` is
  3–33% smaller and takes 15–20 s per megapixel (was 2); `faster` is
  22–40% larger and about twice as quick.
- Gray without alpha goes to AVIF as monochrome.
- AVIF and JPEG XL encodes now stop when cancelled, as WebP's did.
- **JPEG XL** goes straight to `jxl-encoder` 0.4.0 and `zenjxl-decoder`
  0.4.0 (the `zenjxl` wrapper is gone). The quality mapping is refitted:
  `balanced` is 6–13% (photos) and 6–9% (drawings) smaller than 0.1.9's at
  the same quality. JPEG → JPEG XL recompression is about 13% smaller and
  still returns the original JPEG byte for byte. A JPEG XL file with
  extra channels that 0.1.9 refused now decodes.
- **WebP** moves to `zenwebp` 0.5.0. `faster` (method 2) gets its own
  quality mapping: it needed a quality 2–3 higher to match `balanced`, and
  is now 7–8% larger than it at the same quality.
- AVIF input: `zenavif-parse` 0.7.1 and `rav1d-safe` 0.8.1. On 322 public
  AVIF files, 289 decode to the same pixels as with 0.1.9, the other 33 fail
  with the same error, and none hangs.
- `cargo audit` is clean: `paste` and `proc-macro-error2` left with ravif
  and zenjxl.

## [0.1.9] - 2026-12-18

### Changed

- Dependency round 2026-12-17, lock-only: no manifest changed, and no
  dependency moved past the round's targets. Among them: `zune-jpeg` 0.5.17,
  `moxcms` 0.8.2, `cc` 1.14.0, `wide` 1.8.0 and `yuv` 0.8.23.
- Pull requests are welcome, under AGPL-3.0-only with no contributor agreement
  (`CONTRIBUTING.md`, `LICENSING.md`). There is no other licence to ask for.

### Tests

- The AVIF comparison with `avifdec` now also covers odd sizes. Where
  `avifdec` converts YUV with libyuv (Ubuntu's libavif), its last column of
  an odd-width image differs from libavif's own path, so that column is left
  out of the comparison there. No library or CLI behaviour changed.

## [0.1.8] - 2026-12-13

### Added

- **AVIF output.** `--image-format avif` (library: `Format::Avif`) writes
  AVIF with `ravif` 0.13 on rav1e, from crates.io. Lossy only: rav1e has no
  lossless mode, so an AVIF target needs a quality, as JPEG does. ravif
  writes no ICC profile, so a source with a profile other than sRGB is
  converted to sRGB first and reported with the new finding `IMG-010`
  (`convert.converted_to_srgb`, warning; `Finding::ConvertedToSrgb`). An
  AVIF encode cannot be cancelled once started. Measured on 60 photos and
  60 drawings: no broken image; at equal size, about 5% (photos) and 15%
  (drawings) further from the source than libaom.

- AVIF clean aperture (`clap`) is applied, before rotation and mirroring.
  One that is not on whole samples inside the image is refused as
  `Unsupported`, as libavif refuses it. Of the 322 sample files, 4 that were
  refused now convert, within 2 of libavif.

### Fixed

- Arithmetic-coded, lossless, hierarchical and 12-bit JPEG are refused as
  `Unsupported` ("this JPEG is not converted: …") instead of `Malformed`
  with the decoder's parse message; `inspect` reports their size, bit depth,
  profile and quality estimate from the frame header.

- AVIF grid images were refused through `convert`, `inspect` and
  `decode_check` with "EOF": the header facts were read from the grid item,
  which holds the grid's layout, not AV1 data. They now come from a tile.
- AVIF grid layout is read from the grid item itself (ISO/IEC 23008-12
  §6.6.2.3). zenavif-parse 0.6.2 derives it from the items' sizes and, for
  layered tiles, guessed one column and no output size.
- AVIF with an odd width or height and 4:2:0 or 4:2:2 chroma: chroma was
  placed at width ÷ chroma width instead of half resolution, drifting by up to
  half a chroma sample across the image (colours off by up to 24 against
  libavif). Now within 2.
- Layered AVIF (spatial or quality layers in one image) showed its first,
  lowest layer. It now shows the highest, as libavif does; an `a1op`
  operating point or an `lsel` layer, when given, is honoured.

Checked on the 322 AVIF files of the AV1-AVIF and link-u sample sets against
libavif's avifdec: 289 convert (282 before), and every one avifdec also reads
comes out the same size and within 3 of it, except 8-bit limited-range
monochrome, where avifdec's PNG output leaves the range unexpanded.

## [0.1.7] - 2026-12-10

### Changed

- Dependencies: serde 1.0.230 (1.0.229 was yanked) and serde_json 1.0.157,
  past RUSTSEC-2026-0649, -0650 and -0659. imagoverto only writes JSON
  (`--format json`) and never parses it, so the advisories did not reach it.
  No codec dependency changed.
- CI runs `cargo audit` directly instead of through `rustsec/audit-check`.

## [0.1.6] - 2026-12-04

### Changed

- Dependencies, the update round of 2026-12-03: byteorder 1.5.1, garb 0.2.9,
  generator 0.8.13, linear-srgb 0.6.14, pin-project-lite 0.2.19 (0.2.18 was
  yanked), zune-core 0.5.4. No change to what the converter does: 121 images
  in 8 conversions each come out byte for byte as from 0.1.5.

## [0.1.5] - 2026-11-29

### Changed

- Dependencies, the update round of 2026-11-29: anyhow 1.0.105, arrayvec
  0.7.9, cc 1.12.0, crc32fast 1.5.6, find-msvc-tools 0.1.16, yuv 0.8.21,
  zerocopy 0.8.66, zlib-rs 0.6.9. No change to what the converter does.

## [0.1.4] - 2026-11-28

### Fixed

- **CMYK JPEGs are refused, as documented.** The check never fired for JPEG:
  `image` 0.25.10 reports a CMYK or YCCK JPEG as RGB, so it was converted to
  RGB without its profile (the colours shift) and the CMYK profile was
  written over the RGB pixels (557 KB in one WebP on a 562-book shelf). It is
  now recognised by its frame header and refused (`Unsupported`).
- **A profile is written only over pixels in its own colour space.** A gray
  profile over RGB output (every WebP, which has no gray mode) is replaced by
  the RGB profile that renders R = G = B as the gray one renders that gray,
  so a colour-managed viewer shows the same image. Exactly gray RGB under a
  gray profile now goes out as gray, with the same values. Gray pixels under
  an RGB profile are widened to RGB. A profile that fits no written pixels is
  dropped and reported as the new finding `IMG-009`
  (`convert.profile_dropped`, warning).

## [0.1.3] - 2026-11-27

### Changed

- **An sRGB ICC profile is no longer written.** Every output format reads an
  image without a profile as sRGB, so the profile only cost bytes (3,144 for
  the common IEC61966-2.1 one; on a 562-book shelf, 2.46 MB over 638 WebPs).
  A profile counts as sRGB when it is a plain RGB matrix/TRC profile with
  sRGB's colorants and a tone curve that gives back sRGB's value for every
  8-bit input; any other profile (Adobe RGB, Display P3, gamma 2.2, gray,
  CMYK, LUT-based) is kept as before. This includes the profile a JPEG XL
  decoder synthesises for an sRGB JPEG XL, which was written into every
  conversion from JPEG XL until now. The conversion reports it as the new
  finding `IMG-008` (`convert.srgb_profile_dropped`, info). JPEG → JPEG XL
  recompression keeps the original JPEG as before.
- **Gray with an sRGB profile goes out as gray.** An RGB image whose pixels
  are exactly gray was kept as RGB when it carried a profile; with an sRGB
  profile it is now stored as gray, with the same pixel values. A lossy WebP
  whose colour is codec noise around gray is now treated as gray (`IMG-005`)
  under an sRGB profile too.
- **Manifest:** `homepage` dropped from `imagoverto`'s `Cargo.toml`, where it
  equalled `repository`. crates.io shows the repository link either way.
  `imagoverto-wasm` keeps it for npm.

## [0.1.2] - 2026-11-23

A maintenance release: no change to conversion, options or output.

### Changed

- **Minimum Rust version: 1.95** (was 1.93), for both `imagoverto` and
  `imagoverto-wasm`. The whole veripublica family now builds with one
  toolchain, and some crates already in the lock (`windows-*` 0.100,
  `generator` 0.8.12) need 1.95.
- **Dependencies:** `Cargo.lock` brought to the veripublica family's shared
  versions (archmage 0.9.33, bumpalo 3.20.4, cc 1.11.3, pin-project-lite
  0.2.18, regex-automata 0.4.19, regex-syntax 0.8.12, smallvec 1.16.6,
  zerocopy 0.8.64 and others). hashbrown stays on 0.16: jxl-encoder and
  zenwebp, which pull it in, have no release on 0.17 yet.

### Known limitations

Unchanged from 0.1.0: no AVIF output, JPEG XL encodes cannot be cancelled,
and `inspect` reports an AVIF's lossless flag as unknown.

## [0.1.1] - 2026-11-11

A maintenance release: no change to conversion, options or output.

### Changed

- **Dependencies:** `Cargo.lock` brought to the veripublica family's shared
  versions (archmage 0.9.31, cc 1.11.1, crc32fast 1.5.5, flate2 1.1.11,
  log 0.4.35, smallvec 1.16.5, syn 3.0.10, yuv 0.8.20 and others). The
  minimum Rust version stays 1.93.
- **Documentation:** the detail (scope, command line, API, codecs, limits,
  measurements) moved from `README.md` to `AGENTS.md`, which ships in the
  crate. The README is now short.
- **Web page:** the veripublica family's page template v8.

### Known limitations

Unchanged from 0.1.0: no AVIF output, JPEG XL encodes cannot be cancelled,
and `inspect` reports an AVIF's lossless flag as unknown.

## [0.1.0] - 2026-10-31

The first release. It reads all five formats and writes four: **AVIF output
is not in this release**, because the only AVIF encoder imagoverto trusts
(zenravif) has its fixes only on git so far, and crates.io takes no git
dependency. It returns once zenravif 0.2.0 is published.

### Added

- **`convert`:** one image in, one image out. It reads WebP, AVIF, JPEG XL,
  JPEG and PNG, and writes WebP, JPEG XL, JPEG and PNG. It reports the facts
  about the result: sizes, the quality used or `lossless`, and findings such
  as transparency flattened onto a background. Asking for AVIF output is
  refused (`Error::InvalidOptions`; exit 2 on the command line).
- **Lossless without a quality.** Without a quality, WebP, JPEG XL and PNG
  are written lossless, and JPEG → JPEG XL keeps the original JPEG,
  restorable bit for bit.
- **One quality scale.** A quality of 1–100 means the same across formats. It
  was calibrated with butteraugli against WebP on 60 photos and 60 drawings
  from e-books, separately for each compression level.
- **Compression levels:** `Compression` (`--image-compression smaller |
  balanced | faster`) trades encoding time for file size. It never changes
  the visual quality, the pixels of a lossless conversion, or the image's
  width and height.
- **`inspect`:** what a file's header says (format, size, alpha, bit depth,
  colour profile, JPEG quality), and whether its pixels decode.
- **Limits that are always on:**
  - 16384 pixels per side and 512 MiB decoded, checked before any pixel is
    allocated;
  - animated images refused;
  - gray kept gray;
  - transparency never dropped without `--background`;
  - EXIF orientation applied;
  - ICC profiles kept.
- **Bounding the work:** `Options::with_max_pixels` refuses large images from
  the header. `Cancel` (`Options::with_cancel`) stops a conversion that is
  under way, from another thread or by a deadline.
- **Command-line tool** (feature `cli`, on by default):
  - `convert` (the default subcommand) and `inspect`;
  - `--format json` in the veripublica family's report format;
  - binaries for Linux (glibc and musl), macOS and Windows, x86_64 and
    ARM64, with `SHA256SUMS.txt` and a build provenance attestation.
- **In the browser:** the npm package `@veripublica/imagoverto-wasm`
  (`convert`, `inspect`, `version`, with TypeScript types), and a web page
  that converts an image without uploading it.
- **Platforms:** the library builds for `wasm32-unknown-unknown` and is
  tested on `wasm32-wasip1`.

### Known limitations

- **No AVIF output** until zenravif 0.2.0 is on crates.io (above).
- **JPEG XL cancellation:** the JPEG XL encoder (jxl-encoder 0.3.4) does not
  check the cancellation token yet. A started JPEG XL encode runs to its end.
- **AVIF lossless flag:** `inspect` cannot yet tell whether an AVIF is
  lossless, and reports it as unknown (imazen/zenavif#46).
