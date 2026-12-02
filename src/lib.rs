#![allow(dead_code)]

//! # Nitid Transpiler Library
//!
//! Exposes the full compilation pipeline so that tests and external
//! tools can drive it programmatically.
//!
  //! Two entry points cover both callers:
//!
//! * [`compile`] runs lex → parse → import resolution → sema → codegen and
//!   resolves packages from the filesystem.
//! * [`compile_source`] runs the same pipeline on a single in-memory source,
//!   never touching the filesystem. It rejects `import` with a diagnostic and
//!   is what the WASM playground and other embedders use.
//!
//! Phase by phase:
//!
//! 1. **Lex**   — [`lexer::Lexer`] tokenizes the source.
//! 2. **Parse** — [`parser::Parser`] builds an AST.
//! 3. **Sema**  — [`sema::Sema`] performs semantic analysis.
//! 4. **Codegen** — [`codegen::Codegen`] emits C source + CMake.
//!
//! # Limitations
//! * Memory management, race-condition prevention, and buffer-overflow
//!   protection are **not** implemented; pointers and `unsafe` behave like C.
//! * `Span` carries a start position only, so diagnostics have no end
//!   position and the JSON form exposes none.
use crate::ast::{FnDecl, Program, Span};
use crate::diagnostic::{Diagnostic, Phase};
use std::collections::HashMap;
use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::string::String;

/// AST node types.
pub mod ast;

/// One compile failure: phase, span, message.
pub mod diagnostic;

/// C code emitter.
pub mod codegen;

/// Lexer (tokenizer).
pub mod lexer;

/// Recursive-descent parser.
pub mod parser;

/// Semantic analyser.
pub mod sema;

/// Type definitions and mapping to C types.
pub mod types;

/// Bundled standard-library package sources.
pub mod stdlib;

/// Simplified function signature for cross-file resolution.
#[derive(Debug, Clone)]
pub struct FunctionSig {
  pub param_types: Vec<types::Type>,
  pub return_types: Vec<types::Type>,
  pub param_names: Vec<String>,
  /// `extern "C"` declarations name real C symbols, so they are never
  /// name-mangled and never registered as importable package functions.
  pub is_external: bool,
}

/// All declarations from a package, flattened across files.
///
/// This is the "scope" that Sema uses to resolve imported names.
/// One PackageContext per imported package.
#[derive(Debug, Clone)]
pub struct PackageContext {
  /// Functions: name -> (param types, return types, param names)
  pub functions: HashMap<String, FunctionSig>,
  /// Struct definitions: name -> list of (field name, field type)
  pub structs: HashMap<String, Vec<(String, types::Type)>>,
  /// Struct methods map: struct name -> list of methods
  pub methods: HashMap<String, Vec<FnDecl>>,
  /// Enum definitions: name -> list of (variant name, optional value)
  pub enums: HashMap<String, Vec<(String, Option<i128>)>>,
}

/// Read a file from `path` and transpile it.
///
/// This is a convenience wrapper around [`compile`].
pub fn compile_file(
  path: &str,
  c_src_dir: &str,
) -> Result<(Program, Vec<codegen::CFile>, String), Diagnostic> {
  let content = fs::read_to_string(path).map_err(|e| {
    Diagnostic::new(
      Phase::Lex,
      Span::new(path, 0, 0),
      format!("Failed to read '{}': {}", path, e),
    )
  })?;
  compile(path, &content, c_src_dir)
}

/// Read a `.nt` file and parse it into an AST
///
/// Runs only the lexer+parser - no semantic analysis or codegen.
/// This is used to import package files.
pub fn parse_file(path: &str) -> Result<Program, Diagnostic> {
  let content = fs::read_to_string(path).map_err(|e| {
    Diagnostic::new(
      Phase::Parse,
      Span::new(path, 0, 0),
      format!("Failed to read '{}': {}", path, e),
    )
  })?;
  parser::Parser::parse(&content, path)
}

