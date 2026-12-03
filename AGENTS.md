# AGENTS.md — working on Nitid

Nitid is **both** a language and its transpiler: a Rust crate that reads `.nt` sources and emits C, plus a small C
runtime library (`runtime/`) that the generated C links against. There is no interpreter and no IR — every feature
touches the four pipeline phases directly.

When something is unclear, the docs are authoritative and hand-maintained: `README.md` (goals + status tables),
`src/docs/src/specs/*` (language spec), `src/docs/src/ROADMAP.md` (planned work), `src/docs/src/how-it-works.md`
and `file-by-file.md` (internals).

`src/docs/src/ROADMAP.md` is the source of truth for milestone scope and order. Implement roadmap items in ID order,
keep their state accurate as work lands, and do not pull later-milestone work forward without asking.

## Commands

```bash
cargo build                                  # debug binary at target/debug/nitid
cargo run -- samples/hello.nt                # transpile -> c_src/
cargo run -- samples/hello.nt --emit-c       # print generated C to stdout
cargo run -- samples/hello.nt --run          # transpile, cmake build, execute
cargo run -- samples/hello.nt --c-dir out    # custom output dir
cargo run -- check samples/hello.nt          # type-check, no C emitted (--json for machines)

cargo test -p nitid-wasm                     # native tests for the WASM bindings
npx wasm-pack build wasm --target web --release --out-dir pkg   # browser playground bindings

cd playground && npm install && npm run dev   # playground on :5173 (rebuilds wasm + examples)
cd playground && npm run build                # writes docs/playground, published with the book

cargo test                                   # all Rust tests
cargo test --test valid                      # samples/*.nt must compile
cargo test --test errors                     # samples/errors/*.nt must fail as documented
cargo test --test packages                   # multi-file package/module behaviour
cargo test --test stdlib                     # bundled sdl/gl/gfx packages and embedded fallback
cargo test --test grammar                    # lexer vocabulary vs. editor TextMate grammar
cargo test --test examples                   # examples/*.nt gallery programs compile
cargo test --no-fail-fast                    # run every suite even if one fails

cmake -S runtime -B runtime/build -DBUILD_TESTS=ON && cmake --build runtime/build
./runtime/build/tests/nitid_runtime_tests   # C unit tests for nitid_string/array/string16/string32

make book                                    # docs: mdbook build only (~4 files change; use while editing prose)
make                                         # docs: cargo doc + mdbook build (rewrites all of docs/api/)
make watch                                   # docs: mdbook serve with live reload
```

CLI flags: `--c-dir <dir>` (default `c_src`), `--emit-c`, `--format-c[=style]` (optional `clang-format` post-pass),
`--run`, `--cc <compiler>`, `-o <binary>`.
Subcommand: `nitid check <files>... [--json]` type-checks without emitting C; `--json` prints one object with a
`diagnostics` array (start position only, no end span yet). Diagnostics render through `src/main.rs`.

`c_src/`, `target/`, `tmp/`, `runtime/*/build*` are gitignored generated output. `docs/` is **committed** generated
output — rerun `make book` when you change anything under `src/docs/`. `docs/api/` is the exception: gitignored,
because rustdoc renames its search-index chunks on every run.

## Layout

