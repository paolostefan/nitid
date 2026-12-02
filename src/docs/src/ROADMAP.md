# Nitid Implementation Roadmap

**Current release:** `0.2.7` (2026-12-02). The compiler is ~8.7k lines of Rust (`src/`, plus the `nitid-wasm`
bindings) and ~1.1k lines of C runtime (`runtime/nitid/`), plus the vendored glad loader under `runtime/3rd_party/`.

What `0.2.7` ships:

- package system (`package`, `import Foo`, `import Foo as f`, aliases, C name mangling) and multi-file CMake builds;
- scalar types with mixed-width arithmetic, arrays (fixed/dynamic, literals, negative indexing, bounds-checked
  runtime), structs with methods (`packed`, `align(N)`, opaque), enums with compile-time overflow checks;
- UTF-8 strings plus `string16`/`string32`, concatenation, comparison and code-point indexing;
- multiple return values, grouped parameters, `for` loops (range and C-style), `break`/`continue`, `++`/`--`;
- `extern "C"`, `link_lib`, raw pointers (`T *`, `mut T *`), `unsafe` for deref and FFI, function pointers as
  parameter and variable types;
- bundled flat packages `sdl`, `gl` and `gfx`, found through `NITID_STDLIB`, the repository `stdlib/` tree or an
  embedded fallback (no package-manager setup needed);
- `gfx.Canvas` with `set_pixel`, `get_pixel`, `fill`, `fill_rect`, `blit`, `present`, events and vsync;
  `gfx.Window` with GL context helpers; `gfx.Shader` loading GLSL from files;
- SDL3 software-framebuffer and OpenGL demos: `examples/fire.nt` (CPU fire through `gfx.Canvas`),
  `examples/gfx_input.nt` (fill/blit, keyboard, mouse, vsync) and `examples/gl_triangle.nt` (vendored glad, file
  shaders, mouse uniform, vsync);
- `nitid check <files>... [--json]`, `nitid::compile_source`, the `nitid-wasm` crate and the browser playground;
- GitHub Actions CI: Rust 1.88 + stable, the C runtime suite, a 500 KiB WASM size gate, and the Pages deploy.

Test corpus: 41 valid samples, 65 expected-error samples, 7 package entry points and 4 gallery examples. Every Rust
suite passes, plus 83 C runtime cases.

Release notes live in `CHANGELOG.md`. The playground is published at
<https://paolostefan.github.io/nitid/playground/> and the book at <https://paolostefan.github.io/nitid/>.

**North Star (intermediate, met):** the plan was to write a small demo (plasma / fire / GL triangle + shaders) in
roughly 100–150 lines—low-level and explicit, with minimal boilerplate—Amiga-era C energy, modern tooling. Both
halves exist: `examples/fire.nt` is 151 lines, `samples/sdl_plasma.nt` is the plasma variant.

**Note on resources:** Before v0.3, resource lifetime is **manual and explicit** (`SDL_Destroy*`, `free`, etc.). RAII /
safe references land in v0.3 and upgrade the graphics layer; they do not block the first demos.

---

## Base features

### Composite types

| Feature             | What’s involved                                                                                                                                                                                   |
|---------------------|---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|
| Arrays              | `Type::TyArray`, `Expr::ArrayLit`, `Expr::Index`. Parser handles `Type[...]`, `fixed`, declaration-level `[size]`. Sema validates element uniformity and indexing. Codegen emits `nitid_array_*`. |
| For-range iteration | `for (item : array)` / `for (idx, item : array)`.                                                                                                                                                 |
| Structs             | `struct`, field access, struct literals. Codegen: C `typedef struct`.                                                                                                                             |
| Enums               | C-like enums with optional underlying type, overflow checks, auto-increment.                                                                                                                      |
| Methods / dot-call  | `obj.method(args)` with `self` injection; codegen as `StructName_method(&obj, args)`.                                                                                                             |

### Strings handling

