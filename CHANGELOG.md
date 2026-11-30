# Changelog

All notable changes to Nitid are documented in this file. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- `LICENSE` (MIT), crates.io metadata and this changelog.
- `CONTRIBUTING.md`: build, test, style and pull-request rules.
- Adoption-track roadmap: diagnostics, in-memory compilation, WASM playground, CI, showcase.

## [0.2.5] - 2026-11-30

### Added

- Module system: `package`, `import Foo`, `import Foo as f`, multi-file builds with C name mangling.
- `extern "C"` declarations and `link_lib` for linking native libraries.
- Raw pointers (`T *`, `mut T *`), pointer arithmetic, and `unsafe` blocks for deref and FFI calls.
- Structs with fields, methods and `self`; packed and aligned layouts; struct literals.
- Enums with an optional underlying type, auto-increment and compile-time overflow checks.
- Fixed and dynamic arrays, array literals, negative indexing, bounds-checked runtime library.
- UTF-8, UTF-16 and UTF-32 strings with code-point indexing and a C runtime.
- Multiple return values, range and C-style `for` loops, postfix `++`/`--`.
- Samples for FFI, pointers, structs and graphics (SDL3 + OpenGL), used as the test corpus.
