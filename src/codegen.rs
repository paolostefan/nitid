use std::string::String;
/// C code generator (transpiler backend).
///
/// Phase 4 of the transpilation pipeline: walks the analyzed AST and
/// emits equivalent C source code together with a CMakeLists.txt.
///
/// # Strategy
/// * Nitid `string` → `nitid_string` (a custom runtime type).
/// * Multiple return values → output pointer parameters appended to
///   the C function signature.
/// * Top-level "dangling" statements are wrapped in `main` by the
///   parser; this pass just emits them.
/// * Type inference for `:=` uses a simple heuristic
///   ([`infer_init_type`]) rather than consulting the semantic
///   analyzer's results.
///
/// # Limitations
/// * Only one `.c` file is produced per input `.nt` file (no
///   separate compilation / linking of multiple translation units).
/// * The CMake output assumes a single source file + the runtime.
/// * Many advanced types (I256, U256, F8, F16, String16, String32)
///   will produce C code that references unknown types.
/// * The runtime string library (`nitid_string`) is minimal.
use crate::ast::*;
use crate::types::{Type, is_string_type};
use std::borrow::Cow;
use std::collections::HashMap;
use std::collections::HashSet;
use std::ops::Deref;
use std::path::Path;
use crate::PackageContext;

/// A C source file ready to be written to disk.
pub struct CFile {
  pub path: String,
  pub content: String,
}

/// Code generation context.
///
/// Tracks:
/// * Function signatures (parameters and return types) for every
///   declared function.
/// * A scope stack for variable declarations.
/// * Accumulated warnings.
pub struct Codegen {
  /// Map from function name → return type list.
  fn_returns: HashMap<String, Vec<Type>>,
  /// Map from function name → parameter type list.
  fn_params: HashMap<String, Vec<Type>>,
  warnings: Vec<String>,
  /// Scope stack for local variable declarations.
  scopes: Vec<HashMap<String, Type>>,
  /// Variables that need a destructor call, one stack parallel to `scopes`.
  /// Each entry is `(variable name, struct name)` in declaration order.
  drop_scopes: Vec<Vec<(String, String)>>,
  /// Structs that declare a `drop` method.
  drop_structs: HashSet<String>,
  /// Scope depth of the active loop bodies, for `break` / `continue` cleanup.
  loop_depths: Vec<usize>,
  /// Counter for temporaries that hold a value across destructor calls.
  temp_counter: usize,
  /// Current block nesting depth, in units of `INDENT`.
  indent_level: usize,
  /// Known struct type names.
  struct_names: HashSet<String>,
  /// Struct definitions (name, fields, packed, align, is_opaque) for emission.
  struct_defs: Vec<(String, Vec<StructField>, bool, Option<u64>, bool)>,
  /// Struct definitions from imported packages, for type queries only.
  imported_struct_defs: Vec<(String, Vec<StructField>)>,
  /// Enum definitions (name, variants) for emission.
  enum_defs: Vec<(String, Vec<EnumVariant>)>,
  /// Imported package names, for resolving qualified calls like Math.foo()
  package_names: HashMap<String, String>,
  // Signatures of imported functions
  foreign_sigs: HashMap<String, (String, Vec<Type>, Vec<Type>)>,
  // Currently processed package
  current_package: String,
}

impl Codegen {
  /// Create a new code generator with empty scopes and no collected warnings.
  pub fn new() -> Self {
    Self {
      fn_returns: HashMap::new(),
      fn_params: HashMap::new(),
      warnings: Vec::new(),
      scopes: vec![HashMap::new()],
      drop_scopes: vec![Vec::new()],
      drop_structs: HashSet::new(),
      loop_depths: Vec::new(),
      temp_counter: 0,
      indent_level: 0,
      struct_names: HashSet::new(),
      struct_defs: Vec::new(),
      imported_struct_defs: Vec::new(),
      enum_defs: Vec::new(),
      package_names: HashMap::new(),
      foreign_sigs: HashMap::new(),
      current_package: "main".to_string(),
    }
  }

  // ── Entry point ──────────────────────────────────────────

  /// Generate C source and a CMakeLists.txt for `program`.
  ///
  /// # Returns
  /// `(c_files, cmake_text)` where `c_files` is a vector of
  /// (path, content) pairs for the generated `.c` files and
  /// `cmake_text` is the content of `CMakeLists.txt`.
  pub fn generate(
    &mut self,
    program: &Program,
    c_src_dir: &str,
    package_names: HashMap<String, String>,
    foreign_sigs: &HashMap<String, (String, Vec<Type>, Vec<Type>)>,
    pkg_contexts: &HashMap<String, PackageContext>,
  ) -> Result<(Vec<CFile>, String), String> {
    let c_code = self.generate_c(program, package_names, foreign_sigs, pkg_contexts);

    let base_name = Path::new(&program.file)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("output");

    let mut c_files = Vec::new();
    c_files.push(CFile {
      path: format!("{}/{}.c", c_src_dir, base_name),
      content: c_code,
    });

    let stems: Vec<String> = c_files
        .iter()
        .map(|cf| {
          Path::new(&cf.path)
              .file_stem()
              .unwrap_or_default()
              .to_string_lossy()
              .into_owned()
        })
        .collect();

    let cmake = self.emit_cmake(program, &stems);
    Ok((c_files, cmake))
  }

  pub fn generate_c(
    &mut self,
    program: &Program,
    package_names: HashMap<String, String>,
    foreign_sigs: &HashMap<String, (String, Vec<Type>, Vec<Type>)>,
    pkg_contexts: &HashMap<String, PackageContext>,
  ) -> String {
    self.current_package = program.package.clone();
    self.package_names = package_names;
    self.foreign_sigs = foreign_sigs.clone();

    self.fn_returns.clear();
    self.fn_params.clear();
    self.struct_names.clear();
    self.struct_defs.clear();
    self.imported_struct_defs.clear();
    self.scopes = vec![HashMap::new()];
    self.drop_scopes = vec![Vec::new()];
    self.drop_structs.clear();
    self.loop_depths.clear();
    self.temp_counter = 0;
    self.indent_level = 0;

    // let struct_defs: HashMap<String, Vec<(String, types::Type)>> = HashMap::new();
    for (_pkg_name, pkg_ctx) in pkg_contexts {
      for (struct_name, fields) in &pkg_ctx.structs {
        self.struct_names.insert(struct_name.clone());

        let s_fields: Vec<StructField> = fields
            .iter()
            .map(|(f_name, f_type)| StructField {
              name: f_name.clone(),
              typ: f_type.clone(),
              span: Span::new("unknown", 0, 0), // FIXME this is sh***y code
            })
            .collect();
        self.imported_struct_defs.push((struct_name.clone(), s_fields));
      }

      for (struct_name, methods) in &pkg_ctx.methods {
        if methods.iter().any(|method| method.name == "drop") {
          self.drop_structs.insert(struct_name.clone());
        }
      }
    }

    // Pass 0: collect struct and enum definitions. Without the struct branch
    // no `typedef struct` is emitted for the main package, and every program
    // that names a struct fails to compile as C.
    for decl in &program.decls {
      match decl {
        Decl::StructDecl(s) => {
          self.struct_names.insert(s.name.clone());
          self.struct_defs.push((
            s.name.clone(),
            s.fields.clone(),
            s.packed,
            s.align,
            s.is_opaque,
          ));
        }
        Decl::EnumDecl(e) => {
          self.enum_defs.push((e.name.clone(), e.variants.clone()));
        }
        _ => {}
      }
    }

    // Pass 1: collect all function and method signatures.
    for decl in &program.decls {
      match decl {
        Decl::FnDecl(f) => {
          if !f.is_external {
            let param_types: Vec<Type> = f
                .params
                .iter()
                .flat_map(|p| std::iter::repeat(p.typ.clone()).take(p.names.len()))
                .collect();
            self.fn_params.insert(f.name.clone(), param_types);
            self.fn_returns.insert(f.name.clone(), f.returns.clone());
          }
        }
        Decl::ImplBlock(imp) => {
          let struct_name = &imp.struct_name;
          for method in &imp.methods {
            if method.name == "drop" {
              self.drop_structs.insert(struct_name.clone());
            }
            let mangled = format!("{}_{}", struct_name, method.name);
            let param_types: Vec<Type> = method
                .params
                .iter()
                .flat_map(|p| std::iter::repeat(p.typ.clone()).take(p.names.len()))
                .collect();
            let mut all_params = vec![Type::Struct(struct_name.clone())];
            all_params.extend(param_types);
            self.fn_params.insert(mangled.clone(), all_params);
            self.fn_returns.insert(mangled, method.returns.clone());
          }
        }
        _ => {}
      }
    }

    let mut c_code = String::new();

    // Standard C headers and Nitid runtime include.
    c_code.push_str("#include <stdio.h>\n");
    c_code.push_str("#include \"nitid/types.h\"\n");
    c_code.push_str("#include \"nitid/string.h\"\n");
    c_code.push_str("#include \"nitid/string16.h\"\n");
    c_code.push_str("#include \"nitid/string32.h\"\n");
    c_code.push_str("#include \"nitid/array.h\"\n");
    c_code.push('\n');

    let mut headers: Vec<String> = self.package_names.values().cloned().collect();
    if program.package != "main" {
      headers.push(program.package.clone());
    }

    headers.sort();
    headers.dedup();

    for header in headers {
      c_code.push_str(&format!("#include \"{}.h\"\n", header));
    }

    c_code.push('\n');

    // Emit enums, struct typedefs and forward declarations only in main.
    if program.package == "main" {
      c_code.push_str(&self.emit_enum_typedefs());
      c_code.push_str(&self.emit_struct_typedefs());

      // Forward declarations for functions that return values
      for decl in &program.decls {
        match decl {
          Decl::ImplBlock(imp) => {
            for method in &imp.methods {
              if method.returns.len() > 1
                  || (method.returns.len() == 1 && method.returns[0] != Type::Void)
              {
                c_code.push_str(&self.emit_method_decl(imp, method, false));
                c_code.push_str(";\n");
              }
            }
          }
          _ => {}
        }
      }
    }

    // Forward declarations. `extern "C"` prototypes come first: they name real C
    // symbols that the rest of the file calls, and a call before the prototype
    // would be an implicit declaration in C99 (and a hard error with
    // -Werror=implicit-function-declaration). Emitting them here rather than at
    // their position in the source also makes the declaration order irrelevant.
    for decl in &program.decls {
      if let Decl::FnDecl(f) = decl {
        if f.is_external {
          c_code.push_str(&self.emit_extern_fn_decl(f));
          c_code.push_str(";\n");
        }
      }
    }

    // Emit all declarations and function definitions.
    for decl in &program.decls {
      match decl {
        Decl::FnDecl(f) => {
          // Use mangled name for all functions, except extern fn's (FFI),
          // which are declared up front with the other forward declarations.
          if f.is_external {} else {
            let c_name = format!("{}_{}", self.current_package, f.name);
            c_code.push_str(&self.emit_fn_decl(f, &c_name));
            c_code.push_str(" {\n");
            c_code.push_str(&self.emit_fn_body(f));
            c_code.push_str("}\n\n");
          }
        }

        Decl::FnPtrDecl(f) => {
          c_code.push_str(&self.emit_fn_ptr_decl(f));
        }

        Decl::ImplBlock(imp) => {
          for method in &imp.methods {
            c_code.push_str(&self.emit_method_decl(imp, method, false));
            c_code.push_str(" {\n");
            c_code.push_str(&self.emit_method_body(imp, method));
            c_code.push_str("}\n\n");
          }
        }

        Decl::VarDecl(v) => {
          c_code.push_str(&self.emit_var_decl(v));
        }

        Decl::StructDecl(_) | Decl::EnumDecl(_) => {} // already emitted as forward decl
      }
    }

    tidy_c(c_code)
  }

