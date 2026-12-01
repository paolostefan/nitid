# Nitid playground

Browser playground for the Nitid transpiler. It runs the real compiler, compiled to WebAssembly — nothing is
mocked and nothing leaves the page.

```
Nitid source  ──(wasm)──>  generated C  +  CMakeLists.txt
```

## Build and run

```bash
cd playground
npm install        # once
npm run dev        # http://localhost:5173, rebuilds examples and the wasm package first
npm run build      # writes ../docs/playground, which is what GitHub Pages serves
npm run preview    # serve the production build
```

`npm run dev` and `npm run build` both regenerate two inputs:

- `src/examples.json` — the dropdown, projected from the top-level `samples/*.nt` corpus by
  `scripts/build-examples.mjs`, so a new sample appears with no extra edit.
- `../wasm/pkg` — wasm-pack output for the `nitid` crate (pinned to wasm-pack 0.13.1).

## Pieces

| Path | Role |
|------|------|
| `src/main.js` | Boots the wasm module, debounces transpiles, renders tabs and the diagnostics strip, encodes share links. |
| `src/nitid-mode.js` | CodeMirror 6 `StreamLanguage` tokenizer plus the dark highlight theme. |
| `src/vocabulary.json` | Keywords and builtin types. `tests/playground.rs` asserts it matches `lexer::KEYWORD_TABLE` and `lexer::TYPES`. |
| `src/style.css` | Layout: split view on desktop, stacked panes under 760 px. |

## Share links

The whole source is deflated (`CompressionStream`, `deflate-raw`) and base64url-encoded into the URL fragment.
The fragment is never sent to a server. A `p` prefix means plain base64, used when the browser lacks
`CompressionStream`.

## Limits

- `compile_source` has no filesystem, so `import` is rejected with an import-phase diagnostic.
- One diagnostic per run; the pipeline stops at the first error.
- Spans carry a start position only, so the strip shows `file:line:col` with no end column.
- Output is text only: the playground never compiles or runs the C.
