use clap::{Parser, Subcommand};
/// Nitid transpiler binary entry point.
///
/// Reads one or more `.nt` source files, transpiles them to C,
/// writes the generated C source and a CMakeLists.txt to the output
/// directory, and optionally compiles + runs the result.
use std::fs;
use std::path::Path;
use std::process::Command;

/// CLI argument definitions via `clap`.
#[derive(Parser)]
#[command(
  name = "nitid",
  version,
  about = "Yet Another C-derived Language transpiler"
)]
struct Cli {
  /// Subcommand. Without one, `nitid` transpiles the given files.
  #[command(subcommand)]
  command: Option<Cmd>,

  /// Input `.nt` source files.
  #[arg(value_name = "FILES")]
  files: Vec<String>,

  /// Directory to write generated C sources into.
  #[arg(long, default_value = "c_src")]
  c_dir: String,

  /// Print emitted C to stdout instead of writing files.
  #[arg(long)]
  emit_c: bool,

  /// Pretty-print generated C with `clang-format` (optional style, default `file`).
  #[arg(long, value_name = "STYLE", num_args = 0..=1, default_missing_value = "file")]
  format_c: Option<String>,

  /// After transpiling, compile and run the program.
  #[arg(long)]
  run: bool,

  /// C compiler to use (passed to CMake). Defaults to `gcc`.
  #[arg(long)]
  cc: Option<String>,

  /// Output binary path (used with `--run`).
  #[arg(short = 'o')]
  output: Option<String>,
}

/// Subcommands that do not transpile.
#[derive(Subcommand)]
enum Cmd {
  /// Type-check files and report diagnostics without emitting C.
  Check {
    /// `.nt` files to check.
    #[arg(value_name = "FILES", required = true)]
    files: Vec<String>,

    /// Print machine-readable JSON diagnostics.
    #[arg(long)]
    json: bool,
  },
}

/// CLI entry point: print errors without Rust's `Debug` quoting and exit non-zero.
fn main() {
  if let Err(message) = run() {
    if !message.is_empty() {
      eprintln!("{}", message);
    }
    std::process::exit(1);
  }
}