  fn emit_enum_typedefs(&mut self) -> String {
    let mut out = String::new();

    // Enum type definitions.
    let enum_emissions: Vec<(String, String)> = self
        .enum_defs
        .iter()
        .map(|(name, variants)| {
          let mut body = String::new();
          for (i, v) in variants.iter().enumerate() {
            let comma = if i + 1 == variants.len() { "" } else { "," };
            if let Some(ref val) = v.value {
              // We can't call self.emit_expr here due to borrow rules,
              // so we use a simple structural emission for enum values.
              let val_str = enum_value_to_c(val);
              body.push_str(&format!("  {} = {}{}\n", v.name, val_str, comma));
            } else {
              body.push_str(&format!("  {}{}\n", v.name, comma));
            }
          }
          (name.clone(), body)
        })
        .collect();
    for (name, body) in &enum_emissions {
      out.push_str(&format!("typedef enum {{\n{}}} {};\n\n", body, name));
    }

    out
  }

  fn emit_struct_typedefs(&mut self) -> String {
    let mut out = String::new();

    // Forward declarations for struct types.
    for (name, fields, packed, align, is_opaque) in &self.struct_defs {
      let attr = match (packed, align) {
        (true, Some(a)) => format!(" __attribute__((packed, aligned({})))", a),
        (true, None) => " __attribute__((packed))".to_string(),
        (false, Some(a)) => format!(" __attribute__((aligned({})))", a),
        (false, None) => String::new(),
      };

      out.push_str(&format!("typedef struct{} {} ", attr, name));

      if !is_opaque {
        out.push_str("{\n");
        for f in fields {
          match &f.typ {
            Type::TyFixedArray(elem, n) => {
              out.push_str(
                &format!("  {} {}[{}];\n", elem.c_str(), f.name, n));
            }
            // A field is storage, so the top-level pointee qualifier that a `T *`
            // declaration carries must not be reproduced here: C would make the
            // member itself read-only (`void *const fb`) and every later assignment
            // to `s.fb` would fail to compile.
            Type::TyPtr(elem, _) => {
              out.push_str(&format!("  {} *{};\n", elem.c_str(), f.name));
            }
            _ => {
              out.push_str(&format!("  {} {};\n", f.typ.c_str(), f.name));
            }
          }
        }
        out.push_str("} ");
      }
      out.push_str(&format!("{};\n\n", name));
    }

    out
  }

  /// Generate a `CMakeLists.txt` that compiles the emitted C code
  /// together with the Nitid runtime.
  pub fn emit_cmake(&self, program: &Program, file_stems: &[String]) -> String {
    let proj_name = if program.package == "main" {
      "program"
    } else {
      &program.package
    };

    let mut cmake = String::new();
    cmake.push_str("cmake_minimum_required(VERSION 3.10)\n");
    cmake.push_str(&format!("project({} C)\n\n", proj_name));
    cmake.push_str("set(CMAKE_C_STANDARD 17)\n");
    cmake.push_str("set(CMAKE_C_STANDARD_REQUIRED ON)\n\n");

    cmake.push_str("add_library(nitid_runtime STATIC\n");
    cmake.push_str("            ${CMAKE_CURRENT_SOURCE_DIR}/nitid/arena.c\n");
    cmake.push_str("            ${CMAKE_CURRENT_SOURCE_DIR}/nitid/array.c\n");
    cmake.push_str("            ${CMAKE_CURRENT_SOURCE_DIR}/nitid/string.c\n");
    cmake.push_str("            ${CMAKE_CURRENT_SOURCE_DIR}/nitid/string16.c\n");
    cmake.push_str("            ${CMAKE_CURRENT_SOURCE_DIR}/nitid/string32.c\n");
    cmake.push_str("            ${CMAKE_CURRENT_SOURCE_DIR}/glad/gl.c\n");

    cmake.push_str(")\n\n");

    cmake.push_str(
      "target_include_directories(nitid_runtime PRIVATE ${CMAKE_CURRENT_SOURCE_DIR})\n",
    );

    // The SDL/GL shims need SDL3 headers. Keep them optional so a program that
    // does not use graphics still builds on a machine without SDL3 installed,
    // and so the CI runtime job can build the core runtime.
    cmake.push_str("find_path(NITID_SDL3_INCLUDE_DIR SDL3/SDL.h)\n");
    cmake.push_str("if(NITID_SDL3_INCLUDE_DIR)\n");
    cmake.push_str("  target_sources(nitid_runtime PRIVATE\n");
    cmake.push_str("                 ${CMAKE_CURRENT_SOURCE_DIR}/nitid/sdl_event.c\n");
    cmake.push_str("                 ${CMAKE_CURRENT_SOURCE_DIR}/glad/gl_shim.c)\n");
    cmake.push_str(
      "  target_include_directories(nitid_runtime PRIVATE ${NITID_SDL3_INCLUDE_DIR})\n",
    );
    cmake.push_str("else()\n");
    cmake.push_str("  message(STATUS \"SDL3 headers not found: skipping SDL/GL runtime shims\")\n");
    cmake.push_str("endif()\n\n");

    cmake.push_str(&format!("add_executable({}\n", proj_name));
    for stem in file_stems {
      cmake.push_str(&format!("    {}.c\n", stem));
    }
    cmake.push_str(")\n\n");

    cmake.push_str(
      "target_include_directories(${PROJECT_NAME} PRIVATE ${CMAKE_CURRENT_SOURCE_DIR})\n",
    );

    // `link_lib "SDL2";` adds libraries for the generated program to link
    // against, after the runtime.
    cmake.push_str("target_link_libraries(${PROJECT_NAME} PRIVATE nitid_runtime");
    if !program.link_libs.is_empty() {
      let libs: Vec<&str> = program.link_libs.iter().map(|s| s.as_str()).collect();
      cmake.push_str(&format!(" {}", libs.join(" ")));
    }
    cmake.push_str(")\n");

    cmake
  }

  // ── Function emission ────────────────────────────────────

  /// Emit a C function declaration (or forward declaration).
  ///
  /// `main` receives the standard `(int argc, char **argv)` signature.
  /// Multi-return functions get additional `*resN` output parameters.
  fn emit_fn_decl(&mut self, f: &FnDecl, c_name: &str) -> String {
    let mut s = String::new();
    let returns = &f.returns;

    // Special-case main.
    if f.name == "main" {
      // TODO: change main args when needed
      s.push_str("int main(void)");
      return s;
    }

    // Return type.
    if returns.len() == 1 {
      s.push_str(&format!("{} ", returns[0].c_str()));
    } else {
      s.push_str("void ");
    }
    s.push_str(c_name);
    s.push('(');

    // Parameters.
    // If a parameter is of "function ptr" type, its name needs to be added to
    // the known functions list.
    let mut param_list = Vec::new();
    for p in &f.params {
      for name in &p.names {
        param_list.push(format!("{} {}", p.typ.c_str(), name));
        if let Type::TyFnPtr(
          _,
          fn_params,
          fn_returns) = &p.typ {
          self.fn_params.insert(name.clone(), fn_params.clone());
          self.fn_returns.insert(name.clone(), fn_returns.clone());
        }
      }
    }

    // For multi-return functions, append output pointer parameters.
    if returns.len() > 1 {
      for (i, ret_type) in returns.iter().enumerate() {
        param_list.push(format!("{} *res{}", ret_type.c_str(), i));
      }
    }

    s.push_str(&param_list.join(", "));
    s.push(')');
    s
  }