| Path | Role |
|------|------|
| `src/lexer.rs` | Source text → `Vec<Token>`. `TokenKind`, `Span`, `KEYWORD_TABLE`, `TYPES`. |
| `src/parser.rs` | Tokens → AST. Recursive descent; one function per grammar level. |
| `src/ast.rs` | `Program`, `Decl`, `Stmt`, `Expr`, `Span`, … shared by phases 2–4. |
| `src/types.rs` | `Type` enum + C type mapping (`c_str()`), array/pointer wrappers. |
| `src/sema.rs` | Scopes, type inference (`infer_expr_type` + `InferCtx`), type checks, diagnostics. |
| `src/codegen.rs` | AST → C. `generate`, `generate_c`, `emit_cmake`. |
| `src/diagnostic.rs` | `Diagnostic { phase, span, message }` + `Phase` — **the** error currency. |
| `src/lib.rs` | Public API: `compile()`, `compile_source()`, `parse_file`, `parse_package_dir`, `load_imports`, `PackageContext`. Import resolution, symbol merging, C name mangling. |
| `src/main.rs` | clap CLI; orchestrates pipeline, copies `runtime/*.{c,h}` into the output dir, writes `CMakeLists.txt`, optional `--run`. |
| `runtime/` | C runtime: `types.h`, `string.{c,h}`, `string16.*`, `string32.*`, `array.*`, `gl_shim.c`, `sdl_event.c`, plus `tests/`. |
| `stdlib/` | Bundled flat packages `sdl/`, `gl/`, `gfx/`; also embedded in `src/stdlib.rs` for installed binaries. |
| `samples/` | `.nt` corpus = test input. `samples/errors/` = expected failures. `samples/package/` = module-system cases. |
| `examples/` | Runnable gallery programs shown in the README (hello, fire, gfx_input, gl_triangle); compiled by `tests/examples.rs`. |
| `assets/` | README images (fire GIF, GL screenshot); excluded from the crate archive. |
| `tests/` | `valid.rs`, `errors.rs`, `packages.rs`, `grammar.rs`, `in_memory.rs`, `playground.rs`, `examples.rs`, `stdlib.rs`, `common/mod.rs` helpers. |
| `wasm/` | `nitid-wasm` crate: `transpile(source) -> JSON` over `compile_source`, used by the playground. Workspace member. |
| `playground/` | Vite + CodeMirror 6 playground. Output goes to `docs/playground/`; examples are generated from `samples/`. |
| `editors/nitid-syntax/` | TextMate grammar (`source.nitid`) + `package.json` for JetBrains/VS Code. |
| `src/docs/` | mdBook sources; `src/docs/src/SUMMARY.md` defines the page order. |

## Pipeline invariants

`nitid::compile(path, content, c_src_dir) -> Result<(Program, Vec<CFile>, String), Diagnostic>` runs
**lex → parse → import resolution → sema → codegen**. Tests call it directly; never shell out.
`nitid::compile_source(path, content)` runs the same pipeline minus import resolution and never touches the filesystem;
it rejects `import` with an import-phase diagnostic. That is the entry point for the WASM playground
(`wasm/src/lib.rs`, crate `nitid-wasm`; it serializes to JSON for the browser).

- **Errors are `Diagnostic`, never `String`.** Every phase returns `Diagnostic::new(Phase::…, Span, msg)`. The phase
  drives the `In <phase> phase` prefix. Tests match on `Diagnostic::message` only (not the `Display` form), so keep
  messages stable or update the sample headers.
- **Codegen must not fail.** `lib.rs:451` does `generate(...).expect("codegen does not fail")`. Emit diagnostics from
  lex/parse/sema instead; keep codegen total.
- **Keywords live in exactly one table.** Add a reserved word to `KEYWORD_TABLE` (`lexer.rs`), to
  `editors/nitid-syntax/syntaxes/nitid.tmLanguage.json` and to `playground/src/vocabulary.json`; `tests/grammar.rs`
  and `tests/playground.rs` fail the build otherwise. Same for new builtin types in `lexer::TYPES` (note:
  `lexer::TYPES` is narrower than `types::Type` — no `i256/u256/f8/f16`, they are not lexable yet).
- **Bundled packages resolve after local packages.** `resolve_package_dir` searches sibling, parent, `NITID_STDLIB`,
  `stdlib/`, then the embedded table in `src/stdlib.rs` materialised into the temp directory.
- **Module/import logic is in `lib.rs`, not `sema.rs`.** `resolve_package_dir` follows the search order above;
  `load_imports` does DFS with cycle detection; `build_package_context` /
  `merge_contexts` flatten a package into `PackageContext` (functions/structs/enums); imported C symbols are mangled
  `Pkg_func` (`lib.rs:435`). Codegen learns about imports through `package_names` + `foreign_sigs`.
- **Multi-return** is desugared in codegen to trailing `*res0, *res1` out-params; only works in `a, b := f()` form,
  not as a sub-expression (known gap).
- **Type inference lives in `sema.rs` only.** `infer_expr_type` is a free function fed by `InferCtx` (immutable
  tables: `struct_defs`, `struct_methods`, `enum_defs`, `enum_members`, `fn_sigs_map`, `package_functions`);
  `Sema::infer_expr_type` is a thin wrapper over it. For `:=` it writes the inferred type back into `VarDecl.typ`, so
  codegen emits declarations from the annotated AST instead of guessing. `codegen::infer_init_type` survives only for
  array-literal element sizing and `Expr::DeclAssign` in expression position — do not extend it; fix the AST instead.
