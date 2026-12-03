# Changelog

All notable changes to Nitid are documented in this file. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Block-scoped destructors (MEM-1): `impl T { fn drop { ... } }` runs `T_drop(&value)` when a local `T` leaves its
  block, in reverse declaration order. `return` copies the result to a temporary, then drops every active scope;
  `break` and `continue` drop the scopes opened inside the loop body.
- `samples/drop_scope.nt`, `samples/errors/drop_with_params.nt`, `samples/errors/drop_with_return.nt` and
  `tests/memory.rs` cover destructor order, early returns, loop exits and the locals-only rule.
- `src/docs/src/specs/4.structs.md` documents the `drop` protocol and its current limits.
- `--format-c[=STYLE]` pretty-prints generated C with `clang-format`; the repository `.clang-format` pins a 4-space
  LLVM-derived style and `NITID_CLANG_FORMAT` selects another binary. A missing binary warns instead of failing.
- Generated C is laid out by block depth, uses two-space struct/enum bodies, and gets trailing whitespace and
  blank-line runs normalised by `tidy_c`; `tests/in_memory.rs` guards the layout.

## [0.2.7] - 2026-12-02

### Added

- Bundled flat packages `sdl`, `gl` and `gfx`, resolved from a local package first, then `NITID_STDLIB`, the repository
  `stdlib/` tree and finally embedded sources materialised into a per-version cache.
- `gfx.Canvas`: `set_pixel`, `get_pixel`, `fill`, `fill_rect`, `blit`, `present`, vsync, polling and event-field
  helpers.
- `gfx.Window`: SDL3 window plus OpenGL context creation, swap and swap-interval helpers.
- `gfx.Shader`: vertex/fragment GLSL loaded from files, compile/link diagnostics, uniforms and cleanup.
- `sdl` and `gl` raw wrapper packages, including `nitid_load_shader_file` and SDL event access shims.
- `examples/gfx_input.nt`: software framebuffer, `fill`/`fill_rect`/`blit`, keyboard, mouse and vsync.
- `examples/shaders/triangle.vert` and `.frag`, used by `examples/gl_triangle.nt`.
- `tests/stdlib.rs`: embedded materialisation, bundled imports and local-package shadowing.

### Changed

- `examples/fire.nt` now uses `gfx.Canvas` instead of a private SDL wrapper.
- `examples/gl_triangle.nt` loads shaders from files, enables vsync and moves the triangle with the mouse.
- README gallery and roadmap statuses cover the bundled packages and the input/vsync demo.
- Crate and language now share one version number. Roadmap items use stable feature IDs (`MOD-n`, `FFI-n`, `MEM-n`,
  `CON-n`, `STD-n`, `TOOL-n`, `NICE-n`) instead of version-shaped labels.
- `wasm`, `playground` and their docs now report `0.2.7` instead of the stale `0.2.5`.

### Fixed

- The core runtime no longer requires SDL3 headers. The SDL/GL shims compile only when `SDL3/SDL.h` is found, so
  non-graphics programs and the CI runtime job build without SDL3 installed.

## [0.2.6] - 2026-12-01

### Added

- GitHub Actions CI: Rust 1.88 + stable test matrix, C runtime suite, WASM build with a 500 KiB size gate, and a
  GitHub Pages deploy of the book and the playground.
- `LICENSE` (MIT), crates.io metadata and this changelog.
- `CONTRIBUTING.md`: build, test, style and pull-request rules.
- Adoption-track roadmap: diagnostics, in-memory compilation, WASM playground, CI, showcase.
- `nitid check <files>... [--json]`: type-check without emitting C, machine-readable diagnostics for editors.
- `nitid::compile_source(path, content)`: filesystem-free pipeline for embedders; rejects `import` with a hint.
- `nitid-wasm`: WebAssembly bindings (`transpile(source) -> JSON`) for the browser playground.
- `playground/`: Vite + CodeMirror 6 split view over the real compiler, examples from `samples/`, a diagnostics
  strip, and share links that carry the source in the URL fragment.
- `examples/`: runnable gallery (hello, SDL3 fire, OpenGL triangle) with a test that keeps them compiling.
- README rewritten around install, a hello sample, the playground and the gallery, with CI, crates.io, docs and
  license badges.
- Errors now print the offending source line, a caret and an actionable `hint:`. Type names in messages use Nitid
  syntax (`mut u8 *`, `fixed i32[3]`) instead of Rust `Debug` output.

### Changed

- MSRV is Rust 1.88 in both crates (let-chains are used in the parser and sema).

### Fixed

- Struct typedefs are emitted for the main package again. The codegen pass that fills `struct_defs` had been commented
  out, so any program naming a struct produced C that did not compile.
- C runtime tests include headers by their current `nitid/…` paths; the suite builds and passes again.
- `glReadPixels` is available through the glad shim, so GL programs can capture the framebuffer.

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