  /// Emit a prototype for an `extern "C"` declaration, unmangled: it names a
  /// real C symbol, so the ABI tag (if not plain C) and the bare name are kept.
  fn emit_extern_fn_decl(&mut self, f: &FnDecl) -> String {
    let mut s = String::new();
    if let Some(abi) = &f.extern_abi {
      if abi != "C" {
        s.push_str("extern ");
        s.push_str(&format!("\"{abi}\" "));
      }
    }
    s.push_str(&self.emit_fn_decl(f, &f.name));
    s
  }

  /// Emit the body of a function.
  ///
  /// Handles implicit variable declarations for parameters, and
  /// adds `return 0;` for `main` if no explicit return exists.
  fn emit_fn_body(&mut self, f: &FnDecl) -> String {
    self.push_scope();
    for param in &f.params {
      for name in &param.names {
        self.declare_var(name, param.typ.clone());
      }
    }
    self.indent_level += 1;
    let mut s = self.emit_block_stmts(&f.body, &f.name);
    // main must return int — add implicit return if missing.
    if f.name == "main" && !f.body.iter().any(|s| matches!(s, Stmt::Return(..))) {
      s.push_str(&format!("{}return 0;\n", self.ind()));
    }
    self.indent_level -= 1;
    self.pop_scope();
    s
  }

  /// Emit a method declaration: `ret_type struct_name_method_name(struct struct_name* self, ...)`.
  fn emit_method_decl(&self, imp: &ImplBlock, method: &FnDecl, _forward: bool) -> String {
    let struct_name = &imp.struct_name;
    let mangled = format!("{}_{}", struct_name, method.name);
    let mut s = String::new();
    let returns = &method.returns;

    // Return type.
    if returns.len() == 1 {
      s.push_str(&format!("{} ", returns[0].c_str()));
    } else {
      s.push_str("void ");
    }
    s.push_str(&mangled);
    s.push('(');

    let mut param_list = Vec::new();
    // First parameter: self pointer (typedef'd, no `struct` prefix needed)
    param_list.push(format!("{}* self", struct_name));
    for p in &method.params {
      for name in &p.names {
        param_list.push(format!("{} {}", p.typ.c_str(), name));
      }
    }

    if returns.len() > 1 {
      for (i, ret_type) in returns.iter().enumerate() {
        param_list.push(format!("{} *res{}", ret_type.c_str(), i));
      }
    }

    s.push_str(&param_list.join(", "));
    s.push(')');
    s
  }

  /// Emit the body of a method.
  fn emit_method_body(&mut self, imp: &ImplBlock, method: &FnDecl) -> String {
    self.push_scope();
    // Declare self as the struct type (pointer)
    self.declare_var("self", Type::Struct(imp.struct_name.clone()));
    for param in &method.params {
      for name in &param.names {
        self.declare_var(name, param.typ.clone());
      }
    }
    let mangled = format!("{}_{}", imp.struct_name, method.name);
    self.indent_level += 1;
    let s = self.emit_block_stmts(&method.body, &mangled);
    self.indent_level -= 1;
    self.pop_scope();
    s
  }

  // ── Formatting helpers ───────────────────────────────────

  /// One indentation unit. Generated C uses 4 spaces, matching the statement
  /// bodies that the emitter has always produced.
  const INDENT: &'static str = "    ";

  /// Indentation for the current block nesting depth.
  fn ind(&self) -> String {
    Self::INDENT.repeat(self.indent_level)
  }

  // ── Statement emission ───────────────────────────────────

  /// True when a statement can never fall through to the statement after it.
  ///
  /// Scope-end destructors are suppressed after a terminating statement: the
  /// exit path (return / break / continue) already emitted them, so the
  /// duplicated calls would be unreachable C.
  fn stmt_terminates(stmt: &Stmt) -> bool {
    match stmt {
      Stmt::Return(..) | Stmt::Break(..) | Stmt::Continue(..) => true,
      Stmt::Block(body) | Stmt::UnsafeBlock(body, ..) => {
        body.last().is_some_and(Self::stmt_terminates)
      }
      Stmt::If {
        then_block,
        else_block: Some(else_block),
        ..
      } => {
        then_block.last().is_some_and(Self::stmt_terminates)
          && else_block.last().is_some_and(Self::stmt_terminates)
      }
      _ => false,
    }
  }

  /// Emit a statement list followed by the current scope's destructors.
  ///
  /// Skips the destructors when the last statement already exited the scope.
  fn emit_block_stmts(&mut self, stmts: &[Stmt], current_fn: &str) -> String {
    let mut s = String::new();
    for stmt in stmts {
      s.push_str(&self.emit_stmt(stmt, current_fn));
    }
    if !stmts.last().is_some_and(Self::stmt_terminates) {
      s.push_str(&self.emit_scope_drops());
    }
    s
  }

  /// Emit a single statement as C code.
  fn emit_stmt(&mut self, stmt: &Stmt, current_fn: &str) -> String {
    match stmt {
      Stmt::VarDecl(v) => self.emit_var_decl(v),
      Stmt::Expr(e) => {
        let mut s = self.ind();
        s.push_str(&self.emit_expr(e, current_fn));
        s.push_str(";\n");
        s
      }
      Stmt::Return(values, _) => self.emit_return(values, current_fn),
      Stmt::Block(body) | Stmt::UnsafeBlock(body, ..) => {
        self.push_scope();
        let mut s = format!("{}{{\n", self.ind());
        self.indent_level += 1;
        s.push_str(&self.emit_block_stmts(body, current_fn));
        self.indent_level -= 1;
        s.push_str(&format!("{}}}\n", self.ind()));
        self.pop_scope();
        s
      }
      Stmt::If {
        cond,
        then_block,
        else_block,
        ..
      } => {
        let mut s = format!("{}if ({}) {{\n", self.ind(), self.emit_expr(cond, current_fn));
        self.push_scope();
        self.indent_level += 1;
        s.push_str(&self.emit_block_stmts(then_block, current_fn));
        self.indent_level -= 1;
        self.pop_scope();
        if let Some(else_b) = else_block {
          s.push_str(&format!("{}}} else {{\n", self.ind()));
          self.push_scope();
          self.indent_level += 1;
          s.push_str(&self.emit_block_stmts(else_b, current_fn));
          self.indent_level -= 1;
          self.pop_scope();
        }
        s.push_str(&format!("{}}}\n", self.ind()));
        s
      }
      Stmt::While { cond, body, .. } => {
        let mut s = format!("{}while ({}) {{\n", self.ind(), self.emit_expr(cond, current_fn));
        self.push_scope();
        self.loop_depths.push(self.drop_scopes.len() - 1);
        self.indent_level += 1;
        s.push_str(&self.emit_block_stmts(body, current_fn));
        self.indent_level -= 1;
        self.loop_depths.pop();
        self.pop_scope();
        s.push_str(&format!("{}}}\n", self.ind()));
        s
      }
      Stmt::For {
        init,
        cond,
        inc,
        body,
        ..
      } => {
        let mut s = format!("{}for (", self.ind());
        // Init
        if let Some(init_stmt) = init {
          match init_stmt.as_ref() {
            Stmt::VarDecl(v) => {
              if let Some(ref typ) = v.typ {
                s.push_str(&format!("{} {}", typ.c_str(), v.names.join(", ")));
                if let Some(ref init_expr) = v.init {
                  s.push_str(&format!(
                    " = {}",
                    self.emit_expr(init_expr, current_fn)
                  ));
                }
              } else if let Some(ref init_expr) = v.init {
                let t = self.infer_init_type(init_expr).c_str();
                s.push_str(&format!("{} {}", t, v.names[0]));
                s.push_str(&format!(
                  " = {}",
                  self.emit_expr(init_expr, current_fn)
                ));
              }
            }
            Stmt::Expr(e) => {
              s.push_str(&self.emit_expr(e, current_fn));
            }
            _ => {}
          }
        }
        s.push_str("; ");
        // Cond
        if let Some(cond_expr) = cond {
          s.push_str(&self.emit_expr(cond_expr, current_fn));
        }
        s.push_str("; ");
        // Inc
        if let Some(inc_expr) = inc {
          s.push_str(&self.emit_expr(inc_expr, current_fn));
        }
        s.push_str(") {\n");
        self.push_scope();
        self.loop_depths.push(self.drop_scopes.len() - 1);
        self.indent_level += 1;
        s.push_str(&self.emit_block_stmts(body, current_fn));
        self.indent_level -= 1;
        self.loop_depths.pop();
        self.pop_scope();
        s.push_str(&format!("{}}}\n", self.ind()));
        s
      }
      Stmt::ForIn {
        var, iter, body, ..
      } => {
        let iter_str = self.emit_expr(iter, current_fn);
        let elem_type = self.infer_array_elem_type(iter);
        let suffix = self.array_type_suffix(&elem_type);
        let c_type = elem_type.c_str();
        let mut s = format!("{}{{ /* for ({} : {}) */\n", self.ind(), var, iter_str);
        self.push_scope();
        self.declare_var(var, elem_type);
        self.indent_level += 1;
        s.push_str(&format!("{}nitid_array _nitid_iter = {};\n", self.ind(), iter_str));
        s.push_str(&format!("{}size_t _nitid_len = nitid_array_size(_nitid_iter);\n", self.ind()));
        s.push_str(&format!("{}for (size_t _nitid_i = 0; _nitid_i < _nitid_len; _nitid_i++) {{\n", self.ind()));
        self.push_scope();
        self.indent_level += 1;
        s.push_str(&format!(
          "{}{} {} = nitid_array_get_{}(_nitid_iter, _nitid_i);\n",
          self.ind(), c_type, var, suffix
        ));
        self.loop_depths.push(self.drop_scopes.len() - 1);
        s.push_str(&self.emit_block_stmts(body, current_fn));
        self.loop_depths.pop();
        self.indent_level -= 1;
        self.pop_scope();
        s.push_str(&format!("{}}}\n", self.ind()));
        self.indent_level -= 1;
        s.push_str(&format!("{}}}\n", self.ind()));
        self.pop_scope();
        s
      }
      Stmt::ForInIndex {
        idx_var,
        item_var,
        iter,
        body,
        ..
      } => {
        let iter_str = self.emit_expr(iter, current_fn);
        let elem_type = self.infer_array_elem_type(iter);
        let suffix = self.array_type_suffix(&elem_type);
        let c_type = elem_type.c_str();
        let mut s = format!("{}{{ /* for ({}, {} : {}) */\n", self.ind(), idx_var, item_var, iter_str);
        self.push_scope();
        self.declare_var(idx_var, Type::I32);
        self.declare_var(item_var, elem_type);
        self.indent_level += 1;
        s.push_str(&format!("{}nitid_array _nitid_iter = {};\n", self.ind(), iter_str));
        s.push_str(&format!("{}size_t _nitid_len = nitid_array_size(_nitid_iter);\n", self.ind()));
        s.push_str(&format!("{}for (size_t _nitid_i = 0; _nitid_i < _nitid_len; _nitid_i++) {{\n", self.ind()));
        self.push_scope();
        self.indent_level += 1;
        s.push_str(&format!("{}size_t {} = _nitid_i;\n", self.ind(), idx_var));
        s.push_str(&format!(
          "{}{} {} = nitid_array_get_{}(_nitid_iter, _nitid_i);\n",
          self.ind(), c_type, item_var, suffix
        ));
        self.loop_depths.push(self.drop_scopes.len() - 1);
        s.push_str(&self.emit_block_stmts(body, current_fn));
        self.loop_depths.pop();
        self.indent_level -= 1;
        self.pop_scope();
        s.push_str(&format!("{}}}\n", self.ind()));
        self.indent_level -= 1;
        s.push_str(&format!("{}}}\n", self.ind()));
        self.pop_scope();
        s
      }
      Stmt::Break(_) => {
        let drops = match self.loop_depths.last() {
          Some(&depth) => self.emit_drops_from(depth),
          None => String::new(),
        };
        format!("{}{}break;\n", drops, self.ind())
      }
      Stmt::Continue(_) => {
        let drops = match self.loop_depths.last() {
          Some(&depth) => self.emit_drops_from(depth),
          None => String::new(),
        };
        format!("{}{}continue;\n", drops, self.ind())
      }
    }
  }