| Feature                            | What’s involved                                         |
|------------------------------------|---------------------------------------------------------|
| UTF-8 validation & Unicode escapes | Well-formed UTF-8 in literals; `\uXXXX` / `\UXXXXXXXX`. |
| String16 / String32 runtime        | `nitid_string16` / `nitid_string32` + conversions.      |
| Encoding-safe string ops           | Code-point indexing; `+` and comparisons via runtime.   |

---

## Development roadmap

### Release status — v0.2.x in 0.2.7

The `v0.2.N` labels below are plan items, not crate versions. This is where each one stands in `0.2.7`.

| Item | State | Reality in 0.2.7 |
|------|-------|------------------|
| v0.2.1 | done | `extern "C"` declarations and `link_lib`; the ABI is the generated C's own. |
| v0.2.2 | done | `T *` / `mut T *`, pointer arithmetic, `nil`, `unsafe`. No pointer-to-pointer declarations; no cast syntax. Deferred beyond v0.2. |
| v0.2.3 | deferred | Opaque structs, `packed`, `align(N)`. `sizeof` / `alignof` deferred beyond v0.2. |
| v0.2.4 | done | `type F = fn (...)` typedefs usable as parameter and variable types; `unsafe` for deref and FFI; strings pass as `u8 *`. Still no way to obtain a function pointer value; deferred beyond v0.2. |
| v0.2.5 | deferred | `link_lib "SDL3"` and friends. `pkg-config` deferred beyond v0.2. |
| v0.2.6 | done | `compile_source`, `nitid-wasm` and the browser playground. |
| v0.2.7 | done | Bundled `sdl` package: lifecycle, window, renderer, texture, event, timing and GL-context wrappers. |
| v0.2.8 | done | Bundled `gfx.Canvas` with `set_pixel`, `get_pixel`, `fill`, `fill_rect`, `blit`, `present` and vsync. |
| v0.2.9 | done | Vendored glad 2.0.8 (compatibility profile 2.1) + `runtime/nitid/gl_shim.c`; `examples/gl_triangle.nt`. |
| v0.2.10 | partial | `gfx.Shader` loads vertex and fragment files and sets uniforms. Hot reload is explicitly deferred to `v0.5.7`. |
| v0.2.11 | done | Bundled flat `sdl`, `gl` and `gfx` packages, resolved from `NITID_STDLIB`, `stdlib/` or the embedded fallback. |
| v0.2.12 | done | Window, fire/plasma, input/vsync demo, GL triangle with file shaders and a mouse uniform, `assets/fire.gif` and `assets/gl-triangle.png`. |

### v0.1.0 — Module system

| #      | Feature                      | What’s involved                                                                              |
|--------|------------------------------|----------------------------------------------------------------------------------------------|
| v0.1.1 | File-level import resolution | `import Foo` → find package files, parse, merge into package symbol table.                   |
| v0.1.2 | Qualified access             | `Foo.someFunc()` — parse + sema against imported package.                                    |
| v0.1.3 | Import aliasing              | `import Foo as f` → `f.someFunc()`; aliases resolve to the real package before name mangling. |
| v0.1.4 | Multi-file compilation       | Dependency graph (DFS). One `.c` per source file; foreign prototypes; CMake lists all files. |
| v0.1.5 | Name conflict detection      | Duplicate symbols across imports → error (real package name, not alias). **Open**: `merge_contexts` is last-one-wins today (`src/lib.rs`). |
| v0.1.6 | Mangled C names for imports  | Prefix imported fns in C output (`Math_multiply`) to avoid flat-namespace clashes. Covered by `samples/package/v0.2.0-alias-mangling/`. |

**Exit criteria:** `import Math; Math.sqrt(16)` works across two `.nt` files. Two packages can export the same function
name without linker conflicts. Shipped for v0.1.1–v0.1.4 and v0.1.6; v0.1.5 is still open.

---

### v0.2.0 — FFI, raw memory & graphics

Goal: open a window, draw via **software framebuffer** and/or **OpenGL shaders**, pump events, link **SDL3**—without
drowning in boilerplate. Graphics is a first-class milestone, not a side quest. Shipped in `0.2.7` for the window,
framebuffer, input, vsync and GL paths; only shader hot reload remains open.

