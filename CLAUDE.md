# esimv1-data

A standalone Rust tool. It builds small data products from open sources and catalogues them as static STAC.
Read `README.md`, then `docs/design.md` before changing a name, a path or a field: addresses here are meant to
last, and the design page gives the reasons.

- Build and test: `cargo build --release`, `cargo test --release` (cargo is at `~/.cargo/bin`).
- `store/` (the products) and `cache/` (downloads, resumable fetches) are not in git.
- Never change an item in place. Never reuse a place id for different ground. Prefix our own fields `esim:`.
- A new source is a new recipe in `src/recipes.rs` and a collection; a new kind of thing is a new plane in
  `src/stac.rs`, with its schema written in `docs/`.
- Requests to outside services use the generic agent name in `src/net.rs` and no personal details.
- This repository is public. It holds no credentials and nothing about private conversations.
- It does not depend on esimv1-core, and esimv1-core does not yet read from it.
