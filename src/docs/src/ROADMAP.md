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

## Versioning

The crate version and the language version are the same number. `Cargo.toml` is authoritative and `nitid --version`
reports it; a release may close several roadmap items at once.

Roadmap item IDs (`MOD-1`, `FFI-7`, `STD-7`, …) are stable feature labels, not versions. They name work, not releases.

**North Star (intermediate, met):** the plan was to write a small demo (plasma / fire / GL triangle + shaders) in
roughly 100–150 lines—low-level and explicit, with minimal boilerplate—Amiga-era C energy, modern tooling. Both
halves exist: `examples/fire.nt` is 151 lines, `samples/sdl_plasma.nt` is the plasma variant.

**Note on resources:** Before the MEM milestone, resource lifetime is **manual and explicit** (`SDL_Destroy*`, `free`, etc.). RAII /
safe references land in the MEM milestone and upgrade the graphics layer; they do not block the first demos.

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

### Release status — FFI milestone in 0.2.7

The item IDs below are feature labels, not crate or language versions. This is where each one stands in release `0.2.7`.

| Item | State | Reality in 0.2.7 |
|------|-------|------------------|
| FFI-1 | done | `extern "C"` declarations and `link_lib`; the ABI is the generated C's own. |
| FFI-2 | done | `T *` / `mut T *`, pointer arithmetic, `nil`, `unsafe`. No pointer-to-pointer declarations; no cast syntax. Deferred beyond the FFI milestone. |
| FFI-3 | deferred | Opaque structs, `packed`, `align(N)`. `sizeof` / `alignof` deferred beyond the FFI milestone. |
| FFI-4 | done | `type F = fn (...)` typedefs usable as parameter and variable types; `unsafe` for deref and FFI; strings pass as `u8 *`. Still no way to obtain a function pointer value; deferred beyond the FFI milestone. |
| FFI-5 | deferred | `link_lib "SDL3"` and friends. `pkg-config` deferred beyond the FFI milestone. |
| FFI-6 | done | `compile_source`, `nitid-wasm` and the browser playground. |
| FFI-7 | done | Bundled `sdl` package: lifecycle, window, renderer, texture, event, timing and GL-context wrappers. |
| FFI-8 | done | Bundled `gfx.Canvas` with `set_pixel`, `get_pixel`, `fill`, `fill_rect`, `blit`, `present` and vsync. |
| FFI-9 | done | Vendored glad 2.0.8 (compatibility profile 2.1) + `runtime/nitid/gl_shim.c`; `examples/gl_triangle.nt`. |
| FFI-10 | partial | `gfx.Shader` loads vertex and fragment files and sets uniforms. Hot reload is explicitly deferred to `STD-7`. |
| FFI-11 | done | Bundled flat `sdl`, `gl` and `gfx` packages, resolved from `NITID_STDLIB`, `stdlib/` or the embedded fallback. |
| FFI-12 | done | Window, fire/plasma, input/vsync demo, GL triangle with file shaders and a mouse uniform, `assets/fire.gif` and `assets/gl-triangle.png`. |

### MOD — Module system

| ID     | Feature                      | What’s involved                                                                              |
|--------|------------------------------|----------------------------------------------------------------------------------------------|
| MOD-1 | File-level import resolution | `import Foo` → find package files, parse, merge into package symbol table.                   |
| MOD-2 | Qualified access             | `Foo.someFunc()` — parse + sema against imported package.                                    |
| MOD-3 | Import aliasing              | `import Foo as f` → `f.someFunc()`; aliases resolve to the real package before name mangling. |
| MOD-4 | Multi-file compilation       | Dependency graph (DFS). One `.c` per source file; foreign prototypes; CMake lists all files. |
| MOD-5 | Name conflict detection      | Duplicate symbols across imports → error (real package name, not alias). **Open**: `merge_contexts` is last-one-wins today (`src/lib.rs`). |
| MOD-6 | Mangled C names for imports  | Prefix imported fns in C output (`Math_multiply`) to avoid flat-namespace clashes. Covered by `samples/package/v0.2.0-alias-mangling/`. |

**Exit criteria:** `import Math; Math.sqrt(16)` works across two `.nt` files. Two packages can export the same function
name without linker conflicts. Shipped for MOD-1–MOD-4 and MOD-6; MOD-5 is still open.

---

### FFI — FFI, raw memory & graphics

Goal: open a window, draw via **software framebuffer** and/or **OpenGL shaders**, pump events, link **SDL3**—without
drowning in boilerplate. Graphics is a first-class milestone, not a side quest. Shipped in `0.2.7` for the window,
framebuffer, input, vsync and GL paths; only shader hot reload remains open.