/// Parse arguments, then transpile, check, or run.
fn run() -> Result<(), String> {
  let cli = Cli::parse();

  if let Some(Cmd::Check { files, json }) = cli.command {
    return run_check(&files, json);
  }

  if cli.files.is_empty() {
    return Err("No input files. Usage: nitid <file.nt> [--run], or nitid check <file.nt> [--json]"
        .to_string());
  }

  let c_src_dir = &cli.c_dir;

  // Ensure the output directory (and its `nitid/` subdirectory) exist.
  fs::create_dir_all(format!("{}/nitid", c_src_dir))
      .map_err(|e| format!("Failed to create output dir '{}': {}", c_src_dir, e))?;

  let mut all_c_files = Vec::new();
  let mut all_cmake = String::new();
  let mut dangling_count: usize = 0;
  let mut format_c_enabled = cli.format_c.is_some();

  // Transpile each input file.
  for file_path in &cli.files {
    let content = fs::read_to_string(file_path)
        .map_err(|e| format!("Failed to read '{}': {}", file_path, e))?;

    let (program, mut c_files, cmake) = match nitid::compile(file_path, &content, c_src_dir) {
      Ok(result) => result,
      Err(diagnostic) => return Err(render_diagnostic(&diagnostic)),
    };

    if program.has_dangling {
      dangling_count += 1;
    }

    // Optional post-pass: format the generated translation units, never the
    // copied runtime sources. If `clang-format` is missing, keep going with
    // the emitter's own layout and warn once.
    if let Some(style) = cli.format_c.as_deref() {
      if format_c_enabled {
        for cfile in c_files.iter_mut() {
          match clang_format(&cfile.content, &cfile.path, style) {
            Ok(formatted) => cfile.content = formatted,
            Err(message) => {
              eprintln!("warning: {}", message);
              format_c_enabled = false;
              break;
            }
          }
        }
      }
    }

    // Strip runtime files from each file's output (we merge them below).
    c_files.retain(|f| !f.path.contains("nitid/"));
    all_c_files.extend(c_files);
    all_cmake = cmake;
  }

  // Dangling code (statements outside any `fn`) is auto-wrapped in `main`.
  // Having such code in more than one file would produce duplicate `main`
  // definitions — hence the error.
  if dangling_count > 1 {
    return Err(
      "Dangling code in more than one source file \u{2014} cannot auto-generate main"
          .to_string(),
    );
  }

  // Copy the Nitid runtime sources into the output directory.
  let proj_root = Path::new(env!("CARGO_MANIFEST_DIR"));
  for (src, dst) in [
    (
      proj_root.join("runtime/3rd_party/glad/gl.h"),
      format!("{}/glad/gl.h", c_src_dir),
    ),
    (
      proj_root.join("runtime/3rd_party/KHR/khrplatform.h"),
      format!("{}/KHR/khrplatform.h", c_src_dir),
    ),
    (
      proj_root.join("runtime/3rd_party/gl.c"),
      format!("{}/glad/gl.c", c_src_dir),
    ),
    (
      proj_root.join("runtime/nitid/arena.h"),
      format!("{}/nitid/arena.h", c_src_dir),
    ),
    (
      proj_root.join("runtime/nitid/array.h"),
      format!("{}/nitid/array.h", c_src_dir),
    ),
    (
      proj_root.join("runtime/nitid/string.h"),
      format!("{}/nitid/string.h", c_src_dir),
    ),
    (
      proj_root.join("runtime/nitid/string16.h"),
      format!("{}/nitid/string16.h", c_src_dir),
    ),
    (
      proj_root.join("runtime/nitid/string32.h"),
      format!("{}/nitid/string32.h", c_src_dir),
    ),
    (
      proj_root.join("runtime/nitid/types.h"),
      format!("{}/nitid/types.h", c_src_dir),
    ),
    (
      proj_root.join("runtime/nitid/arena.c"),
      format!("{}/nitid/arena.c", c_src_dir),
    ),
    (
      proj_root.join("runtime/nitid/array.c"),
      format!("{}/nitid/array.c", c_src_dir),
    ),
    (
      proj_root.join("runtime/nitid/gl_shim.c"),
      format!("{}/glad/gl_shim.c", c_src_dir),
    ),
    (
      proj_root.join("runtime/nitid/sdl_event.c"),
      format!("{}/nitid/sdl_event.c", c_src_dir),
    ),
    (
      proj_root.join("runtime/nitid/string.c"),
      format!("{}/nitid/string.c", c_src_dir),
    ),
    (
      proj_root.join("runtime/nitid/string16.c"),
      format!("{}/nitid/string16.c", c_src_dir),
    ),
    (
      proj_root.join("runtime/nitid/string32.c"),
      format!("{}/nitid/string32.c", c_src_dir),
    ),
  ] {
    let content = fs::read_to_string(&src)
        .map_err(|e| format!("Failed to read runtime file '{}': {}", src.display(), e))?;
    all_c_files.push(nitid::codegen::CFile { path: dst, content });
  }

  // Write every generated C file to disk (or print to stdout).
  for cfile in &all_c_files {
    if let Some(parent) = Path::new(&cfile.path).parent() {
      fs::create_dir_all(parent)
          .map_err(|e| format!("Failed to create dir '{}': {}", parent.display(), e))?;
    }
    fs::write(&cfile.path, &cfile.content)
        .map_err(|e| format!("Failed to write '{}': {}", cfile.path, e))?;
    if cli.emit_c {
      println!("--- {} ---", cfile.path);
      println!("{}", cfile.content);
    } else {
      println!("Wrote {}", cfile.path);
    }
  }

  // Write CMakeLists.txt.
  let cmake_path = format!("{}/CMakeLists.txt", c_src_dir);
  fs::write(&cmake_path, &all_cmake)
      .map_err(|e| format!("Failed to write CMakeLists.txt: {}", e))?;
  if cli.emit_c {
    println!("--- {} ---", cmake_path);
    println!("{}", all_cmake);
  } else {
    println!("Wrote {}", cmake_path);
  }

  // Optional: compile and run via CMake.
  if cli.run {
    let _cc = cli.cc.as_deref().unwrap_or("gcc");
    let _binary = cli.output.as_deref().unwrap_or("program");

    // cmake -S <c_src_dir> -B <c_src_dir>/build
    let status = Command::new("cmake")
        .args(["-S", c_src_dir, "-B", &format!("{}/build", c_src_dir)])
        .status()
        .map_err(|e| format!("cmake failed: {}", e))?;
    if !status.success() {
      return Err("cmake configuration failed".to_string());
    }

    // cmake --build <c_src_dir>/build
    let status = Command::new("cmake")
        .args(["--build", &format!("{}/build", c_src_dir)])
        .status()
        .map_err(|e| format!("cmake build failed: {}", e))?;
    if !status.success() {
      return Err("cmake build failed".to_string());
    }

    // Copy binary if output path was specified.
    if let Some(out) = cli.output {
      fs::copy(
        format!(
          "{}/build/{}",
          c_src_dir,
          if cfg!(target_os = "linux") { "" } else { "" }
        ),
        &out,
      )
          .ok();
    }

    let bin_path = format!(
      "{}/build/{}",
      c_src_dir,
      if cfg!(target_os = "windows") {
        "program.exe"
      } else {
        "program"
      }
    );

    let status = Command::new(&bin_path)
        .status()
        .map_err(|e| format!("Failed to run '{}': {}", bin_path, e))?;
    if !status.success() {
      return Err(format!("Program exited with code {:?}", status.code()));
    }
  }

  Ok(())
}

// ── Diagnostics ─────────────────────────────────────────────

