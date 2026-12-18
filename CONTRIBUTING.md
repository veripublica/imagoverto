# Contributing

Contributions are welcome. `imagoverto` is licensed under **AGPL-3.0-only**
([`LICENSE`](./LICENSE)), and so is everything contributed to it: by opening a
pull request you agree that your contribution is licensed under AGPL-3.0-only,
and you confirm that you have the right to license it that way. You keep the
copyright in your work. There is no contributor agreement to sign.

## The most useful contribution

An image that `imagoverto` converts wrongly, refuses when it should not, or
hangs on. Please [open an issue](https://github.com/veripublica/imagoverto/issues)
with the smallest image that shows it, the command you ran, and what you
expected.

## Before a pull request

- For anything larger than a small fix, open an issue first, so we can agree on
  the approach before you spend time on it.
- `imagoverto` only converts. It does not pick the "best" format, and it has no
  "smallest" mode. Scope and the reasons for it are in [`AGENTS.md`](./AGENTS.md).
- Don't commit images you have no right to share. Tests generate the images
  they need in code; a real file, if ever needed, goes in `tests/fixtures/`
  with its source and licence in `tests/fixtures/SOURCES.md`.
- `cargo fmt --all --check`,
  `cargo clippy --workspace --all-targets --locked -- -D warnings` and
  `cargo test --workspace --locked` must pass.

Questions: baris@kayadelen.com