#### Language / compiler

| #      | Feature                          | What’s involved / what shipped in 0.2.7 |
|--------|----------------------------------|------------------------------------------|
| v0.2.1 | `extern "C"` / foreign functions | Done. Declarations in Nitid, calls emitted as C calls; the ABI is the generated C's. |
| v0.2.2 | Raw pointers                     | Done for one level: `T *` / `mut T *`, load/store under `unsafe`, arithmetic, `nil`. No pointer-to-pointer declarations; no cast syntax, though assigning one pointer type to another converts implicitly as in C. |
| v0.2.3 | Opaque types & layout            | Done: `opaque struct`, `packed`, `align(N)`; struct layout is C-compatible (declaration order preserved). `sizeof` / `alignof` are deliberately absent from the language — wrap the C macro in a shim when an FFI signature needs them. Rust-style `repr(C)` stays deferred. |
| v0.2.4 | C-compatible extras              | Done: string literals pass as `u8 *`; `type F = fn (...)` typedefs work as parameter and variable types; deref and FFI require `unsafe`. There is still no way to obtain a function pointer value. |
| v0.2.5 | Link flags / build glue          | Partial: `link_lib "SDL3"` and friends become CMake link entries. No `pkg-config`. A small C shim is supported and used (see v0.2.9). |
| v0.2.6 | Playground / compile to string   | Done in `0.2.6`: `compile_source` for embedders, `nitid-wasm` for the browser, playground under `playground/`. |

#### Graphics stack (SDL3 + SW framebuffer + OpenGL from day one)

| #       | Feature                            | What’s involved / what shipped in 0.2.7 |
|---------|------------------------------------|------------------------------------------|
| v0.2.7  | SDL3 bindings (minimal)            | Done: bundled `sdl` package wraps the entry points the demos need (`init`, window, renderer, texture, events, timing, GL context). `extern "C"` and raw pointers stay available. |
| v0.2.8  | Software framebuffer path          | Done: `gfx.Canvas` provides `set_pixel`, `get_pixel`, `fill`, `fill_rect`, `blit` and `present`; `examples/fire.nt` and `examples/gfx_input.nt` use them. |
| v0.2.9  | OpenGL path                        | Done: vendored **glad 2.0.8** (compatibility profile 2.1) under `runtime/3rd_party/glad/`, loaded by `runtime/nitid/gl_shim.c`. Clear, VBO, shader compile/link and draw are in `examples/gl_triangle.nt`. |
| v0.2.10 | Shader workflow                    | Partial: `gfx.Shader` loads GLSL from files and `glUniform*` sets uniforms. Hot reload is deferred to `v0.5.7`. |
| v0.2.11 | `std.ffi` + experimental `std.gfx` | Done as flat packages `sdl`, `gl` and `gfx` (no dotted imports). They resolve from `NITID_STDLIB`, `stdlib/` or the embedded fallback. |
| v0.2.12 | Killer examples                    | Done: window + clear, fire/plasma, input/vsync `gfx_input` demo, colored GL triangle with file shaders and a mouse uniform, and `assets/` GIF/PNG. |

**Design rules for v0.2**

- **Two visible layers:** flat `sdl.*` / `gl.*` packages (almost 1:1 C) and `gfx.*` (comfortable; `.raw()` always
  available). Both ship in `stdlib/`.
- **No GC; no hidden allocations in the render hot path.** Static buffers or bump/frame arenas are fine even before full
  RAII.
- **Manual resource management** is documented and expected (`SDL_DestroyWindow`, `glDelete*`, `free`, …).
- Bindings stay **minimal**—only what the examples need; grow driven by demos.

**Exit criteria (as met in 0.2.7):**

- A Nitid program links against **SDL3** and opens a window: `samples/sdl_window.nt`, `examples/fire.nt`.
- A **software-framebuffer** effect and an **OpenGL** shader demo both exist in-tree: `examples/fire.nt`,
  `examples/gfx_input.nt`, `examples/gl_triangle.nt`.