- **`main` is special**: the parser wraps dangling top-level statements in an implicit `fn main`; codegen forces the
  C `int main(void)` signature; `main.rs` rejects dangling code in more than one input file.
- Struct layout is already C-ABI (declaration order preserved); `packed` / `align(N)` emit accordingly.

## Adding a language feature

Touch these, in order — the feature is not done until the sample compiles:

1. `src/lexer.rs` — new `TokenKind` variant, `KEYWORD_TABLE` entry if reserved, lexing rule, `TYPES` if a type name.
2. `src/ast.rs` — node in `Expr` / `Stmt` / `Decl`, carrying a real `Span`.
3. `src/parser.rs` — parse function; wire it into the `parse_or → … → parse_primary` chain so precedence is correct,
   and into `parse_stmt` lookahead if it changes statement shape.
4. `src/sema.rs` — type inference for the new expression in `infer_expr_type` (thread anything new through
   `InferCtx`), scope/name checks, new `Diagnostic` on misuse.
5. `src/codegen.rs` — emit C; extend `types.rs` `c_str()` if a new C mapping is needed; update `emit_cmake` only if a
   new runtime source file must be compiled in. Declarations arrive already typed in `VarDecl.typ` — do not add a
   second inference path.
6. `runtime/` — add the C type/functions if the feature needs runtime support; export it in `runtime/CMakeLists.txt`
   and copy it in `main.rs`; add `runtime/tests/test_nitid_*.c` coverage.
7. `editors/nitid-syntax/…/nitid.tmLanguage.json` — highlighting for new keywords/types/builtins.
8. `src/docs/src/specs/*` (+ `SUMMARY.md` if a new chapter) and the README status tables.
9. `samples/<feature>.nt` (must compile) and, for rejections, `samples/errors/<case>.nt` with a header.

## Tests are the sample corpus

Nothing in `samples/` is hardcoded — the suites **discover** files by scanning directories.

- `samples/*.nt` — must compile cleanly (`tests/valid.rs`, via `common::run_ok_batch`).
- `samples/errors/*.nt` — must **fail**; declare how, in a comment header:
  ```nitid
  // expect: <exact message>          // message must equal this
  // expect-contains: <substring>     // message must contain this (use when text embeds paths/lines)
  // error raised in src/sema.rs:179  // documentation only, not asserted
  ```
  First matching header line wins; no header means "any error is acceptable".
- `samples/package/<feature>/main.nt` — multi-file cases; directory names keep their historical labels
  (`v0.1.1-basic-import/`, …) while roadmap IDs use `MOD-n` / `FFI-n`. Some package tests are inline in
  `tests/packages.rs` and need no sample.

`examples/` is a second corpus with its own test (`tests/examples.rs`); it is the gallery, not test input.

**No known pre-existing failures.** Every suite passes: valid, errors, packages, grammar, in_memory, playground,
examples and the CLI unit tests. If `cargo test` fails, assume you broke it.

## Nitid language cheat sheet

Enough to read and write samples without reading every spec chapter:

```nitid
package main;                       // first code line of a file; also the CMake project name
import Bubble as b;                 // resolves to a ./Bubble/ directory of .nt files; b.func()

fn f(int a, b, string s) -> (i32, i32) {   // grouped params, multi-return
  return a, a * 2;                        // -> C out-params
}
fn noParens { }                        // parens optional when there are no params

a, b := f(14, "x");                   // only multi-assign form that works
v := 42;                              // := infers the type
int w = 5; w = 6;                     // declared assignment

for (i : arr) { }                    // range; for (idx, item : arr) with index; for (init; cond; step) C-style
arr[-1]                               // negative indexing counts from the end
arr.resize(200); arr.size()          // u64; `fixed` arrays are non-resizable

struct Circle { color: string; radius: f32; };   // `name: type;` order
impl Circle { fn area() -> f32 { return self.radius * self.radius; } };
c := Circle{ color: "red", radius: 1.5 };        // methods desugar to Circle_area(&c)

enum Mode : u8 { NONE, READ, WRITE };           // untyped enum == i32; compile-time overflow checks

s := "hi"; s + s; s[0];             // UTF-8 string; + concatenates, == compares, [] yields a u32 codepoint
"&x"                                 // address-of; `mut *p` / `mutable T *p` for writable pointers
unsafe { *p = 1; }                   // deref and FFI calls require unsafe
extern "C" fn SDL_Init(u32) -> int; // FFI declaration; `nil` maps to NULL
println(s); printf("%d\n", 1);       // the only builtins
```

