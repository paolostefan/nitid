//! WebAssembly bindings for the Nitid transpiler.
//!
//! One exported function, [`transpile`], so the browser playground can run the
//! real compiler instead of a mock. It calls [`nitid::compile_source`], which
//! never touches the filesystem: imports are rejected with a diagnostic.

use serde::Serialize;
use wasm_bindgen::prelude::*;

/// A generated C file, flattened for the browser.
#[derive(Serialize)]
struct CFileJson<'a> {
  /// Base name shown in the playground tab, e.g. `hello.c`.
  name: &'a str,
  /// File contents.
  content: &'a str,
}

/// One diagnostic, mirroring `nitid check --json`.
#[derive(Serialize)]
struct DiagnosticJson<'a> {
  file: &'a str,
  line: usize,
  col: usize,
  phase: String,
  message: &'a str,
  hint: Option<&'a str>,
}

/// Everything the playground needs from one transpile pass.
#[derive(Serialize)]
struct TranspileResult<'a> {
  version: &'a str,
  cmake: &'a str,
  c_files: Vec<CFileJson<'a>>,
  diagnostics: Vec<DiagnosticJson<'a>>,
}

/// Compile Nitid source to C and return the result as a JSON string.
///
/// Shape:
///
/// ```json
/// {"version":"0.2.7","cmake":"...","c_files":[{"name":"hello.c","content":"..."}],
///  "diagnostics":[{"file":"playground.nt","line":1,"col":1,"phase":"semantic","message":"...","hint":null}]}
/// ```
#[wasm_bindgen]
pub fn transpile(source: &str) -> String {
  match nitid::compile_source("playground.nt", source) {
    Ok((_program, files, cmake)) => to_json(TranspileResult {
      version: env!("CARGO_PKG_VERSION"),
      cmake: &cmake,
      c_files: files
          .iter()
          .map(|file| CFileJson {
            name: file
                .path
                .rsplit('/')
                .next()
                .unwrap_or(file.path.as_str()),
            content: &file.content,
          })
          .collect(),
      diagnostics: Vec::new(),
    }),
    Err(diagnostic) => to_json(TranspileResult {
      version: env!("CARGO_PKG_VERSION"),
      cmake: "",
      c_files: Vec::new(),
      diagnostics: vec![DiagnosticJson {
        file: &diagnostic.span.file,
        line: diagnostic.span.line,
        col: diagnostic.span.col,
        phase: diagnostic.phase.to_string(),
        message: &diagnostic.message,
        hint: diagnostic.hint.as_deref(),
      }],
    }),
  }
}

/// The transpiler version, for the playground footer.
#[wasm_bindgen]
pub fn version() -> String {
  env!("CARGO_PKG_VERSION").to_string()
}

fn to_json(result: TranspileResult<'_>) -> String {
  serde_json::to_string(&result).unwrap_or_else(|error| {
    format!(
      "{{\"version\":\"{}\",\"cmake\":\"\",\"c_files\":[],\"diagnostics\":[],\"error\":{}}}",
      env!("CARGO_PKG_VERSION"),
      serde_json::to_string(&error.to_string()).unwrap_or_else(|_| "\"serialization failed\"".to_string())
    )
  })
}

#[cfg(test)]
mod tests {
  use super::transpile;
  use serde_json::Value;

  fn parse(source: &str) -> Value {
    serde_json::from_str(&transpile(source)).expect("transpile must return valid JSON")
  }

  #[test]
  fn valid_source_emits_c() {
    let result = parse("fn main { println(\"hi\"); }");
    let files = result["c_files"].as_array().expect("c_files array");
    assert!(!files.is_empty(), "no C emitted");
    assert!(files.iter().all(|f| f["name"].as_str().is_some_and(|n| n.ends_with(".c"))));
    assert_eq!(result["diagnostics"].as_array().map(Vec::len), Some(0));
    assert!(result["cmake"].as_str().is_some_and(|c| c.contains("project")));
  }

  #[test]
  fn invalid_source_reports_diagnostic() {
    let result = parse("fn main { int x; }");
    let diagnostics = result["diagnostics"].as_array().expect("diagnostics array");
    assert_eq!(diagnostics.len(), 1);
    let message = diagnostics[0]["message"].as_str().unwrap_or_default();
    assert!(message.contains("must be initialized"), "{message}");
    assert_eq!(diagnostics[0]["phase"], "semantic");
    assert!(diagnostics[0]["hint"].is_string());
    assert_eq!(result["c_files"].as_array().map(Vec::len), Some(0));
  }

  #[test]
  fn imports_are_rejected() {
    let result = parse("import gfx as g;\nfn main {}");
    let diagnostics = result["diagnostics"].as_array().expect("diagnostics array");
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0]["phase"], "import");
  }
}