/// Parse all `.nt` files in a package dir (recursively).
///
/// Returns a Vec of parsed Programs, one per file.
///Files are parsed in alphabetical order for determinism.
pub fn parse_package_dir(dir: &Path, expected_package: &str) -> Result<Vec<Program>, Diagnostic> {
  let mut files = collect_nt_files(dir)?;
  files.sort(); // deterministic order

  let mut programs = Vec::new();
  for file_path in &files {
    let path_str = file_path.to_string_lossy().to_string();
    let program = parse_file(&path_str)?;

    // Spec rule 3: verify package declaration matches.
    if program.package != expected_package {
      return Err(Diagnostic::new(
        Phase::Import,
        Span::new(&path_str, 0, 0),
        format!(
          "Package declaration '{}' does not match expected package '{}'",
          program.package, expected_package
        ),
      ));
    }
    eprintln!(
      "[import] Parsed {}/{}",
      expected_package,
      file_path.file_name().unwrap_or_default().to_string_lossy()
    );
    programs.push(program);
  }

  Ok(programs)
}

/// Recursively collect all `.nt` files in a directory.
fn collect_nt_files(dir: &Path) -> Result<Vec<std::path::PathBuf>, Diagnostic> {
  let mut files = Vec::new();
  let dir_name = dir.display().to_string();
  let entries = dir.read_dir().map_err(|e| {
    Diagnostic::new(
      Phase::Import,
      Span::new(&dir_name, 0, 0),
      format!("Failed to read directory '{}': {}", dir.display(), e),
    )
  })?;

  for entry in entries {
    let entry = entry.map_err(|e| {
      Diagnostic::new(
        Phase::Import,
        Span::new(&dir_name, 0, 0),
        format!("Failed to read dir entry: {}", e),
      )
    })?;
    let path = entry.path();

    if path.is_dir() {
      // Recurse into subdirs (subdirectory inheritance assumed)
      files.extend(collect_nt_files(&path)?);
    } else if path.extension().map_or(false, |ext| ext == "nt") {
      files.push(path);
    }
  }

  Ok(files)
}

/// Resolve an import name to a package directory path.
///
/// Given the importing file's path and an import name (e.g. "Math"),
/// search for a directory named `{name}/` containing `.nt` files.
///
/// Search order:
/// 1. same dir as the importing file
/// 2. parent dir of the importing file
/// 3. `NITID_STDLIB` (a directory that contains package directories)
/// 4. the repository `stdlib/` tree
/// 5. bundled package sources materialised into a cache directory
///
/// Local packages win over bundled ones, so a project can shadow a shipped
/// package with its own copy.
///
/// The `Err` case is a cache-write failure for a bundled package. It carries a
/// readable reason so the caller can report it instead of pretending the
/// package does not exist.
fn resolve_package_dir(
  importing_file: &str,
  package_name: &str,
) -> Result<Option<std::path::PathBuf>, String> {
  let Some(importing_dir) = Path::new(importing_file).parent() else {
    return Ok(None);
  };

  // Search 1: sibling directory
  let candidate = importing_dir.join(package_name);
  if candidate.is_dir() && has_nt_files(&candidate) {
    return Ok(Some(candidate));
  }

  // Search 2: parent directory
  if let Some(parent) = importing_dir.parent() {
    let candidate = parent.join(package_name);
    if candidate.is_dir() && has_nt_files(&candidate) {
      return Ok(Some(candidate));
    }
  }

  // Search 3: explicit standard-library root.
  if let Some(root) = std::env::var_os("NITID_STDLIB") {
    if let Some(found) = package_in_root(Path::new(&root), package_name) {
      return Ok(Some(found));
    }
  }

  // Search 4: repository checkout used for development and tests.
  let repo_stdlib = Path::new(env!("CARGO_MANIFEST_DIR")).join("stdlib");
  if let Some(found) = package_in_root(&repo_stdlib, package_name) {
    return Ok(Some(found));
  }

  // Search 5: sources embedded in the compiler binary.
  if stdlib::has_package(package_name) {
    let root = stdlib::materialize_embedded_stdlib().map_err(|reason| {
      format!(
        "could not materialise bundled package '{}': {}",
        package_name, reason
      )
    })?;
    return Ok(package_in_root(&root, package_name));
  }

  Ok(None)
}

/// Return `root/package_name` when it is a directory with `.nt` files.
fn package_in_root(root: &Path, package_name: &str) -> Option<std::path::PathBuf> {
  let candidate = root.join(package_name);
  if candidate.is_dir() && has_nt_files(&candidate) {
    Some(candidate)
  } else {
    None
  }
}

/// Check if a directory contains any `.nt` files.
fn has_nt_files(dir: &Path) -> bool {
  dir.read_dir().ok().map_or(false, |entries| {
    entries
        .filter_map(|e| e.ok())
        .any(|e| e.path().extension().map_or(false, |ext| ext == "nt"))
  })
}