Spec chapters: `1` syntax + EBNF, `2` functions, `3` arrays, `4` structs, `5` enums, `6` strings/Unicode,
`20` packages, `21` module layout rules, `30` builtins. Sections marked 📝 are drafts — do not implement against them
as if they were settled.

## Teaching workspace (`tmp/`)

A self-contained course lives in the gitignored `tmp/` directory. It is **uncommitted by design**: never stage,
commit, or clean it, and never treat its absence as an error. When the user invokes the `teach` skill, read these
first instead of asking for context:

| Path | Role |
|------|------|
| `tmp/MISSION.md` | Course goal, success criteria, learner constraints. |
| `tmp/NOTES.md` | Running state: what is done, what is next, verified facts, environment quirks. Read the newest bullets first. |
| `tmp/RESOURCES.md` | Primary sources per topic. |
| `tmp/lessons/` | Numbered, self-contained HTML lessons: `NNNN-slug.html`. |
| `tmp/reference/` | HTML reference cards linked from lessons. |
| `tmp/learning-records/` | Short `NNNN-slug.md` records of demonstrated knowledge, per the teach skill format. |
| `tmp/assets/` | Shared `style.css` and helper scripts. |
| `tmp/labs/` | Starter projects the user extends. |

Rules for authoring lessons:

- Next lesson number = highest existing `tmp/lessons/NNNN-*.html` + 1. Lessons currently run to **46**
  (`0046-mixed-width-arithmetic.html`), so the next one is **47**.
- Every lesson links `../assets/style.css`, opens with `<span class="lesson-number">Lesson N of M · Track</span>`,
  and ends with: checkpoint callout, quiz, primary source, nav to previous/next lesson and a reference card, plus
  `<em>Stuck? Ask the agent — your teacher knows the codebase.</em>`.
- When adding lessons, update `M` in every lesson header (`of 46` → `of 47`), and add the next-lesson link to the
  previous lesson's nav. Keep the chain contiguous.
- Update `tmp/NOTES.md` after each authored lesson, and write a learning record when the user demonstrates a new
  capability.
- Verify every code snippet before teaching it: copy the repo to a detached worktree under `/tmp/opencode/` and
  build there. Do not leave teaching experiments in the user's tree.
- During teaching the **user writes the code**. Author lesson material only; do not edit `src/` or `samples/`
  unless the user explicitly asks you to implement a feature. Code shown in lessons may target files the user
  will change, but the change itself belongs to them.

## Conventions

- **Rust style is mixed and intentional**: 4-space (rustfmt default) in `ast.rs`, `lexer.rs`, `lib.rs`, `main.rs`,
  `types.rs`, `tests/common/mod.rs`, `tests/errors.rs`, `tests/packages.rs`; 2-space in `codegen.rs`, `parser.rs`,
  `sema.rs`, `diagnostic.rs`, `tests/grammar.rs`, `tests/valid.rs`. **Match the file you edit.** There is no
  `rustfmt.toml` and `cargo fmt` is *not* clean on this repo (~11k diff lines) — never run it repo-wide.
- Doc comments (`///`) on public items are thorough and explain *why*; keep that voice. Section separators such as
  `// ── Entry point ──` are used inside large files.
- Docs are English, no preprocessor-style directives in `.nt`.
- Commit messages: emoji prefix plus terse subject — `✨ <feature>`, `📖 docs`, `🚚 rename`, `🎨 format`, or
  `Chore: <thing>`. Only commit when asked.
- **CI is GitHub Actions, in-tree**: `.github/workflows/ci.yml` runs four jobs — Rust (MSRV 1.88 + stable:
  `cargo build --all-targets`, `cargo test --no-fail-fast`, `cargo publish --dry-run`), the CMake runtime suite,
  the `wasm/` build with a 500 KiB size gate, and the Pages deploy of `docs/` plus `docs/playground/`. Run the same
  commands locally before pushing. No secrets are stored in the workflow; Pages uses the OIDC token GitHub provides.
- Distribution: MIT license; crates.io metadata lives in `Cargo.toml`. Publishing is a maintainer action, so do not
  bump `version` without being asked.