#### Language / compiler

| ID     | Feature                          | What’s involved / what shipped in 0.2.7 |
|--------|----------------------------------|------------------------------------------|
| FFI-1 | `extern "C"` / foreign functions | Done. Declarations in Nitid, calls emitted as C calls; the ABI is the generated C's. |
| FFI-2 | Raw pointers                     | Done for one level: `T *` / `mut T *`, load/store under `unsafe`, arithmetic, `nil`. No pointer-to-pointer declarations; no cast syntax, though assigning one pointer type to another converts implicitly as in C. |
| FFI-3 | Opaque types & layout            | Done: `opaque struct`, `packed`, `align(N)`; struct layout is C-compatible (declaration order preserved). `sizeof` / `alignof` are deliberately absent from the language — wrap the C macro in a shim when an FFI signature needs them. Rust-style `repr(C)` stays deferred. |
| FFI-4 | C-compatible extras              | Done: string literals pass as `u8 *`; `type F = fn (...)` typedefs work as parameter and variable types; deref and FFI require `unsafe`. There is still no way to obtain a function pointer value. |
| FFI-5 | Link flags / build glue          | Partial: `link_lib "SDL3"` and friends become CMake link entries. No `pkg-config`. A small C shim is supported and used (see FFI-9). |
| FFI-6 | Playground / compile to string   | Done in `0.2.6`: `compile_source` for embedders, `nitid-wasm` for the browser, playground under `playground/`. |

#### Graphics stack (SDL3 + SW framebuffer + OpenGL from day one)

| ID      | Feature                            | What’s involved / what shipped in 0.2.7 |
|---------|------------------------------------|------------------------------------------|
| FFI-7  | SDL3 bindings (minimal)            | Done: bundled `sdl` package wraps the entry points the demos need (`init`, window, renderer, texture, events, timing, GL context). `extern "C"` and raw pointers stay available. |
| FFI-8  | Software framebuffer path          | Done: `gfx.Canvas` provides `set_pixel`, `get_pixel`, `fill`, `fill_rect`, `blit` and `present`; `examples/fire.nt` and `examples/gfx_input.nt` use them. |
| FFI-9  | OpenGL path                        | Done: vendored **glad 2.0.8** (compatibility profile 2.1) under `runtime/3rd_party/glad/`, loaded by `runtime/nitid/gl_shim.c`. Clear, VBO, shader compile/link and draw are in `examples/gl_triangle.nt`. |
| FFI-10 | Shader workflow                    | Partial: `gfx.Shader` loads GLSL from files and `glUniform*` sets uniforms. Hot reload is deferred to `STD-7`. |
| FFI-11 | `std.ffi` + experimental `std.gfx` | Done as flat packages `sdl`, `gl` and `gfx` (no dotted imports). They resolve from `NITID_STDLIB`, `stdlib/` or the embedded fallback. |
| FFI-12 | Killer examples                    | Done: window + clear, fire/plasma, input/vsync `gfx_input` demo, colored GL triangle with file shaders and a mouse uniform, and `assets/` GIF/PNG. |

**Design rules for the FFI milestone**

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

**Explicitly deferred out of the FFI milestone:** full RAII, borrow checker, rich `Result` ergonomics (can use error codes),
generics/traits, package manager, auto-bindgen.

---

### MEM — Memory safety

| ID     | Feature                  | What’s involved                                                                                                     |
|--------|--------------------------|---------------------------------------------------------------------------------------------------------------------|
| MEM-1 | Scoped allocation / RAII | Done: `impl T { fn drop { ... } }` runs at block exit in reverse declaration order; `return`, `break` and `continue` clean up the scopes they leave. Locals only — parameters, `self`, loop element copies and C-style `for` initializers are not dropped. No `scope` keyword; the frame arena arrives with MEM-5 (`gfx.Arena`). |
| MEM-2 | Safe reference types     | `ref T` (or `&T` / `&mut T` spelling TBD); borrow regions or ref-count as designed; checked deref where applicable. |
| MEM-3 | Null prevention          | `T?` / Option—no deref without check (or `match` when available).                                                   |
| MEM-4 | Buffer overflow checks   | All `a[i]` (and string index) through bounds checks; panic on violation.                                            |
| MEM-5 | Graphics upgrade         | Done: `gfx.Window`, `gfx.Canvas`, `gfx.Shader`, `gfx.Texture`, `gfx.Buffer`, `gfx.VertexArray`, `gfx.GLTexture` and `gfx.Framebuffer` own their handle and delete it from `drop`; locals with a destructor are zero-initialised, so a failed constructor is safe. `gfx.Arena` is a chunked frame arena (`init` / `alloc` / `reset`) that reclaims per-frame memory in one call. `.raw()` / `raw()` accessors and the raw `sdl.*` / `gl.*` packages stay available. |