/// Resolve and parse all imports in a program.
///
/// For each `import Foo;`, finds the Foo package directory,
/// parses all `.nt` files inside it, and returns them keyed
/// by package name.
pub fn load_imports(program: &Program) -> Result<HashMap<String, Vec<Program>>, Diagnostic> {
  let mut imported = HashMap::new();
  let mut visiting = HashSet::new();
  load_package(program, &mut imported, &mut visiting)?;

  Ok(imported)
}

fn load_package(
  program: &Program,
  imported: &mut HashMap<String, Vec<Program>>,
  visiting: &mut HashSet<String>,
) -> Result<(), Diagnostic> {
  for imp in &program.imports {
    let key = imp.alias.as_ref().unwrap_or(&imp.name).clone();

    // Already fully loaded (from some other path) => skip
    if imported.contains_key(&key) {
      continue;
    }

    // On the current DFS path => genuine cycle
    if !visiting.insert(key.clone()) {
      return Err(Diagnostic::new(
        Phase::Import,
        Span::new(&imp.span.file, imp.span.line, imp.span.col),
        format!("circular import involving '{}'", key),
      ));
    }

    let pkg_dir = resolve_package_dir(&program.file, &imp.name)
      .map_err(|reason| {
        Diagnostic::new(
          Phase::Import,
          Span::new(&imp.span.file, imp.span.line, imp.span.col),
          reason,
        )
      })?
      .ok_or_else(|| {
        Diagnostic::new(
          Phase::Import,
          Span::new(&imp.span.file, imp.span.line, imp.span.col),
          format!("could not find package '{}'", imp.name),
        )
      })?;

    let programs = parse_package_dir(&pkg_dir, &imp.name)?;
    imported.insert(key.clone(), programs.clone());

    // Transitive: this package's own imports.
    for prog in programs {
      load_package(&prog, imported, visiting)?;
    }

    visiting.remove(&key);
  }
  Ok(())
}

fn load_imports_inner(
  program: &Program,
  imported: &mut HashMap<String, Vec<Program>>,
  visited: &mut HashSet<String>,
) -> Result<HashMap<String, Vec<Program>>, Diagnostic> {
  for imp in &program.imports {
    let key = imp.alias.as_ref().unwrap_or(&imp.name).clone();

    if !visited.insert(key.clone()) {
      return Err(Diagnostic::new(
        Phase::Import,
        Span::new(&imp.span.file, imp.span.line, imp.span.col),
        format!("Circular or duplicate import key '{}'", key),
      ));
    }

    if imported.contains_key(&key) {
      return Err(Diagnostic::new(
        Phase::Import,
        Span::new(&imp.span.file, imp.span.line, imp.span.col),
        format!("Duplicate import key '{}'", key),
      ));
    }

    let pkg_dir = resolve_package_dir(&program.file, &imp.name)
      .map_err(|reason| {
        Diagnostic::new(
          Phase::Import,
          Span::new(&imp.span.file, imp.span.line, imp.span.col),
          reason,
        )
      })?
      .ok_or_else(|| {
        Diagnostic::new(
          Phase::Import,
          Span::new(&imp.span.file, imp.span.line, imp.span.col),
          format!(
            "Could not find package '{}' (no directory named '{}' found)",
            imp.name, imp.name
          ),
        )
      })?;

    let programs = parse_package_dir(&pkg_dir, &imp.name)?;
    eprintln!(
      "[import] Loaded package '{}' ({} files)",
      imp.name,
      programs.len()
    );

    // import alias (if any) or package name
    imported.insert(key, programs);
  }

  Ok(imported.clone())
}

