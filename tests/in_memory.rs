//! `compile_source` is the filesystem-free entry point (WASM playground, embedders).
//!
//! It must produce exactly the same C as `compile` for a source without imports,
//! and reject `import` instead of searching the disk.

use std::fs;

fn read_sample(name: &str) -> String {
    fs::read_to_string(format!("{}/samples/{}", env!("CARGO_MANIFEST_DIR"), name))
        .unwrap_or_else(|e| panic!("cannot read sample '{}': {}", name, e))
}

fn fingerprint(files: &[nitid::codegen::CFile]) -> Vec<(String, String)> {
    files
        .iter()
        .map(|f| (f.path.clone(), f.content.clone()))
        .collect()
}

#[test]
fn in_memory_matches_on_disk_output() {
    let source = read_sample("hello.nt");

    let (_, disk_files, disk_cmake) =
        nitid::compile("samples/hello.nt", &source, "c_src").expect("compile");
    let (_, memory_files, memory_cmake) =
        nitid::compile_source("samples/hello.nt", &source).expect("compile_source");

    assert_eq!(disk_cmake, memory_cmake, "CMake output differs");
    assert_eq!(
        fingerprint(&disk_files),
        fingerprint(&memory_files),
        "generated C differs"
    );
}

#[test]
fn scope_drops_are_not_emitted_after_return() {
    let source = read_sample("drop_scope.nt");
    let (_, files, _) = nitid::compile_source("samples/drop_scope.nt", &source)
        .expect("compile_source");
    let generated: String = files
        .iter()
        .map(|f| f.content.as_str())
        .collect::<Vec<_>>()
        .join("\n");

    let lines: Vec<&str> = generated.lines().collect();
    for (i, line) in lines.iter().enumerate() {
        if line.trim_start().starts_with("return") {
            let next = lines[i + 1..].iter().find(|l| !l.trim().is_empty());
            assert!(
                !next.is_some_and(|l| l.contains("_drop(")),
                "destructor call follows a return, which already emitted it:\n{}",
                line
            );
        }
    }
}

#[test]
fn generated_c_is_tidy() {
    let source = "\
struct P { x: i32; };
fn main {
  i32 n = 0;
  while (n < 2) {
    if (n == 0) {
      n++;
    }
    n++;
  }
  println(\"done\");
}
";
    let (_, files, _) = nitid::compile_source("tidy.nt", source).expect("compile_source");
    let c = &files[0].content;

    assert!(c.contains("typedef struct P {\n  i32 x;\n} P;"), "struct layout:\n{}", c);
    assert!(
        c.contains("        n++;\n"),
        "nested statements should be indented by depth:\n{}",
        c
    );
    for line in c.lines() {
        assert_eq!(line, line.trim_end(), "trailing whitespace in:\n{}", c);
    }
    assert!(!c.contains("\n\n\n"), "blank-line runs should collapse:\n{}", c);
    assert!(c.ends_with('\n') && !c.ends_with("\n\n"), "one trailing newline:\n{}", c);
}

#[test]
fn in_memory_rejects_imports() {
    let err = match nitid::compile_source("inline.nt", "import gfx as g;\nfn main {}\n") {
        Ok(_) => panic!("imports must be rejected"),
        Err(err) => err,
    };

    assert_eq!(err.phase, nitid::diagnostic::Phase::Import);
    assert!(
        err.message.contains("single-file"),
        "unexpected message: {}",
        err.message
    );
    assert!(err.hint.is_some(), "the rejection should carry a hint");
}