/// Run `clang-format` over one generated file.
///
/// Reads the source from stdin and asks clang-format to resolve the style as
/// if the file lived at `path`, so `--style=file` picks up the nearest
/// `.clang-format`. `NITID_CLANG_FORMAT` overrides the binary name.
fn clang_format(source: &str, path: &str, style: &str) -> Result<String, String> {
  use std::io::Write;
  use std::process::{Command, Stdio};

  let binary = std::env::var("NITID_CLANG_FORMAT").unwrap_or_else(|_| "clang-format".to_string());
  let mut child = Command::new(&binary)
      .arg(format!("--style={}", style))
      .arg(format!("--assume-filename={}", path))
      .stdin(Stdio::piped())
      .stdout(Stdio::piped())
      .stderr(Stdio::piped())
      .spawn()
      .map_err(|e| format!(
        "'{}' not available ({}); generated C left unformatted",
        binary, e
      ))?;

  child
      .stdin
      .take()
      .expect("clang-format stdin is piped")
      .write_all(source.as_bytes())
      .map_err(|e| format!("failed to write to '{}': {}", binary, e))?;

  let output = child
      .wait_with_output()
      .map_err(|e| format!("'{}' failed: {}", binary, e))?;

  if !output.status.success() {
    return Err(format!(
      "'{}' failed on '{}': {}",
      binary,
      path,
      String::from_utf8_lossy(&output.stderr).trim()
    ));
  }

  String::from_utf8(output.stdout)
      .map_err(|e| format!("'{}' produced invalid UTF-8: {}", binary, e))
}

/// Render a diagnostic with the offending source line and a caret.
///
/// Reads the source file named by the span, so diagnostics from imported
/// packages point at their own file, not at the file that triggered them.
fn render_diagnostic(d: &nitid::diagnostic::Diagnostic) -> String {
  use std::fmt::Write as _;

  let mut out = String::new();
  let _ = writeln!(out, "error: {}", d.message);

  if d.span.line > 0 {
    let _ = writeln!(out, "  --> {}:{}:{}", d.span.file, d.span.line, d.span.col);
    if let Ok(source) = fs::read_to_string(&d.span.file) {
      if let Some(text) = source.lines().nth(d.span.line.saturating_sub(1)) {
        let number = d.span.line.to_string();
        let gutter = " ".repeat(number.len());
        let _ = writeln!(out, "{} |", gutter);
        let _ = writeln!(out, "{} | {}", number, text);
        let caret = " ".repeat(d.span.col.saturating_sub(1));
        let _ = writeln!(out, "{} | {}^", gutter, caret);
      }
    }
  }

  if let Some(hint) = &d.hint {
    let _ = writeln!(out, "  = hint: {}", hint);
  }
  let _ = write!(out, "  = phase: {}", d.phase);

  out
}

/// Check every file, printing either rendered or JSON diagnostics.
fn run_check(files: &[String], json: bool) -> Result<(), String> {
  let mut diagnostics = Vec::new();

  for file in files {
    let content = fs::read_to_string(file)
        .map_err(|e| format!("Failed to read '{}': {}", file, e))?;
    // `compile` writes nothing; the output directory only names generated files.
    if let Err(diagnostic) = nitid::compile(file, &content, "c_src") {
      diagnostics.push(diagnostic);
    }
  }

  if json {
    let items: Vec<String> = diagnostics.iter().map(diag_json).collect();
    println!("{{\"diagnostics\":[{}]}}", items.join(","));
  } else {
    for diagnostic in &diagnostics {
      eprintln!("{}", render_diagnostic(diagnostic));
    }
    if diagnostics.is_empty() {
      println!("ok: {} file(s) checked", files.len());
    }
  }

  if diagnostics.is_empty() {
    Ok(())
  } else {
    Err(String::new())
  }
}

/// One diagnostic as a JSON object. Start position only: `Span` has no end yet.
fn diag_json(d: &nitid::diagnostic::Diagnostic) -> String {
  let hint = match &d.hint {
    Some(hint) => format!("\"{}\"", json_escape(hint)),
    None => "null".to_string(),
  };
  format!(
    "{{\"file\":\"{}\",\"line\":{},\"col\":{},\"phase\":\"{}\",\"message\":\"{}\",\"hint\":{}}}",
    json_escape(&d.span.file),
    d.span.line,
    d.span.col,
    d.phase,
    json_escape(&d.message),
    hint
  )
}

/// Minimal JSON string escaping for the hand-written diagnostic format.
fn json_escape(text: &str) -> String {
  let mut out = String::with_capacity(text.len());
  for c in text.chars() {
    match c {
      '"' => out.push_str("\\\""),
      '\\' => out.push_str("\\\\"),
      '\n' => out.push_str("\\n"),
      '\r' => out.push_str("\\r"),
      '\t' => out.push_str("\\t"),
      c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
      c => out.push(c),
    }
  }
  out
}

#[cfg(test)]
mod tests {
  use super::json_escape;

  #[test]
  fn json_escape_handles_quotes_and_controls() {
    assert_eq!(json_escape("say \"hi\""), "say \\\"hi\\\"");
    assert_eq!(json_escape("a\\b"), "a\\\\b");
    assert_eq!(json_escape("line\nbreak"), "line\\nbreak");
    assert_eq!(json_escape("\u{7}"), "\\u0007");
  }
}
