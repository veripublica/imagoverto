# Licensing, in plain terms

`imagoverto` is licensed under **AGPL-3.0-only** ([`LICENSE`](./LICENSE)).

This page answers the questions people actually ask before adopting it. The
GPL-compatibility reasoning, clause by clause, lives in one shared FAQ for the
veripublica tools:

**→ [Licensing FAQ](https://github.com/veripublica/epubsana/blob/main/LICENSING-FAQ.md)**

Its answers about using the tools, about plugins and about GPL-3.0 software
apply here unchanged.

---

## Are the images I convert covered by your license?

**No. Unconditionally.**

The license governs this software, not the data it processes. Converting an
image with `imagoverto` no more licenses that image than a compiler licenses
the program it compiles. Sell the result, publish it, keep it. You owe us
nothing and you need no permission.

## I convert images commercially. Do I need anything from you?

**No.** Running `imagoverto` on your own images, on customers' images, inside
your company, as often as you like, for money, needs no permission. There is no
hobbyist/commercial distinction in how you may *use* it.

## Why AGPL-3.0-only, with no commercial option?

No veripublica tool offers a commercial license, and `imagoverto` never did.
There is no other license to ask for. Its WebP, AVIF and JPEG XL support comes
from Imazen's `zen*` codecs, which are
`AGPL-3.0-only OR LicenseRef-Imazen-Commercial`; their commercial terms come
from [Imazen](https://github.com/imazen) and cover only their code.

## What is it built on, and under which licenses?

The codecs that matter for licensing are these. The full list is in
`Cargo.lock`, and `cargo tree` shows how each one gets pulled in.

| Crate | What for | License |
|---|---|---|
| `zenwebp` | WebP read and write | AGPL-3.0-only OR LicenseRef-Imazen-Commercial |
| `zenjxl-decoder`, `jxl-encoder` (with `jxl-encoder-simd`, `zenjpeg`) | JPEG XL read and write, JPEG → JPEG XL recompression | AGPL-3.0-only OR LicenseRef-Imazen-Commercial |
| `rav1d-safe` | AVIF read (the AV1 data) | AGPL-3.0-only OR LicenseRef-Imazen-Commercial |
| `zenravif`, `zenrav1e` | AVIF write | AGPL-3.0-only OR LicenseRef-Imazen-Commercial |
| `zenavif-parse` | AVIF read (the container) | MPL-2.0 |
| `image` | JPEG and PNG read and write | MIT OR Apache-2.0 |
| `moxcms` | colour profiles | BSD-3-Clause OR Apache-2.0 |

The rest are small permissive crates: MIT, Apache-2.0, BSD, Zlib, CC0 or
Unlicense, most of them dual-licensed. All of them are compatible with
AGPL-3.0-only.

**Nothing comes from git.** Every dependency, the AVIF encoder included, is
taken from crates.io.

The npm package `@veripublica/imagoverto-wasm` and the web page are this
library compiled to WebAssembly, with `wasm-bindgen` and `js-sys` (MIT OR
Apache-2.0) as the JavaScript boundary. They are AGPL-3.0-only too.

`zenravif` is Imazen's fork of the BSD-licensed `ravif`, which wrote
imagoverto's AVIF in 0.1.8 and 0.1.9.

## Can a Sigil or calibre plugin use `imagoverto`? Can GPL-3.0 software?

Yes to both. The reasoning is in the
[Licensing FAQ](https://github.com/veripublica/epubsana/blob/main/LICENSING-FAQ.md),
which walks through GPLv3 §13 and AGPLv3 §13 and quotes both.

## Contributing

Pull requests are welcome under AGPL-3.0-only, and contributors keep their
copyright; there is nothing to sign. [`CONTRIBUTING.md`](./CONTRIBUTING.md) says
what makes one easy to take.

---

## The commitment, and the disclaimer

I am not a lawyer, and nothing here is legal advice. Where this page and
[`LICENSE`](./LICENSE) could be read differently, **`LICENSE` governs.**

What is *not* hedged is the commitment itself, which I can make plainly as the
copyright holder: **I will not come after users, plugin authors, or editor
projects.** The AGPL is here because work of mine was once closed and
commercialised by someone else and I got nothing back. It is aimed at that, and
at nothing that a person converting their own images is doing.

Questions: baris@kayadelen.com