  // ── Variable declaration emission ────────────────────────

  /// Heuristic: guess the C type of an expression based on its AST
  /// kind (ignores semantic analysis results).
  fn infer_init_type(&self, expr: &Expr) -> Type {
    match expr {
      Expr::IntLit(..) => Type::I32,
      Expr::FloatLit(..) => Type::F64,
      Expr::StringLit(..) => Type::String,
      Expr::CharLit(..) => Type::U8,
      Expr::BoolLit(..) => Type::Bool,
      Expr::UnaryOp { op, expr: elem, .. } => match op {
        UnOp::Ref => Type::TyPtr(Box::new(self.infer_init_type(elem)), false),
        _ => self.infer_init_type(elem),
      },
      Expr::BinaryOp { left, .. } => {
        let lt_type = match left.deref() {
          Expr::Ident(name, _) => self.lookup_var_type(name).unwrap_or(Type::I32),
          _ => self.infer_init_type(left),
        };
        // it should be the same even when left is a pointer and right is an integral
        lt_type
      }
      Expr::ArrayLit(elems, _) => {
        let elem = if elems.is_empty() {
          Type::I32
        } else {
          self.infer_init_type(&elems[0])
        };
        Type::TyArray(Box::new(elem), None)
      }
      Expr::StructLit { struct_name, .. } => Type::Struct(struct_name.clone()),
      Expr::Ident(ident_name, ..) => self.lookup_var_type(ident_name).unwrap_or(Type::I32),
      // Enum member identifiers are unknown to codegen; fall through to I32 (C enum = int).
      _ => Type::I32,
    }
  }

  /// Emit an initializer expression, using the declared type to
  /// determine the correct array element type when inference would
  /// default to I32 (e.g. integer literals in a `u8[]` variable).
  fn emit_typed_init(&mut self, init: &Expr, declared_type: &Type) -> String {
    match (declared_type, init) {
      (Type::TyFixedArray(_decl_elem, _), Expr::ArrayLit(elems, _)) => {
        let elems_str: Vec<String> = elems.iter().map(|e| self.emit_expr(e, "")).collect();
        format!("{{ {} }}", elems_str.join(", "))
      }
      // Dynamically-sized array with declared initial length: pad the
      // compound literal to the declared size so the runtime zero-fills
      // and stores every element on the heap.
      (Type::TyArray(decl_elem, Some(count)), Expr::ArrayLit(elems, _)) => {
        let elems_str: Vec<String> = elems.iter().map(|e| self.emit_expr(e, "")).collect();
        let suffix = self.array_type_suffix(decl_elem);
        let c_type = decl_elem.c_str();
        let inner = format!("{}    ", self.ind());
        let joined = elems_str.join(&format!(",\n{}", inner));
        format!(
          "nitid_array_from_lit_{}({}, ({}[{}]){{\n{}{}\n{}}})",
          suffix,
          count,
          c_type,
          count,
          inner,
          joined,
          self.ind()
        )
      }
      (Type::TyArray(decl_elem, _), Expr::ArrayLit(elems, _)) => {
        let elems_str: Vec<String> = elems.iter().map(|e| self.emit_expr(e, "")).collect();
        let suffix = self.array_type_suffix(decl_elem);
        let c_type = decl_elem.c_str();
        let inner = format!("{}    ", self.ind());
        let joined = elems_str.join(&format!(",\n{}", inner));
        format!(
          "nitid_array_from_lit_{}({}, ({}[]){{\n{}{}\n{}}})",
          suffix,
          elems.len(),
          c_type,
          inner,
          joined,
          self.ind()
        )
      }
      _ => self.emit_expr(init, ""),
    }
  }

  /// Return the array dimension suffix for a fixed-size array type,
  /// e.g. `[5]` for `TyFixedArray(_, 5)`, empty string otherwise.
  fn array_decl_suffix(&self, typ: &Type) -> String {
    match typ {
      Type::TyFixedArray(_, n) => format!("[{}]", n),
      _ => String::new(),
    }
  }

  /// Emit a variable declaration as C code.
  fn emit_var_decl(&mut self, v: &VarDecl) -> String {
    let mut s = String::new();

    if let Some(ref typ) = v.typ {
      let type_str = typ.c_str();
      let suffix = self.array_decl_suffix(typ);
      if let Some(ref init) = v.init {
        if v.names.len() == 1 {
          self.declare_var(&v.names[0], typ.clone());
          self.register_drop(&v.names[0], typ);
          s.push_str(&format!(
            "{}{} {}{} = {};\n",
            self.ind(),
            type_str,
            v.names[0],
            suffix,
            if is_string_type(typ) {
              self.emit_string_as_value(init, typ, "")
            } else {
              self.emit_typed_init(init, typ)
            }
          ));
        } else {
          // Multiple names with one initializer — declare all,
          // but only the first gets the initializer.
          for name in &v.names {
            self.declare_var(name, typ.clone());
            self.register_drop(name, typ);
            s.push_str(&format!("{}{} {}{};\n", self.ind(), type_str, name, suffix));
          }
        }
      } else {
        // Struct-like types (e.g. nitid_array) need zero-init to avoid
        // garbage pointers.  Scalar types are fine uninitialized.
        let decls: Vec<String> = v
            .names
            .iter()
            .map(|n| match typ {
              Type::TyFixedArray(..) => {
                format!("{}{} = {{0}}", n, suffix)
              }
              // A local with a destructor must start in a known state: `drop`
              // runs even when the constructor (`init`/`load`) failed early.
              Type::Struct(struct_name) if self.drop_structs.contains(struct_name) => {
                format!("{}{} = {{0}}", n, suffix)
              }
              // Dynamically-sized array with initial length: the
              // runtime allocates and zeroes `count` elements.
              Type::TyArray(elem, Some(count)) => {
                format!(
                  "{} = nitid_array_zeros(sizeof({}), {})",
                  n,
                  elem.c_str(),
                  count
                )
              }
              // Unsized dynamic array: empty, but carry the element
              // size so runtime calls like resize() know how to
              // address memory; remaining fields are zeroed.
              Type::TyArray(elem, None) => {
                format!("{} = {{.elem_size = sizeof({})}}", n, elem.c_str())
              }
              _ => n.clone(),
            })
            .collect();
        for name in &v.names {
          self.declare_var(name, typ.clone());
          self.register_drop(name, typ);
        }
        s.push_str(&format!("{}{} {};\n", self.ind(), type_str, decls.join(", ")));
      }
    } else if let Some(ref init) = v.init {
      // Type inference via `:=`.
      if v.names.len() > 1 {
        match self.emit_multi_assign(&v.names, init, "") {
          Ok(multi) => s.push_str(&multi),
          Err(error) => {
            println!("Error: {}", error);
            s.push_str(&format!("/* Error: {} */\n", error));
          }
        }
      } else {
        let mut init_type = v.typ
            .clone()
            .expect("sema assigns a type to ':=' declarations"); // self.infer_init_type(init);
        if let Type::TyPtr(elem, _) = init_type {
          init_type = Type::TyPtr(elem, v.is_mutable);
        }
        let inferred = init_type.c_str();
        self.declare_var(&v.names[0], init_type.clone());
        self.register_drop(&v.names[0], &init_type);
        s.push_str(&format!(
          "{}{} {} = {};\n",
          self.ind(),
          inferred,
          v.names[0],
          if init_type == Type::String {
            self.emit_string_as_value(init, &init_type, "")
          } else {
            self.emit_expr(init, "")
          }
        ));
      }
    } else {
      // No type and no initializer — default to `int`.
      for name in &v.names {
        self.declare_var(name, Type::I32);
      }
      s.push_str(&format!("{}{} {};\n", self.ind(), "int", v.names.join(", ")));
    }

    s
  }