/// Build a PackageContext from a list of parsed programs (one package)
///
/// Extracts all function, struct and enum declarations from every file in the package into a flat,
/// unified view.
pub fn build_package_context(programs: &[Program]) -> PackageContext {
  let mut ctx = PackageContext {
    functions: HashMap::new(),
    structs: HashMap::new(),
    methods: HashMap::new(),
    enums: HashMap::new(),
  };

  for program in programs {
    for decl in &program.decls {
      match decl {
        ast::Decl::FnDecl(f) => {
          let param_types: Vec<types::Type> = f
              .params
              .iter()
              .flat_map(|p| std::iter::repeat(p.typ.clone()).take(p.names.len()))
              .collect();
          let param_names: Vec<String> =
              f.params.iter().flat_map(|p| p.names.clone()).collect();
          ctx.functions.insert(
            f.name.clone(),
            FunctionSig {
              param_types,
              return_types: f.returns.clone(),
              param_names,
              is_external: f.is_external,
            },
          );
        }
        ast::Decl::StructDecl(s) => {
          let fields: Vec<(String, types::Type)> = s
              .fields
              .iter()
              .map(|f| (f.name.clone(), f.typ.clone()))
              .collect();
          ctx.structs.insert(s.name.clone(), fields);
        }
        ast::Decl::ImplBlock(imp) => {
          ctx.methods.insert(imp.struct_name.clone(),
                             imp.methods.clone());
        }
        ast::Decl::EnumDecl(e) => {
          let variants: Vec<(String, Option<i128>)> = e
              .variants
              .iter()
              .map(|v| {
                let val = match &v.value {
                  Some(ast::Expr::IntLit(n, _)) => Some(*n),
                  _ => None,
                };
                (v.name.clone(), val)
              })
              .collect();
          ctx.enums.insert(e.name.clone(), variants);
        }
        // ImplBlock methods are handled via struct_methods in sema.as
        _ => {}
      }
    }
  }
  ctx
}

/// Combine multiple PackageContexts into one.
///
/// Used when a file imports several packages. Later contexts shadow earlier ones
/// on name conflicts (last-one-wins).
pub fn merge_contexts(contexts: &[PackageContext]) -> PackageContext {
  let mut merged = PackageContext {
    functions: HashMap::new(),
    structs: HashMap::new(),
    methods: HashMap::new(),
    enums: HashMap::new(),
  };

  for ctx in contexts {
    merged
        .functions
        .extend(ctx.functions.iter().map(|(k, v)| (k.clone(), v.clone())));
    merged
        .structs
        .extend(ctx.structs.iter().map(|(k, v)| (k.clone(), v.clone())));
    merged
        .enums
        .extend(ctx.enums.iter().map(|(k, v)| (k.clone(), v.clone())));
  }

  merged
}

/// Run the full transpilation pipeline on `content`.
///
/// # Arguments
/// * `path` — source file path (used for error messages and C output name).
/// * `content` — source text of the `.nt` file.
/// * `c_src_dir` — output directory for generated C files.
///
/// # Returns
/// `(Program, Vec<CFile>, cmake_project_string)` on success, or the first
/// [`Diagnostic`] that stopped the pipeline.
pub fn compile(
  path: &str,
  content: &str,
  c_src_dir: &str,
) -> Result<(Program, Vec<codegen::CFile>, String), Diagnostic> {
  let mut program = parser::Parser::parse(content, path)?;

  // Load and parse imports.
  let imports = load_imports(&program)?;

  // Link against all imports' link_libs
  for (_, pk_programs) in &imports {
    for pk_prog in pk_programs {
      program.link_libs = program.link_libs.union(&pk_prog.link_libs).cloned().collect();
    }
  }

  lower(program, imports, c_src_dir)
}

/// Compile one in-memory source without touching the filesystem.
///
/// Same pipeline as [`compile`], except that imports are not resolved: a
/// source declaring `import` is rejected with an import-phase [`Diagnostic`].
/// Intended for embedders with no filesystem, such as the WASM playground.
pub fn compile_source(
  path: &str,
  content: &str,
) -> Result<(Program, Vec<codegen::CFile>, String), Diagnostic> {
  let program = parser::Parser::parse(content, path)?;

  if let Some(imp) = program.imports.first() {
    return Err(Diagnostic::new(
      Phase::Import,
      Span::new(&imp.span.file, imp.span.line, imp.span.col),
      format!(
        "imports are not available in single-file mode (found `import {}`)",
        imp.name
      ),
    )
    .with_hint("remove the import, or run the `nitid` CLI where packages resolve on disk"));
  }

  lower(program, HashMap::new(), "c_src")
}