**Exit criteria:** Dangling pointer or OOB in *safe* code → runtime panic (or compile-time rejection), not silent UB.
SDL/GL wrappers can be used mostly without manual destroy in the common path.

---

### CON — Concurrency

| ID     | Feature         | Approach                                                     |
|--------|-----------------|--------------------------------------------------------------|
| CON-1 | Thread spawn    | `spawn f(args)` → `pthread_create` (or platform equivalent). |
| CON-2 | Channels        | `chan<T>`, `send` / `recv`.                                  |
| CON-3 | Mutex / sync    | `mutex`, scoped locking.                                     |
| CON-4 | Race prevention | Borrow-style analysis and/or TSan-oriented codegen.          |

**Exit criteria:** Two threads communicate over a channel without data races. (Classic split: logic thread vs render
thread becomes expressible.)

---

### STD — Standard library & polish

| ID     | Feature             | Notes                                                                               |
|--------|---------------------|-------------------------------------------------------------------------------------|
| STD-1 | `match` / switch    | Pattern matching on enums and values.                                               |
| STD-2 | Stdlib: math        | Trig, log, pow.                                                                     |
| STD-3 | Stdlib: collections | Vec, HashMap, string builder.                                                       |
| STD-4 | Stdlib: io          | File read/write, networking basics.                                                 |
| STD-5 | Stdlib: cli         | Argument parsing.                                                                   |
| STD-6 | Match destructuring | Struct fields, enum variants.                                                       |
| STD-7 | Graphics polish     | Use `Result`, richer `gfx` (sprites, camera2D, mesh helpers) without hiding SDL/GL. Shader hot reload moved here from FFI-10. |

---

### TOOL — Tooling & ecosystem

| ID     | Feature                      | What’s involved                                                         |
|--------|------------------------------|-------------------------------------------------------------------------|
| TOOL-1 | Package manager              | `nitid pkg`, versioned deps, registry later.                            |
| TOOL-2 | Real build system            | Replace ad-hoc link flags; multi-package projects.                      |
| TOOL-3 | C bindgen / `@cImport`-style | Generate bindings from headers; SDL3/Vulkan/etc. become cheap.          |
| TOOL-4 | Formatter and docs           | `nitid fmt`, `nitid doc`. The LSP is pulled forward out of this row; see Editor support below. |
| TOOL-5 | Optional backends            | Raylib/sokol as alternative “batteries” packages—not core requirements. |
| TOOL-6 | Pretty-print generated C     | Done: the emitter indents by block depth, uses two-space struct/enum bodies and normalises blank lines and trailing whitespace. Optional `--format-c[=STYLE]` runs `clang-format` over generated `.c`/`.h` only (never vendored glad or `runtime/nitid/`); `.clang-format` pins the style, `NITID_CLANG_FORMAT` overrides the binary, and a missing binary warns instead of failing. |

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

### NICE — Nice to have

| ID     | Feature               | What’s involved                                                          |
|--------|-----------------------|--------------------------------------------------------------------------|
| NICE-1 | Struct tags           | Optional field metadata (`age: u8 "json:\"age\""`); reflection / CT API. |
| NICE-2 | Embed file → variable | `go:embed`-style inclusion (shaders, assets).                            |
| NICE-3 | I256 / U256 runtime   | Soft wide integers in C runtime.                                         |
| NICE-4 | F8 / F16 runtime      | Soft or hardware `_Float16` wrappers.                                    |

---

### STABLE — Stability (1.0)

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
   FFI target. Bundled `sdl` / `gl` wrappers landed in `0.2.7`. GL 3.0 objects (vertex arrays, framebuffers) are not in
   the 2.1 glad table, so the shim loads those entry points directly with `SDL_GL_GetProcAddress` (ARB/EXT fallbacks)
   and no-ops when the context does not expose them.
3. **Unsafe model** — narrow and explicit: pointer deref, FFI calls, and aliasing tricks require `unsafe`; safe wrappers
   live in the bundled `gfx` package (`stdlib/gfx/`), with `samples/package/v0.2.10-gfx/` kept as the historical
   sketch.
4. **Error style pre-match** — SDL/GL examples may use `bool` + last-error or simple status enums until `Result`/`match`
   land.

---

## Non-goals (near term)

- Full Vulkan/Metal abstraction in core
- Qt-style UI frameworks
- Package registry before a package manager exists (three graphics demos are already in-tree)
- Hiding C interop behind a black box
- Running generated C inside the browser playground; it transpiles, it does not execute