  // ── Return statement emission ────────────────────────────

  /// Emit a return statement.
  ///
  /// Multi-return functions write through output pointer parameters
  /// instead of using C's `return`.
  fn emit_return(&mut self, values: &[Expr], current_fn: &str) -> String {
    let returns = self.fn_returns.get(current_fn).cloned();
    let mut s = String::new();

    match returns {
      Some(ret_types) if ret_types.len() > 1 => {
        for (i, val) in values.iter().enumerate() {
          s.push_str(&format!(
            "{}*res{} = {};\n",
            self.ind(),
            i,
            self.emit_expr(val, current_fn)
          ));
        }
        s.push_str(&self.emit_drops_from(0));
      }
      Some(ret_types) if ret_types.len() == 1 && ret_types[0] != Type::Void => {
        let value = self.emit_expr(&values[0], current_fn);
        if self.has_active_drops() {
          // Hold the result across the destructor calls: the value may live
          // inside a struct that the drops are about to invalidate.
          let temp = format!("_nitid_ret{}", self.temp_counter);
          self.temp_counter += 1;
          s.push_str(&format!(
            "{}{} {} = {};\n",
            self.ind(),
            ret_types[0].c_str(),
            temp,
            value
          ));
          s.push_str(&self.emit_drops_from(0));
          s.push_str(&format!("{}return {};\n", self.ind(), temp));
        } else {
          s.push_str(&format!("{}return {};\n", self.ind(), value));
        }
      }
      _ => {
        s.push_str(&self.emit_drops_from(0));
        s.push_str(&format!("{}return;\n", self.ind()));
      }
    }
    s
  }

  // ── Multi-assignment emission ────────────────────────────

  /// Emit multi-return assignment: `a, b := foo()`.
  ///
  /// Declares temporary variables for each return value and calls
  /// the function with `&var` output arguments.
  fn emit_multi_assign(&mut self,
                       names: &[String],
                       init: &Expr,
                       current_fn: &str) -> Result<String, String> {
    let mut s = String::new();

    if let Expr::Call { name, .. } = init {
      if let Some(ret_types) = self.fn_returns.get(name) {
        let ret_types = ret_types.clone();
        for (_i, (name, ret_type)) in names.iter().zip(ret_types.iter()).enumerate() {
          self.declare_var(name, ret_type.clone());
          self.register_drop(name, ret_type);
          s.push_str(&format!("{}{} {};\n", self.ind(), ret_type.c_str(), name));
        }
        let args_str = self.emit_call_args(init, current_fn);
        let addr_args: Vec<String> = names.iter().map(|n| format!("&{}", n)).collect();
        let all_args = if args_str.is_empty() {
          addr_args.join(", ")
        } else {
          format!("{}, {}", args_str, addr_args.join(", "))
        };
        s.push_str(&format!("{}{}({});\n", self.ind(), name, all_args));
      } else {
        return Err(format!("Call to undefined function {}", name));
      }
    }
    Ok(s)
  }

  // ── Expression emission ──────────────────────────────────

  /// Emit an expression as a C string.
  fn emit_expr(&mut self, expr: &Expr, current_fn: &str) -> String {
    match expr {
      Expr::IntLit(val, _) => val.to_string(),
      Expr::FloatLit(val, _) => val.to_string(),
      Expr::StringLit(val, _) => self.emit_string_lit(val),
      Expr::CharLit(val, _) => self.emit_char_lit(*val),
      Expr::BoolLit(val, _) => {
        if *val {
          "true".to_string()
        } else {
          "false".to_string()
        }
      }
      Expr::NullPtr(_) => "NULL".to_string(),
      Expr::Ident(name, _) => name.clone(),
      Expr::Call { name, args, .. } => self.emit_call(name, args, current_fn),
      Expr::UnaryOp { op, expr, .. } => {
        let expr_code = self.emit_expr(expr, current_fn);
        match op {
          UnOp::Not => format!("!({})", expr_code),
          UnOp::BinNot => format!("~({})", expr_code),
          UnOp::Neg => format!("-({})", expr_code),
          UnOp::Deref => format!("*({})", expr_code),
          UnOp::Ref => format!("&({})", self.emit_lvalue(expr, current_fn)),
        }
      }
      Expr::BinaryOp {
        left, op, right, ..
      } => {
        // Check for string-typed operands → emit runtime function calls
        if let Some(lt) = self.typeof_expr(left) {
          if is_string_type(&lt) {
            let l = self.emit_expr(left, current_fn);
            let r = self.emit_expr(right, current_fn);
            let pfx = match &lt {
              Type::String => "nitid_string",
              Type::String16 => "nitid_string16",
              Type::String32 => "nitid_string32",
              _ => unreachable!(),
            };
            return match op {
              BinOp::Add => format!("{}_concat(&{}, &{})", pfx, l, r),
              BinOp::Eq => format!("{}_eq(&{}, &{})", pfx, l, r),
              BinOp::Ne => format!("{}_ne(&{}, &{})", pfx, l, r),
              BinOp::Lt => format!("{}_lt(&{}, &{})", pfx, l, r),
              BinOp::Gt => format!("{}_gt(&{}, &{})", pfx, l, r),
              BinOp::Le => format!("{}_le(&{}, &{})", pfx, l, r),
              BinOp::Ge => format!("{}_ge(&{}, &{})", pfx, l, r),
              _ => {
                let op_str = self.binop_to_str(op);
                format!("{} {} {}", l, op_str, r)
              }
            };
          }
        }
        let l = self.emit_binary_child(left, current_fn);
        let r = self.emit_binary_child(right, current_fn);
        let op_str = self.binop_to_str(op);
        format!("{} {} {}", l, op_str, r)
      }
      Expr::Assign { left, right, .. } => {
        let left_str = self.emit_lvalue(left, current_fn);
        let right_str = match left.as_ref() {
          Expr::Ident(name, _) => match self.lookup_var_type(name) {
            Some(ref typ) if is_string_type(typ) => {
              self.emit_string_as_value(right, typ, current_fn)
            }
            _ => self.emit_expr(right, current_fn),
          },
          _ => self.emit_expr(right, current_fn),
        };
        format!("{} = {}", left_str, right_str)
      }
      Expr::DeclAssign { names, right, .. } => {
        if names.len() > 1 {
          self.emit_multi_assign(names, right, current_fn).unwrap_or_else(|error| {
            println!("Error: {}", error);
            format!("/* Error: {} */", error)
          })
        } else {
          let init_type = self.infer_init_type(right);
          let inferred = init_type.c_str();
          self.declare_var(&names[0], init_type.clone());
          format!(
            "{} {} = {}",
            inferred,
            names[0],
            if init_type == Type::String {
              self.emit_string_as_value(right, &init_type, current_fn)
            } else {
              self.emit_expr(right, current_fn)
            }
          )
        }
      }
      Expr::ArrayLit(elems, _) => {
        let elems_str: Vec<String> = elems
            .iter()
            .map(|e| self.emit_expr(e, current_fn))
            .collect();
        let elem_type = if elems.is_empty() {
          Type::I32
        } else {
          self.infer_init_type(&elems[0])
        };
        let suffix = self.array_type_suffix(&elem_type);
        let c_type = elem_type.c_str();
        format!(
          "nitid_array_from_lit_{}({}, ({}[]){{\n        {}\n    }})",
          suffix,
          elems.len(),
          c_type,
          elems_str.join(",\n        ")
        )
      }
      Expr::Index { target, index, .. } => {
        let target_str = self.emit_expr(target, current_fn);
        // Check for string indexing → codepoint-aware at_cp
        if let Some(t) = self.typeof_expr(target) {
          match t {
            Type::String => {
              return format!(
                "nitid_string_at_cp(&{}, {})",
                target_str,
                self.emit_expr(index, current_fn)
              );
            }
            Type::String16 => {
              return format!(
                "nitid_string16_at_cp(&{}, {})",
                target_str,
                self.emit_expr(index, current_fn)
              );
            }
            Type::String32 => {
              return format!(
                "nitid_string32_at_cp(&{}, {})",
                target_str,
                self.emit_expr(index, current_fn)
              );
            }
            _ => {}
          }
        }
        let is_sized = self
            .infer_array_info(target)
            .map(|(_, sized)| sized)
            .unwrap_or(false);
        if is_sized {
          // Normalize negative literal indices to their wrapped positive form
          let index_str = self
              .normalize_literal_index(index, target)
              .unwrap_or_else(|| self.emit_expr(index, current_fn));
          format!("{}[{}]", target_str, index_str)
        } else {
          let elem_type = self.infer_array_elem_type(target);
          let suffix = self.array_type_suffix(&elem_type);
          format!(
            "nitid_array_get_{}({}, {})",
            suffix,
            target_str,
            self.emit_expr(index, current_fn)
          )
        }
      }
      Expr::PostIncrement { target, .. } => {
        format!("{}++", self.emit_lvalue(target, current_fn))
      }
      Expr::PostDecrement { target, .. } => {
        format!("{}--", self.emit_lvalue(target, current_fn))
      }
      Expr::FieldAccess { target, field, .. } => {
        let target_str = self.emit_expr(target, current_fn);
        let op = if matches!(target.as_ref(), Expr::Ident(name, _) if name == "self") {
          "->"
        } else {
          "."
        };
        format!("{}{}{}", target_str, op, field)
      }
      Expr::MethodCall {
        target,
        method,
        args,
        ..
      } => {
        // Import: qualified package call, e.g. Math.Multiply(25,14) .
        // `package_names` maps the name written at the call site (which may be an
        // import alias) to the package's own declared name, because that is the
        // prefix its translation unit actually defines.
        if let Expr::Ident(pkg_name, _) = target.as_ref() {
          if let Some(real_name) = self.package_names.get(pkg_name).cloned() {
            let args_str = self.emit_call_args_joined(args, current_fn);
            return format!("{}_{}({})", real_name, method, args_str);
          }
        }

        let target_str = self.emit_expr(target, current_fn);
        let args_str: Vec<String> =
            args.iter().map(|a| self.emit_expr(a, current_fn)).collect();
        let struct_name = match target.as_ref() {
          Expr::Ident(name, _) => self.lookup_var_type(name).and_then(|t| match t {
            Type::Struct(s) => Some(s),
            _ => None,
          }),
          _ => None,
        };
        if let Some(ref sname) = struct_name {
          let mangled = format!("{}_{}", sname, method);
          let mut all_args = Vec::new();
          // For self, pass the pointer (or address of)
          if matches!(target.as_ref(), Expr::Ident(name, _) if name == "self") {
            all_args.push(target_str);
          } else {
            all_args.push(format!("&{}", target_str));
          }
          all_args.extend(args_str);
          format!("{}({})", mangled, all_args.join(", "))
        } else if method == "size" {
          let var_type = match target.as_ref() {
            Expr::Ident(name, _) => self.lookup_var_type(name),
            _ => None,
          };
          match var_type {
            Some(Type::TyFixedArray(_, n)) => format!("({})", n),
            Some(Type::TyArray(..)) => format!("nitid_array_size({})", target_str),
            _ => format!("/* unknown method {}.{} */", target_str, method),
          }
        } else if method == "resize" {
          // Sema guarantees a dynamic array with exactly one
          // integer argument.
          match target.as_ref() {
            Expr::Ident(name, _) => match args_str.first() {
              Some(arg) => format!("nitid_array_resize(&{}, {})", name, arg),
              None => format!("/* invalid resize on {} */", name),
            },
            _ => "/* unsupported resize target */".to_string(),
          }
        } else {
          format!("/* unknown method {}.{} */", target_str, method)
        }
      }
      Expr::StructLit {
        struct_name,
        fields,
        ..
      } => {
        let fields_str: Vec<String> = fields
            .iter()
            .map(|(name, val)| {
              let is_sized_array = self
                  .lookup_struct_field_type(struct_name, name)
                  .map(|t| matches!(t, Type::TyFixedArray(..)))
                  .unwrap_or(false);
              if is_sized_array {
                if let Expr::ArrayLit(elems, _) = val {
                  let elems_str: Vec<String> = elems
                      .iter()
                      .map(|e| self.emit_expr(e, current_fn))
                      .collect();
                  return format!(".{} = {{ {} }}", name, elems_str.join(", "));
                }
              }
              let val_str = self.emit_expr(val, current_fn);
              format!(".{} = {}", name, val_str)
            })
            .collect();
        format!("({}){{ {} }}", struct_name, fields_str.join(", "))
      }
    }
  }

