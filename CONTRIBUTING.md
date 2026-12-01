# Contributing to Nitid

Nitid is a language and its transpiler: a Rust crate that reads `.nt` sources, emits C, plus a small C runtime in
`runtime/`. There is no interpreter and no IR. Every feature touches the pipeline directly, so read
[`AGENTS.md`](AGENTS.md) before changing compiler code; it documents the invariants and the file map.

## Prerequisites

- Rust 1.88 or newer (edition 2024; let-chains landed in 1.88).
- Node 22 and npm, for the browser playground.
- Optional: `wasm-pack` 0.13.1, for the WASM bindings (the playground scripts fetch it through `npx`).
- CMake, for the C runtime tests.
- Optional: SDL3 and OpenGL development packages, only for the graphics samples.

## Build and run

```bash
cargo build                                  # debug binary at target/debug/nitid
cargo run -- samples/hello.nt                # transpile to c_src/
cargo run -- samples/hello.nt --emit-c       # print the generated C
cargo run -- samples/hello.nt --run          # transpile, build with CMake, execute
```

## Tests

```bash
cargo test                                   # Rust suites
cargo test --no-fail-fast                    # run every suite even if one fails
cargo test --test valid                      # samples/*.nt must compile
cargo test --test errors                     # samples/errors/*.nt must fail as documented
cargo test --test packages                   # multi-file package behaviour
cargo test --test grammar                    # lexer vocabulary vs. editor grammar
```

The C runtime has its own suite:

```bash
cmake -S runtime -B runtime/build -DBUILD_TESTS=ON
cmake --build runtime/build
./runtime/build/tests/nitid_runtime_tests
```

The WASM bindings and the playground have their own suites:

```bash
cargo test -p nitid-wasm
cd playground && npm ci && npm run build   # writes docs/playground
```

CI runs exactly these commands. A change is not ready while any of them is red.

## Continuous integration

`.github/workflows/ci.yml` runs four jobs on every pull request and on `main`:

| Job | What it does |
|-----|--------------|
| `Rust 1.88` / `Rust stable` | `cargo build --all-targets`, `cargo test --no-fail-fast`; stable also runs `cargo publish --dry-run` |
| `C runtime` | configures `runtime/` with `BUILD_TESTS=ON`, builds and runs the C suite |
| `WASM bindings` | `cargo test -p nitid-wasm`, `wasm-pack build`, and a 500 KiB size gate on the `.wasm` |
| `Docs and playground` | `mdbook build -d docs`, then `npm run build --prefix playground`; deploys `docs/` to Pages on `main` |

Publishing the site needs one repository setting: **Settings → Pages → Source: GitHub Actions**. The workflow uses the
OIDC token GitHub provides, so no secrets are stored.

## Tests are the sample corpus

No test hardcodes the file list; the suites discover files by scanning directories.

- Add a working program to `samples/` and `cargo test --test valid` picks it up.
- Add a rejected program to `samples/errors/` with a header declaring the expected diagnostic:

  ```nitid
  // expect: <exact message>
  // expect-contains: <substring>
  ```

  Use `expect-contains` when the message embeds a path or line number.
- Multi-file cases live under `samples/package/<version-feature>/`.

## Style

- Match the file you edit. Rust indentation is mixed on purpose: 4 spaces in `ast.rs`, `lexer.rs`, `lib.rs`,
  `main.rs`, `types.rs`, `tests/` helpers; 2 spaces in `codegen.rs`, `parser.rs`, `sema.rs`, `diagnostic.rs`.
- **Do not run `cargo fmt` repo-wide.** It rewrites about eleven thousand lines and buries the real diff.
- Doc comments explain *why*. Keep that voice.
- User-facing diagnostics are `Diagnostic`, never `String`. Messages are asserted by `samples/errors/`, so change
  them deliberately.

## Documentation

Language docs are mdBook sources under `src/docs/src/`. `docs/` is committed generated output:

```bash
make book                                    # rebuild the book after prose changes
make                                         # book + Rust API docs
```

## Commit messages

Emoji prefix plus a terse subject, for example `✨ for-range loops`, `📖 document packages`, `🚚 rename canvas`.
Small, single-purpose commits. Only commit when the work is verified.

## Pull requests

1. `cargo test --no-fail-fast` is green.
2. The C runtime suite is green if you touched `runtime/`.
3. New behaviour has a sample in `samples/`; new rejection has one in `samples/errors/` with a header.
4. The TextMate grammar is updated if you added a keyword or type; `cargo test --test grammar` fails otherwise.
5. `src/docs/src/` (and the rebuilt `docs/`) reflect any user-visible change.

## Where to start

- Roadmap and upcoming work: [`src/docs/src/ROADMAP.md`](src/docs/src/ROADMAP.md).
- Internals: [`src/docs/src/how-it-works.md`](src/docs/src/how-it-works.md) and
  [`src/docs/src/file-by-file.md`](src/docs/src/file-by-file.md).
- Editor work: [`src/docs/src/IDE-integration.md`](src/docs/src/IDE-integration.md).