- Event loop works (quit, keyboard and mouse events are handled); vsync is available. Cleanup is explicit. No leak
  checker runs in CI yet.
- A dangling FFI mistake is still UB in `unsafe` paths; safe Nitid code does not call raw SDL/GL without `unsafe`.

**Explicitly deferred out of v0.2:** full RAII, borrow checker, rich `Result` ergonomics (can use error codes),
generics/traits, package manager, auto-bindgen.

---

### v0.3.0 — Memory safety

| #      | Feature                  | What’s involved                                                                                                     |
|--------|--------------------------|---------------------------------------------------------------------------------------------------------------------|
| v0.3.1 | Scoped allocation / RAII | `scope { ... }` or equivalent; drop at block exit; arenas with auto-cleanup.                                        |
| v0.3.2 | Safe reference types     | `ref T` (or `&T` / `&mut T` spelling TBD); borrow regions or ref-count as designed; checked deref where applicable. |
| v0.3.3 | Null prevention          | `T?` / Option—no deref without check (or `match` when available).                                                   |
| v0.3.4 | Buffer overflow checks   | All `a[i]` (and string index) through bounds checks; panic on violation.                                            |
| v0.3.5 | Graphics upgrade         | `Window`, `Shader`, `Texture`, GL objects with `drop`; frame arenas for per-frame data; keep unsafe escape hatches. |

**Exit criteria:** Dangling pointer or OOB in *safe* code → runtime panic (or compile-time rejection), not silent UB.
SDL/GL wrappers can be used mostly without manual destroy in the common path.

---

### v0.4.0 — Concurrency

| #      | Feature         | Approach                                                     |
|--------|-----------------|--------------------------------------------------------------|
| v0.4.1 | Thread spawn    | `spawn f(args)` → `pthread_create` (or platform equivalent). |
| v0.4.2 | Channels        | `chan<T>`, `send` / `recv`.                                  |
| v0.4.3 | Mutex / sync    | `mutex`, scoped locking.                                     |
| v0.4.4 | Race prevention | Borrow-style analysis and/or TSan-oriented codegen.          |

**Exit criteria:** Two threads communicate over a channel without data races. (Classic split: logic thread vs render
thread becomes expressible.)

---

### v0.5.0 — Standard library & polish

| #      | Feature             | Notes                                                                               |
|--------|---------------------|-------------------------------------------------------------------------------------|
| v0.5.1 | `match` / switch    | Pattern matching on enums and values.                                               |
| v0.5.2 | Stdlib: math        | Trig, log, pow.                                                                     |
| v0.5.3 | Stdlib: collections | Vec, HashMap, string builder.                                                       |
| v0.5.4 | Stdlib: io          | File read/write, networking basics.                                                 |
| v0.5.5 | Stdlib: cli         | Argument parsing.                                                                   |
| v0.5.6 | Match destructuring | Struct fields, enum variants.                                                       |
| v0.5.7 | Graphics polish     | Use `Result`, richer `gfx` (sprites, camera2D, mesh helpers) without hiding SDL/GL. Shader hot reload moved here from v0.2.10. |

---

### v0.6.0 — Tooling & ecosystem

| #      | Feature                      | What’s involved                                                         |
|--------|------------------------------|-------------------------------------------------------------------------|
| v0.6.1 | Package manager              | `nitid pkg`, versioned deps, registry later.                            |
| v0.6.2 | Real build system            | Replace ad-hoc link flags; multi-package projects.                      |
| v0.6.3 | C bindgen / `@cImport`-style | Generate bindings from headers; SDL3/Vulkan/etc. become cheap.          |
| v0.6.4 | Formatter and docs           | `nitid fmt`, `nitid doc`. The LSP is pulled forward out of this row; see Editor support below. |
| v0.6.5 | Optional backends            | Raylib/sokol as alternative “batteries” packages—not core requirements. |

---

### Editor support — syntax coloring shipped