  /// Normalize a literal index expression: negative values are
  /// wrapped from the array end (`-1` → `size - 1`).  Returns
  /// `None` when the index is not a compile-time literal.
  fn normalize_literal_index(&self, index: &Expr, target: &Expr) -> Option<String> {
    let sz = match self.typeof_expr(target) {
      Some(Type::TyFixedArray(_, n)) => n,
      _ => return None,
    };
    match index {
      Expr::IntLit(val, _) if *val < 0 => {
        let abs = (-val) as u64;
        if abs <= sz {
          Some((sz - abs).to_string())
        } else {
          None
        }
      }
      Expr::UnaryOp {
        op: UnOp::Neg,
        expr,
        ..
      } => {
        if let Expr::IntLit(val, _) = expr.as_ref() {
          let abs = *val as u64;
          if abs <= sz {
            return Some((sz - abs).to_string());
          }
        }
        None
      }
      Expr::BinaryOp {
        left,
        op: BinOp::Sub,
        right,
        ..
      } => {
        if let Expr::IntLit(0, _) = left.as_ref() {
          if let Expr::IntLit(val, _) = right.as_ref() {
            let abs = *val as u64;
            if abs <= sz {
              return Some((sz - abs).to_string());
            }
          }
        }
        None
      }
      _ => None,
    }
  }

  /// Emit a sub-expression that appears as a child of a binary
  /// operation.  Wrap in parens if the child is itself a binary
  /// op (needed for correct C precedence when parent has lower
  /// precedence than child, e.g. `(a + b) * c`).
  /// Infer the type of an expression for codegen purposes.
  /// Returns `None` when the type cannot be determined.
  /// Result type of a binary arithmetic expression, mirroring the widening rule
  /// used by sema (`arith_result`): the wider integral side wins, and a float
  /// operand makes the whole expression a float. Keeping the two in step matters
  /// for `println`, whose format specifier is derived from this type.
  fn binop_result_type(lt: Type, rt: Type) -> Type {
    if lt == rt {
      return lt;
    }
    let integral_width = |t: &Type| match t {
      Type::I8 | Type::U8 => Some(1u32),
      Type::I16 | Type::U16 => Some(2),
      Type::I32 | Type::U32 => Some(4),
      Type::I64 | Type::U64 => Some(8),
      Type::I128 | Type::U128 => Some(16),
      Type::I256 | Type::U256 => Some(32),
      _ => None,
    };
    let is_float = |t: &Type| matches!(t, Type::F8 | Type::F16 | Type::F32 | Type::F64);
    match (integral_width(&lt), integral_width(&rt)) {
      (Some(l), Some(r)) => {
        if r > l {
          rt
        } else {
          lt
        }
      }
      _ if is_float(&lt) && is_float(&rt) => {
        if lt == Type::F64 || rt == Type::F64 {
          Type::F64
        } else {
          Type::F32
        }
      }
      _ if is_float(&lt) => lt,
      _ if is_float(&rt) => rt,
      _ => lt,
    }
  }

  fn typeof_expr(&self, expr: &Expr) -> Option<Type> {
    match expr {
      Expr::StringLit(..) => Some(Type::String),
      Expr::CharLit(..) => Some(Type::U8),
      Expr::BoolLit(..) => Some(Type::Bool),
      Expr::IntLit(..) => Some(Type::I32),
      Expr::FloatLit(..) => Some(Type::F64),
      Expr::Ident(name, _) => self.lookup_var_type(name),
      Expr::FieldAccess { target, field, .. } => {
        if let Expr::Ident(obj, _) = target.as_ref() {
          if let Some(Type::Struct(sname)) = self.lookup_var_type(obj) {
            return self.lookup_struct_field_type(&sname, field);
          }
        }
        None
      }
      Expr::Call { name, .. } => self.fn_returns.get(name).and_then(|ret| {
        if ret.len() == 1 {
          Some(ret[0].clone())
        } else {
          None
        }
      }),
      Expr::UnaryOp {
        op, expr: sub_expr, ..
      } => {
        let typ = self.typeof_expr(sub_expr);
        match op {
          UnOp::Deref => match typ {
            Some(Type::TyPtr(elem, _)) => Some(*elem),
            _ => typ,
          },
          UnOp::Ref => Some(Type::TyPtr(Box::new(typ.unwrap_or(Type::I32)), false)),
          _ => typ,
        }
      }
      Expr::BinaryOp {
        left, right, op, ..
      } => {
        let lt = self.typeof_expr(left)?;
        if is_string_type(&lt) {
          return match op {
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Gt | BinOp::Le | BinOp::Ge => Some(Type::Bool),
            _ => Some(lt),
          };
        }
        if matches!(
          op,
          BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Gt | BinOp::Le | BinOp::Ge | BinOp::And | BinOp::Or
        ) {
          return Some(Type::Bool);
        }
        // Pointers keep their own type: `p + 1` is still `T *`.
        if matches!(lt, Type::TyPtr(_, _)) {
          return Some(lt);
        }
        match self.typeof_expr(right) {
          Some(rt) => Some(Self::binop_result_type(lt, rt)),
          None => Some(lt),
        }
      }
      Expr::MethodCall {
        target, method, ..
      } => {
        // Qualified package call (`gfx.Window_create(..)`): the signature lives
        // in `foreign_sigs`, keyed by the bare function name.
        if let Expr::Ident(pkg_name, _) = target.as_ref() {
          if self.package_names.contains_key(pkg_name) {
            return self
                .foreign_sigs
                .get(method)
                .and_then(|(_, _, returns)| returns.first().cloned());
          }
        }
        // Struct method call (`w.is_open()`): whatever the method returns.
        match self.typeof_expr(target) {
          Some(Type::Struct(name)) => self
              .fn_returns
              .get(&format!("{}_{}", name, method))
              .and_then(|ret| ret.first().cloned()),
          _ => None,
        }
      }
      Expr::Index { target, .. } => {
        let t = self.typeof_expr(target);
        match t {
          Some(Type::String) | Some(Type::String16) | Some(Type::String32) => {
            Some(Type::U32)
          }
          Some(Type::TyArray(elem, _)) => Some(*elem),
          _ => None,
        }
      }
      _ => None,
    }
  }

