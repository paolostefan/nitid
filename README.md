# Nitid

[![CI](https://github.com/paolostefan/nitid/actions/workflows/ci.yml/badge.svg)](https://github.com/paolostefan/nitid/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/nitid.svg)](https://crates.io/crates/nitid)
[![docs](https://img.shields.io/badge/docs-mdBook-blue)](https://paolostefan.github.io/nitid/)
[![license](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

**Nitid is a C-derived language that transpiles to readable C.** It keeps C's performance model and FFI story, and
adds packages, UTF strings, arrays with bounds information, structs with methods, and strict rules against implicit
casts and uninitialized variables.

[Try it in the browser](https://paolostefan.github.io/nitid/playground/) ·
[Documentation](https://paolostefan.github.io/nitid/) ·
[Examples](examples/) ·
[Roadmap](https://paolostefan.github.io/nitid/ROADMAP.html)

![The Nitid fire demo, rendered with SDL3](assets/fire.gif)

## Install

```bash
cargo install nitid
```

From a checkout:

```bash
git clone https://github.com/paolostefan/nitid
cd nitid
cargo install --path .
```

Then:

```bash
nitid hello.nt          # transpile to c_src/hello.c + CMakeLists.txt
nitid check hello.nt    # type-check only, no C emitted
nitid hello.nt --run    # transpile, build with CMake, run
nitid hello.nt --format-c   # pretty-print the generated C with clang-format
```

Rust 1.88 or newer is needed to build the transpiler. `--run` additionally needs CMake and a C compiler.
`--format-c` uses `clang-format` when it is installed; without it the compiler warns and keeps the emitter's
own layout. Pass a style with `--format-c=LLVM`, or point `NITID_CLANG_FORMAT` at a specific binary.

## Hello, Nitid

```nitid
println("Hello, world!");
```

Top-level statements are wrapped in an implicit `main`, so a one-line file is a complete program. The generated C is
plain and short:

```c
int main(void) {
    printf("Hello, world!\n");
    return 0;
}
```

A fuller example:

```nitid
struct Circle {
  color: string;
  radius: f32;
};

impl Circle {
  fn area() -> f32 {
    return 3.14159 * self.radius * self.radius;
  }
}

c := Circle{ color: "red", radius: 1.5 };
println(c.color);
printf("area: %f\n", c.area());
```

## What Nitid gives you

- **Packages and imports** — `package main;` and `import gfx as g;` instead of `#include`. The bundled `sdl`, `gl` and
  `gfx` packages ship with the compiler.
- **A real type system** — fixed-width integers (`i8`–`i128`, `u8`–`u128`), `f32`/`f64`, `bool`, UTF-8/16/32 strings.
- **No implicit casts, no uninitialized variables** — both are compile errors, with a hint.
- **UTF-8 strings by default** — concatenation, comparison, code-point indexing, `string16`/`string32` for the rest.
- **Arrays that know their size** — fixed and dynamic, negative indexing, bounds-checked runtime helpers.
- **Structs, enums, methods** — `impl`, `self`, C-ABI field order, `packed` and `align(N)`.
- **Deterministic cleanup** — `impl T { fn drop { … } }` runs at scope exit, in reverse declaration order. The bundled
  `gfx` types own their SDL/GL handles, and `gfx.Arena` reclaims per-frame allocations with one `reset()`.
- **Explicit pointers** — `T *`, `mut T *`; dereference and FFI live behind `unsafe`.
- **Multiple return values** — `a, b := f()`.
- **C interop** — `extern "C"` declarations and `link_lib`, used by the SDL3 and OpenGL examples.
- **Readable C output** — indented by block depth; `--format-c` runs `clang-format` when you want it aligned.

These are goals, not finished guarantees: memory management and race-condition prevention are still on the roadmap.
See the [roadmap](https://paolostefan.github.io/nitid/ROADMAP.html) for what is done and what is planned.

## Examples

| File | What it shows |
|------|---------------|
| [`examples/hello.nt`](examples/hello.nt) | top-level `main`, loops, `printf` |
| [`examples/fire.nt`](examples/fire.nt) | CPU fire through `gfx.Canvas`, LCG noise, SDL3 streaming texture |
| [`examples/gfx_input.nt`](examples/gfx_input.nt) | `fill`, `fill_rect`, `blit`, keyboard, mouse and vsync |
| [`examples/gl_triangle.nt`](examples/gl_triangle.nt) | OpenGL 2.1, shaders loaded from files, vsync, mouse uniform, RAII `drop` |

```bash
cargo run -- examples/fire.nt --run          # SDL3 needed
cargo run -- examples/gfx_input.nt --run     # SDL3 needed
cargo run -- examples/gl_triangle.nt --run   # SDL3 + OpenGL needed
```

On Linux install the SDL3 development package first (for example `libsdl3-dev` or your distribution's equivalent).
On macOS use `brew install sdl3`. On Windows point CMake at an SDL3 SDK; the generated `CMakeLists.txt` links the
`SDL3` target by name.

![Gradient triangle rendered with OpenGL](assets/gl-triangle.png)

## Playground

The [browser playground](https://paolostefan.github.io/nitid/playground/) runs the real compiler compiled to
WebAssembly: edit Nitid on the left, read the generated C and `CMakeLists.txt` on the right. It transpiles only — it
does not execute the C. Build it locally with:

```bash
cd playground
npm install
npm run dev
```

## Documentation

The language book and the Rust API reference are published at
[paolostefan.github.io/nitid](https://paolostefan.github.io/nitid/). To build them locally:

```bash
make        # Rust API docs + language book
make book   # language book only (fast, for prose edits)
make serve  # serve the site at http://localhost:8000
```

`AGENTS.md` documents the internals: pipeline invariants, file map, and how to add a language feature.

## Editor support

Nitid source files use the `.nt` extension. Syntax highlighting (coloring only, no analysis) ships in
[`editors/`](editors/README.md):

- **IntelliJ IDEA / CLion / RustRover / WebStorm:** `Settings | Editor | TextMate Bundles` → `+` → pick
  `editors/nitid-syntax`.
- **VS Code:** `Ctrl+Shift+P` → **Extensions: Install from Location…** → pick `editors/nitid-syntax`.

The TextMate grammar mirrors the lexer's vocabulary; `tests/grammar.rs` fails the build when they drift apart.
Diagnostics, goto definition and completion arrive with the language server — see
[IDE integration](src/docs/src/IDE-integration.md).

## Testing

The compiler is a library, so tests call the pipeline directly instead of shelling out.

```bash
cargo test --no-fail-fast     # every Rust suite
cargo test -p nitid-wasm      # WASM binding tests
cargo test --test valid       # every samples/*.nt compiles
cargo test --test errors      # every samples/errors/*.nt fails as documented
cargo test --test examples    # every examples/*.nt compiles
```

The C runtime has its own suite:

```bash
cmake -S runtime -B runtime/build -DBUILD_TESTS=ON
cmake --build runtime/build
./runtime/build/tests/nitid_runtime_tests
```

CI runs all of the above, builds the wasm package and deploys the docs. See
[`.github/workflows/ci.yml`](.github/workflows/ci.yml) and [CONTRIBUTING.md](CONTRIBUTING.md).

## License

MIT. See [LICENSE](LICENSE).