/// The back half of the pipeline: sema, codegen, headers, CMake.
///
/// Split out of [`compile`] so an in-memory caller can reuse it after
/// resolving imports itself. [`compile_source`] passes an empty map.
fn lower(
  mut program: Program,
  imports: HashMap<String, Vec<Program>>,
  c_src_dir: &str,
) -> Result<(Program, Vec<codegen::CFile>, String), Diagnostic> {
  // Build a per-package context map.
  let pkg_contexts: HashMap<String, PackageContext> = imports
      .iter()
      .map(|(name, programs)| (name.clone(), build_package_context(programs)))
      .collect();

  // Every function exported by every imported package.
  let mut foreign_sigs: HashMap<String, (String, Vec<types::Type>, Vec<types::Type>)> =
      HashMap::new();
  for (pkg_key, ctx) in &pkg_contexts {
    // Mangle with the package's *declared* name, not the import alias, so that
    // call sites and the imported unit's own definitions agree.
    let pkg_name: &str = &imports
        .get(pkg_key)
        .and_then(|programs| programs.first())
        .map(|p| p.package.clone())
        .unwrap_or_else(|| pkg_key.clone());
    for (name, sig) in &ctx.functions {
      if sig.is_external {
        // An `extern "C"` declaration inside a package refers to a real C symbol.
        // It must keep its own name, and must not become an importable package
        // function either — otherwise every call to it would be rewritten to a
        // mangled name that nothing defines.
        continue;
      }
      // Mangle: "multiply" in package "Math" -> "Math_multiply"
      let mangled = format!("{}_{}", pkg_name, name);
      foreign_sigs.insert(
        name.clone(),
        (mangled, sig.param_types.clone(), sig.return_types.clone()),
      );
    }
  }

  // Pass the package map to sema.
  let mut sema_ctx = sema::Sema::new();
  sema_ctx.analyze(&mut program, Some(&pkg_contexts))?;

  let mut cg = codegen::Codegen::new();
  // Map the name written at a call site (import name or alias) to the package's
  // own declared name. Codegen must mangle with the latter, since that is the
  // prefix the imported translation unit defines.
  let mut package_names: HashMap<String, String> = HashMap::new();
  for (import_key, programs) in &imports {
    let declared = programs
        .first()
        .map(|p| p.package.clone())
        .unwrap_or_else(|| import_key.clone());
    package_names.insert(import_key.clone(), declared);
  }

  let (mut c_files, _) = cg
      .generate(&program, c_src_dir, package_names.clone(), &foreign_sigs, &pkg_contexts)
      .expect("codegen does not fail");

  // Emit one header per declared package- dedup by declared name
  let mut emitted_headers: HashSet<String> = HashSet::new();

  for (pkg_name, programs) in &imports {
    let declared = programs
        .first()
        .map(|p| p.package.clone())
        .unwrap_or_else(|| pkg_name.clone());

    if !emitted_headers.insert(declared.clone()) {
      continue;
    }

    c_files.push(codegen::CFile {
      path: format!("{}/{}.h", c_src_dir, declared),
      content: cg.emit_header(programs, &declared, &package_names),
    });
  }

  // Emit a .c file for every file in every imported package.
  for (pkg_name, programs) in &imports {
    // Prevent self-functions from appearing as "foreign". The prefix to filter
    // on is the package's *declared* name, which is what mangling uses.
    let declared = programs
        .first()
        .map(|p| p.package.clone())
        .unwrap_or_else(|| pkg_name.clone());
    let pkg_foreign = foreign_sigs
        .iter()
        .filter(|(_, (mangled, _, _))| !mangled.starts_with(&format!("{}_", declared)))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();

    let only_this_pkg: HashMap<String, PackageContext> = HashMap::from([
      (pkg_name.clone(), pkg_contexts.get(pkg_name).unwrap().clone())
    ]);

    for prog in programs {
      let base_name = Path::new(&prog.file)
          .file_stem()
          .and_then(|s| s.to_str())
          .unwrap_or("pkg");
      let c_text = cg.generate_c(prog,
                                 package_names.clone(),
                                 &pkg_foreign,
                                 &only_this_pkg);
      c_files.push(codegen::CFile {
        path: format!("{}/{}.c", c_src_dir, base_name),
        content: c_text,
      });
    }
  }

  // Stems for add_executable, derived from every emitted .c.
  let stems: Vec<String> = c_files
      .iter()
      .filter(|cf| cf.path.ends_with(".c"))
      .map(|cf| {
        Path::new(&cf.path)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
      })
      .collect();
  let cmake = cg.emit_cmake(&program, &stems);

  Ok((program, c_files, cmake))
}