  /// Convert a binary operator to its C string representation.
  fn binop_to_str(&self, op: &BinOp) -> &'static str {
    match op {
      BinOp::Add => "+",
      BinOp::Sub => "-",
      BinOp::Mul => "*",
      BinOp::Div => "/",
      BinOp::Mod => "%",
      BinOp::Eq => "==",
      BinOp::Ne => "!=",
      BinOp::Lt => "<",
      BinOp::Gt => ">",
      BinOp::Le => "<=",
      BinOp::Ge => ">=",
      BinOp::And => "&&",
      BinOp::Or => "||",
      BinOp::BitAnd => "&",
      BinOp::BitOr => "|",
      BinOp::BitXor => "^",
      BinOp::Shl => "<<",
      BinOp::Shr => ">>",
    }
  }

  fn emit_binary_child(&mut self, expr: &Expr, current_fn: &str) -> String {
    let s = self.emit_expr(expr, current_fn);
    if matches!(expr, Expr::BinaryOp { .. }) {
      format!("({})", s)
    } else {
      s
    }
  }

  // ── Call emission ────────────────────────────────────────

  /// Emit a function call.
  ///
  /// `println` and `printf` are special-cased to map to C's
  /// `printf` with appropriate formatting.
  fn emit_call(&mut self, name: &str, args: &[Expr], current_fn: &str) -> String {
    if name == "println" {
      self.emit_println(args, current_fn)
    } else if name == "printf" {
      self.emit_printf(args, current_fn)
    } else {
      // Mangle if this is an imported function.
      let c_name = if matches!(self.lookup_var_type(name), Some(Type::TyFnPtr(..))) {
        // A local variable of function-pointer type is called through directly,
        // never mangled. Function-pointer *parameters* are registered in
        // `fn_params`/`fn_returns` under their own name (see `emit_fn_decl`), so
        // the scope lookup is what tells the two apart.
        name.to_string()
      } else if self.fn_returns.contains_key(name) {
        format!("{}_{}", self.current_package, name)
      } else if let Some((m, _, _)) = self.foreign_sigs.get(name) {
        m.clone()
      } else {
        // TODO beware: this unmangles everything which is not in fn_returns/foreign_signs
        name.to_string()
      };

      let returns = self.fn_returns.get(name);
      match returns {
        Some(ret_types) if ret_types.len() > 1 => {
          // Multi-return call in expression context — just emit
          // the call with args (output params handled by DeclAssign).
          let args_str = self.emit_call_args_joined(args, current_fn);
          format!("{}({})", c_name, args_str)
        }
        _ => {
          let args_str = self.emit_call_args_joined(args, current_fn);
          format!("{}({})", c_name, args_str)
        }
      }
    }
  }

  /// Join all call arguments into a comma-separated string.
  fn emit_call_args_joined(&mut self, args: &[Expr], current_fn: &str) -> String {
    args.iter()
        .map(|a| self.emit_expr(a, current_fn))
        .collect::<Vec<_>>()
        .join(", ")
  }

  /// Extract arguments from a `Call` expression (used by multi-assign).
  fn emit_call_args(&mut self, expr: &Expr, current_fn: &str) -> String {
    if let Expr::Call { args, .. } = expr {
      args.iter()
          .map(|a| self.emit_expr(a, current_fn))
          .collect::<Vec<_>>()
          .join(", ")
    } else {
      String::new()
    }
  }

  // ── Built-in print ───────────────────────────────────────

  /// Emit a `println` call as `printf("...\n")`.
  fn emit_println(&mut self, args: &[Expr], current_fn: &str) -> String {
    if args.len() == 1 {
      if let Expr::StringLit(val, _) = &args[0] {
        let escaped = val
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n")
            .replace('\t', "\\t");
        return format!("printf(\"{}\\n\")", escaped);
      }
      if let Expr::Ident(name, _) = &args[0] {
        if let Some(typ) = self.lookup_var_type(name) {
          if typ == Type::String {
            return format!("printf(\"%s\\n\", {}.data)", name);
          }
          if typ == Type::String16 {
            let conv = format!("nitid_string16_to_utf8(&{})", name);
            return format!(
              "{{ nitid_string _nitid_utf8 = {}; printf(\"%s\\n\", _nitid_utf8.data); nitid_string_free(&_nitid_utf8); }}",
              conv
            );
          }
          if typ == Type::String32 {
            let conv = format!("nitid_string32_to_utf8(&{})", name);
            return format!(
              "{{ nitid_string _nitid_utf8 = {}; printf(\"%s\\n\", _nitid_utf8.data); nitid_string_free(&_nitid_utf8); }}",
              conv
            );
          }
        }
      }
      // Handle string-typed expressions (concat, etc.)
      if let Some(typ) = self.typeof_expr(&args[0]) {
        if typ == Type::String {
          let expr_str = self.emit_expr(&args[0], current_fn);
          return format!(
            "{{ nitid_string _nitid_str = {}; printf(\"%s\\n\", _nitid_str.data); nitid_string_free(&_nitid_str); }}",
            expr_str
          );
        }
        if typ == Type::String16 {
          let expr_str = self.emit_expr(&args[0], current_fn);
          return format!(
            "{{ nitid_string16 _nitid_s16 = {}; nitid_string _nitid_utf8 = nitid_string16_to_utf8(&_nitid_s16); printf(\"%s\\n\", _nitid_utf8.data); nitid_string_free(&_nitid_utf8); nitid_string16_free(&_nitid_s16); }}",
            expr_str
          );
        }
        if typ == Type::String32 {
          let expr_str = self.emit_expr(&args[0], current_fn);
          return format!(
            "{{ nitid_string32 _nitid_s32 = {}; nitid_string _nitid_utf8 = nitid_string32_to_utf8(&_nitid_s32); printf(\"%s\\n\", _nitid_utf8.data); nitid_string_free(&_nitid_utf8); nitid_string32_free(&_nitid_s32); }}",
            expr_str
          );
        }
        if let Some(typ) = self.typeof_expr(&args[0]) {
          let (spec, cast) = Codegen::c_print_specifier(&typ);
          let ex = self.emit_expr(&args[0], current_fn);

          let arg = if cast {
            format!("(long long)({})", ex)
          } else {
            ex
          };
          return format!("printf(\"{}\\n\", {})", spec, arg);
        }
      }
    }

    let args_str: Vec<String> = args.iter().map(|a| self.emit_expr(a, current_fn)).collect();
    if args_str.len() == 1 {
      format!("printf(\"%s\\n\", {})", args_str[0])
    } else {
      format!("printf({})", args_str.join(", "))
    }
  }

  /// Emit a `printf` call.
  fn emit_printf(&mut self, args: &[Expr], current_fn: &str) -> String {
    let args_str: Vec<String> = args
        .iter()
        .map(|a| -> String {
          // If the printf arg is an i128/u128 var name, in C it must be type cast to "long long"
          let emitted = self.emit_expr(a, current_fn);
          let typ = self.lookup_var_type(&emitted);
          // eprintln!("emit_printf: var= {}, type={:?}", emitted, typ);
          if matches!(a, Expr::Ident(..)) {
            if typ == Some(Type::I128) {
              return format!("(long long){}", emitted);
            }
            if typ == Some(Type::U128) {
              return format!("(unsigned long long){}", emitted);
            }
          }
          return emitted;
        })
        .collect();

    // .map(|a| self.emit_expr(a, current_fn)).collect();
    format!("printf({})", args_str.join(", "))
  }

  // ── String literal emission ──────────────────────────────

  /// Escape and quote a string literal for C.
  fn emit_string_lit(&self, val: &str) -> String {
    let escaped = val
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\t', "\\t")
        .replace('\r', "\\r")
        .replace('\0', "\\0");
    format!("\"{}\"", escaped)
  }

  /// Emit a char literal as a valid C character constant.
  fn emit_char_lit(&self, val: u8) -> String {
    match val {
      0 => "'\\0'".to_string(),
      b'\n' => "'\\n'".to_string(),
      b'\t' => "'\\t'".to_string(),
      b'\r' => "'\\r'".to_string(),
      b'\\' => "'\\\\'".to_string(),
      b'\'' => "'\\''".to_string(),
      0x20..=0x7e => format!("'{}'", val as char),
      _ => format!("'\\x{:02x}'", val),
    }
  }

  /// Map a Type to the suffix used in nitid_array_from_lit_<suffix>
  /// and nitid_array_get_<suffix> runtime function names.
  fn array_type_suffix(&self, t: &Type) -> &'static str {
    match t {
      Type::I8 => "i8",
      Type::I16 => "i16",
      Type::I32 => "i32",
      Type::I64 => "i64",
      Type::I128 => "i128",
      Type::U8 => "u8",
      Type::U16 => "u16",
      Type::U32 => "u32",
      Type::U64 => "u64",
      Type::U128 => "u128",
      Type::F32 => "f32",
      Type::F64 => "f64",
      Type::Bool => "bool",
      _ => "i32",
    }
  }

  /// Attempt to infer the element type of an array expression.
  fn infer_array_elem_type(&self, expr: &Expr) -> Type {
    self.infer_array_info(expr)
        .map(|(elem, _)| elem)
        .unwrap_or(Type::I32)
  }

  /// Infer both element type and whether the array is sized
  /// (has a compile-time known size).
  fn infer_array_info(&self, expr: &Expr) -> Option<(Type, bool)> {
    match expr {
      Expr::Ident(name, _) => self.lookup_var_type(name).and_then(|t| match t {
        Type::TyFixedArray(elem, _) => Some((*elem, true)),
        Type::TyArray(elem, _) => Some((*elem, false)),
        _ => None,
      }),
      Expr::FieldAccess { target, field, .. } => {
        let target_type = match target.as_ref() {
          Expr::Ident(name, _) => self.lookup_var_type(name),
          _ => None,
        }?;
        match target_type {
          Type::Struct(sname) => {
            self.lookup_struct_field_type(&sname, field)
                .and_then(|t| match t {
                  Type::TyFixedArray(elem, _) => Some((*elem, true)),
                  Type::TyArray(elem, _) => Some((*elem, false)),
                  _ => None,
                })
          }
          _ => None,
        }
      }
      Expr::ArrayLit(elems, _) => {
        if elems.is_empty() {
          None
        } else {
          Some((self.infer_init_type(&elems[0]), false))
        }
      }
      _ => None,
    }
  }

  // ── Scope management ─────────────────────────────────────

  fn push_scope(&mut self) {
    self.scopes.push(HashMap::new());
    self.drop_scopes.push(Vec::new());
  }

  fn pop_scope(&mut self) {
    self.scopes.pop();
    self.drop_scopes.pop();
  }

  /// Record a local variable that must be destroyed when its scope exits.
  ///
  /// Globals live in the base scope (depth 1) and are never dropped here.
  fn register_drop(&mut self, name: &str, typ: &Type) {
    if self.scopes.len() <= 1 {
      return;
    }
    if let Type::Struct(struct_name) = typ {
      if self.drop_structs.contains(struct_name) {
        if let Some(scope) = self.drop_scopes.last_mut() {
          scope.push((name.to_string(), struct_name.clone()));
        }
      }
    }
  }

  /// Emit destructor calls for every scope from `depth` to the innermost one,
  /// each scope in reverse declaration order.
  fn emit_drops_from(&self, depth: usize) -> String {
    let mut s = String::new();
    for scope in self.drop_scopes.iter().skip(depth).rev() {
      for (name, struct_name) in scope.iter().rev() {
        if self.drop_structs.contains(struct_name) {
          s.push_str(&format!("{}{}_drop(&{});\n", self.ind(), struct_name, name));
        }
      }
    }
    s
  }

  /// Emit destructor calls for the innermost scope only.
  fn emit_scope_drops(&self) -> String {
    match self.drop_scopes.len() {
      0 => String::new(),
      len => self.emit_drops_from(len - 1),
    }
  }

  /// True when any active scope holds a variable with a destructor.
  fn has_active_drops(&self) -> bool {
    self.drop_scopes.iter().any(|scope| !scope.is_empty())
  }

  fn declare_var(&mut self, name: &str, typ: Type) {
    if let Some(scope) = self.scopes.last_mut() {
      scope.insert(name.to_string(), typ);
    }
  }

  fn lookup_var_type(&self, name: &str) -> Option<Type> {
    for scope in self.scopes.iter().rev() {
      if let Some(t) = scope.get(name) {
        return Some(t.clone());
      }
    }
    None
  }

  /// Look up the type of a struct field.
  fn lookup_struct_field_type(&self, struct_name: &str, field_name: &str) -> Option<Type> {
    for (name, fields, ..) in &self.struct_defs {
      if name == struct_name {
        return fields
            .iter()
            .find(|f| f.name == field_name)
            .map(|f| f.typ.clone());
      }
    }

    for (name, fields) in &self.imported_struct_defs {
      if name == struct_name {
        return fields
            .iter()
            .find(|f| f.name == field_name)
            .map(|f| f.typ.clone());
      }
    }

    None
  }

  // ── String runtime helpers ───────────────────────────────

  fn emit_string_as_value(&mut self, expr: &Expr, typ: &Type, current_fn: &str) -> String {
    match expr {
      Expr::StringLit(val, _) => {
        let lit = self.emit_string_lit(val);
        match typ {
          Type::String => format!("nitid_string_from({})", lit),
          Type::String16 => format!("nitid_string16_from_utf8({})", lit),
          Type::String32 => format!("nitid_string32_from_utf8({})", lit),
          _ => lit,
        }
      }
      other => self.emit_expr(other, current_fn),
    }
  }

  fn emit_lvalue(&mut self, expr: &Expr, current_fn: &str) -> String {
    match expr {
      Expr::Index { target, index, .. } => {
        let sized = self
            .infer_array_info(target)
            .map(|(_, s)| s)
            .unwrap_or(false);
        if sized {
          return self.emit_expr(expr, current_fn); // arr[i]
        }
        let elem_type = self.infer_array_elem_type(target).c_str(); // eg "i32"
        let target_expr = self.emit_expr(target, current_fn); // eg "foo" (variable name
        let index_literal = self.emit_expr(index, current_fn); // eg "12"
        format!("(({} *){}.data)[{}]", elem_type, target_expr, index_literal)
      }
      _ => self.emit_expr(expr, current_fn),
    }
  }

  fn c_print_specifier(typ: &Type) -> (&str, bool) {
    match typ {
      Type::I128 => ("%lld", true),
      Type::U128 => ("%llu", true),
      Type::I64 => ("%ld", false),
      Type::U64 => ("%lu", false),
      Type::F32 | Type::F64 => ("%f", false),
      Type::U8 | Type::U16 | Type::U32 => ("%u", false),
      _ => ("%d", false),
    }
  }

  fn emit_fn_ptr_decl(&self, f: &FnPtrDecl) -> String {
    let return_list = if f.returns.len() == 1 {
      f.returns[0].c_str()
    } else {
      Cow::Borrowed("void")
    };

    let mut param_list = Vec::new();

    if f.params.len() > 0 {
      for p in &f.params {
        param_list.push(p.c_str());
      }
    }

    // Multi-returns are pointer parameters in transpiled C
    if f.returns.len() > 1 {
      for r in &f.returns {
        param_list.push(format!("{} *", r.c_str()).into())
      }
    }

    let param_list_str = param_list.join(", ");

    format!("typedef {} (* {})({});\n", return_list, f.name, param_list_str)
  }

  pub(crate) fn emit_header(
    &mut self,
    programs: &[Program],
    package_name: &str,
    package_names: &HashMap<String, String>,
  ) -> String {
    self.current_package = package_name.to_string();
    self.fn_returns.clear();
    self.fn_params.clear();
    self.struct_names.clear();
    self.struct_defs.clear();
    self.enum_defs.clear();

    for program in programs {
      for decl in &program.decls {
        match decl {
          Decl::StructDecl(s) => {
            self.struct_names.insert(s.name.clone());
            self.struct_defs.push((
              s.name.clone(), s.fields.clone(), s.packed, s.align, s.is_opaque,
            ));
          }
          Decl::EnumDecl(e) => {
            self.enum_defs.push((e.name.clone(), e.variants.clone()));
          }
          _ => {}
        }
      }
    }

    let guard = format!("NITID_{}_H",
                        package_name.chars()
                            .map(|c| if c.is_ascii_alphanumeric() {
                              c.to_ascii_uppercase()
                            } else {
                              '_'
                            })
                            .collect::<String>());

    let mut header = String::new();
    header.push_str(&format!("#ifndef {}\n#define {}\n\n", guard, guard));
    header.push_str("#include <stdbool.h>\n");
    header.push_str("#include <stddef.h>\n");
    header.push_str("#include \"nitid/types.h\"\n");
    header.push_str("#include \"nitid/string.h\"\n");
    header.push_str("#include \"nitid/string16.h\"\n");
    header.push_str("#include \"nitid/string32.h\"\n");
    header.push_str("#include \"nitid/array.h\"\n");

    // Direct nitid imports, so a header that names another package's structs is self-contained.
    // The import graph is acyclic.
    let mut deps: Vec<String> = Vec::new();
    for program in programs {
      for import in &program.imports {
        let key = import.alias.as_deref().unwrap_or(&import.name);
        let declared = package_names
            .get(key)
            .or_else(|| package_names.get(&import.name))
            .cloned()
            .unwrap_or_else(|| import.name.clone());

        if declared != package_name {
          deps.push(declared);
        }
      }
    }

    deps.sort();
    deps.dedup();
    for dep in &deps {
      header.push_str(&format!("#include \"{}.h\"\n", dep))
    }

    header.push('\n');
    header.push_str(&self.emit_enum_typedefs());
    header.push_str(&self.emit_struct_typedefs());

    // Package functions keep package prefix; methods keep the struct prefix (so far).
    for program in programs {
      for decl in &program.decls {
        match decl {
          Decl::FnDecl(f) if !f.is_external && f.name != "main" => {
            let c_name = format!("{}_{}", package_name, f.name);
            header.push_str(&self.emit_fn_decl(f, &c_name));
            header.push_str(";\n");
          }
          Decl::ImplBlock(imp) => {
            for method in &imp.methods {
              header.push_str(&self.emit_method_decl(&imp, method, true));
              header.push_str(";\n");
            }
          }
          _ => {}
        }
      }
    }

    header.push_str("\n#endif\n");

    tidy_c(header)
  }
}

