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