Syntax coloring for `.nt` already ships, and it does not need the compiler to be finished:

| What                                                        | Where                                          |
|-------------------------------------------------------------|------------------------------------------------|
| TextMate grammar (`scopeName: source.nitid`) + manifest      | `editors/nitid-syntax/`                        |
| One folder accepted by both JetBrains IDEs and VS Code       | `editors/nitid-syntax/package.json`            |
| Install instructions for JetBrains IDEs / VS Code / Neovim  | `editors/README.md`                            |
| Drift guard: lexer vocabulary vs. grammar + manifest         | `tests/grammar.rs` + `KEYWORD_TABLE`           |
| Documented canonical extension                               | `specs/1.nitid-language-specs.md`              |

Install in IntelliJ via `Settings | Editor | TextMate Bundles` — no plugin needed. Machine-readable diagnostics
(`nitid check --json`) ship in `0.2.6`. The `nitid-ls` MVP, navigation and completion remain future work; the full
step list is in [IDE integration](IDE-integration.md).

---

### v0.7.0 — Nice to have

| #      | Feature               | What’s involved                                                          |
|--------|-----------------------|--------------------------------------------------------------------------|
| v0.7.1 | Struct tags           | Optional field metadata (`age: u8 "json:\"age\""`); reflection / CT API. |
| v0.7.2 | Embed file → variable | `go:embed`-style inclusion (shaders, assets).                            |
| v0.7.3 | I256 / U256 runtime   | Soft wide integers in C runtime.                                         |
| v0.7.4 | F8 / F16 runtime      | Soft or hardware `_Float16` wrappers.                                    |

---

### v1.0.0 — Stability

- Language + FFI layout rules spec frozen enough for external bindings. Decide once and for all whether `repr(C)` gets resurrected as an FFI-safety lint (rejected fields must be C-compatible) — default layout already matches C.
- Stdlib and `gfx`/`sdl`/`gl` packages versioned with compatibility promises.
- Documented unsafe obligations and panic model.

---

## Key architectural decisions

1. **Runtime library design** — grow from `nitid_string` / `nitid_array` toward umbrella `nitid_runtime.h` (`ref`,
   channels, mutex, …). Graphics stays **out** of the core runtime: link SDL3/GL as external deps.
2. **GL loading strategy — decided in 0.2.6:** vendored glad 2.0.8 (compatibility profile 2.1) under
   `runtime/3rd_party/glad/` plus the callable shim `runtime/nitid/gl_shim.c`, both copied into every build. Programs
   declare SDL3 entry points with `extern "C"`. The earlier “SDL2 first, SDL3 later” plan is superseded: SDL3 is the
   FFI target. Bundled `sdl` / `gl` wrappers landed in `0.2.7`.
3. **Unsafe model** — narrow and explicit: pointer deref, FFI calls, and aliasing tricks require `unsafe`; safe wrappers
   live in the bundled `gfx` package (`stdlib/gfx/`), with `samples/package/v0.2.10-gfx/` kept as the historical
   sketch.
4. **Error style pre-match** — SDL/GL examples may use `bool` + last-error or simple status enums until `Result`/`match`
   land.

---

## v0.2 delivery order (historical)

1. `extern "C"` + link flags + hello `SDL_Init` / `SDL_Quit` — done.
2. Opaque types + structs + event poll loop + window clear — done.
3. Software framebuffer present path + plasma/fire demo — done.
4. `SDL_GL_CreateContext` + GL function loading + triangle — done.
5. Shader from source + uniform time — done.
6. Thin `gfx` API on top; keep raw SDL/GL public — done in `0.2.7` as flat `sdl` / `gl` / `gfx` packages.
7. README gifs + “how to link on Linux/macOS/Windows” — GIF, screenshot and per-OS notes done.

---

## Non-goals (near term)

- Full Vulkan/Metal abstraction in core
- Qt-style UI frameworks
- Package registry before a package manager exists (three graphics demos are already in-tree)
- Hiding C interop behind a black box
- Running generated C inside the browser playground; it transpiles, it does not execute