/// Normalise machine-generated C before it leaves the backend: strip trailing
/// whitespace, collapse runs of blank lines to a single one, and end with
/// exactly one newline. Layout only — tokens and their order never change.
fn tidy_c(code: String) -> String {
  let mut out = String::with_capacity(code.len());
  let mut blank_lines = 0usize;

  for line in code.lines() {
    let line = line.trim_end();
    if line.is_empty() {
      blank_lines += 1;
      if blank_lines > 1 {
        continue;
      }
    } else {
      blank_lines = 0;
    }
    out.push_str(line);
    out.push('\n');
  }

  let trimmed = out.trim_start_matches('\n').trim_end_matches('\n');
  format!("{}\n", trimmed)
}

/// Convert an enum variant value expression to a C integer literal string.
fn enum_value_to_c(expr: &Expr) -> String {
  match expr {
    Expr::IntLit(val, _) => val.to_string(),
    Expr::UnaryOp {
      op: UnOp::Neg,
      expr,
      ..
    } => {
      if let Expr::IntLit(val, _) = expr.as_ref() {
        format!("{}", -val)
      } else {
        "0".to_string()
      }
    }
    Expr::BinaryOp {
      left,
      op: BinOp::Sub,
      right,
      ..
    } => {
      if let Expr::IntLit(0, _) = left.as_ref() {
        if let Expr::IntLit(rval, _) = right.as_ref() {
          return format!("{}", -rval);
        }
      }
      "0".to_string()
    }
    _ => "0".to_string(),
  }
}
