// CodeMirror language support for Nitid.
//
// The vocabulary lives in `vocabulary.json` so it can be compared against the
// lexer tables by `tests/playground.rs`; the tokenizer below only encodes
// syntax, not names.

import { HighlightStyle, StreamLanguage, syntaxHighlighting } from "@codemirror/language";
import { EditorView } from "@codemirror/view";
import { tags } from "@lezer/highlight";
import vocabulary from "./vocabulary.json";

const keywords = new Set(vocabulary.keywords);
const types = new Set(vocabulary.types);

const OPERATORS = /^(?:==|!=|<=|>=|->|:=|&&|\|\||<<|>>|\+=|-=|\*=|\/=|%=|[+\-*/%<>=!&|^~?:])/;
const NUMBER = /^(?:0[xX][0-9a-fA-F_]+|\d[\d_]*(?:\.[\d_]+)?(?:[eE][+-]?\d+)?)(?:[iu](?:8|16|32|64|128)|f(?:32|64))?/;
const IDENTIFIER = /^[A-Za-z_]\w*/;
const STRING = /^"(?:[^"\\]|\\.)*"?/;
const CHAR = /^'(?:[^'\\]|\\.)*'?/;

export const nitidLanguage = StreamLanguage.define({
  name: "nitid",
  startState: () => ({ inBlockComment: false }),
  token(stream, state) {
    if (state.inBlockComment) {
      if (stream.skipTo("*/")) {
        stream.match("*/");
        state.inBlockComment = false;
      } else {
        stream.skipToEnd();
      }
      return "comment";
    }

    if (stream.eatSpace()) return null;

    if (stream.match("//")) {
      stream.skipToEnd();
      return "comment";
    }

    if (stream.match("/*")) {
      state.inBlockComment = true;
      if (stream.skipTo("*/")) {
        stream.match("*/");
        state.inBlockComment = false;
      } else {
        stream.skipToEnd();
      }
      return "comment";
    }

    if (stream.match(STRING)) return "string";
    if (stream.match(CHAR)) return "string";
    if (stream.match(NUMBER)) return "number";

    if (stream.match(IDENTIFIER)) {
      const word = stream.current();
      if (keywords.has(word)) return "keyword";
      if (types.has(word)) return "typeName";
      return "variableName";
    }

    if (stream.match(OPERATORS)) return "operator";
    stream.next();
    return "punctuation";
  },
});

export const nitidHighlightStyle = HighlightStyle.define([
  { tag: tags.comment, color: "#8b949e", fontStyle: "italic" },
  { tag: tags.keyword, color: "#ff7b72" },
  { tag: tags.typeName, color: "#79c0ff" },
  { tag: tags.string, color: "#a5d6ff" },
  { tag: tags.number, color: "#79c0ff" },
  { tag: tags.operator, color: "#ff7b72" },
  { tag: tags.punctuation, color: "#c9d1d9" },
  { tag: tags.variableName, color: "#e6edf3" },
]);

export const nitidHighlight = syntaxHighlighting(nitidHighlightStyle);

export const nitidTheme = EditorView.theme(
  {
    "&": { backgroundColor: "#0d1117", color: "#e6edf3" },
    ".cm-content": { caretColor: "#58a6ff" },
    ".cm-cursor, .cm-dropCursor": { borderLeftColor: "#58a6ff" },
    ".cm-gutters": {
      backgroundColor: "#0d1117",
      color: "#6e7681",
      border: "none",
    },
    ".cm-activeLine": { backgroundColor: "#161b22" },
    ".cm-activeLineGutter": { backgroundColor: "#161b22" },
    ".cm-selectionBackground, ::selection": { backgroundColor: "#264f78" },
    "&.cm-focused .cm-selectionBackground": { backgroundColor: "#264f78" },
  },
  { dark: true },
);
