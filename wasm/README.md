# nitid-wasm

WebAssembly bindings for the Nitid transpiler. The browser playground runs this, not a mock.

```bash
npx wasm-pack build wasm --target web --release --out-dir pkg
cargo test -p nitid-wasm
```

## API

`transpile(source: &str) -> String` returns JSON:

```json
{
  "version": "0.2.5",
  "cmake": "cmake_minimum_required(...)",
  "c_files": [{ "name": "playground.c", "content": "..." }],
  "diagnostics": [
    {
      "file": "playground.nt",
      "line": 1,
      "col": 7,
      "phase": "semantic",
      "message": "Variable 'x' must be initialized",
      "hint": "assign it before the end of the block, or initialize it where it is declared"
    }
  ]
}
```

`version() -> String` reports the transpiler version.

## Constraints

- Calls `nitid::compile_source`: no filesystem access, so `import` is rejected with an import-phase diagnostic.
- One diagnostic per call; the pipeline stops at the first error.
- Spans carry a start position only, so there is no `endCol`.
