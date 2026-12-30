# CODING_STANDARDS
## Rust
- Pinned stable toolchain; `rustfmt`; `clippy -D warnings` with `unwrap_used`, `expect_used`, `indexing_slicing`, `float_cmp`, `as_conversions` denied on library crates.
- `#![forbid(unsafe_code)]`. Newtypes for ids. `thiserror` inside crates, converted to AppError at the boundary.
- Public items documented with pre/postconditions.
- Sort before emitting anything derived from a hash map, or use BTreeMap.
## TypeScript
- `strict`, `noUncheckedIndexedAccess`; no `any`.
- No `Number()` or `parseFloat` on amount strings (lint rule).
- Feature folders; features do not import each other.
- User-facing text only through message keys (vi first).
## Git
- One task per change; message states task id and what was verified.
- Generated files are committed and checked for drift in CI.
