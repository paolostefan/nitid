/// Integration test: the showcase examples must keep compiling.
///
/// `examples/` is separate from `samples/`: the samples are the compiler's test
/// corpus, the examples are the programs the README points at. They still have
/// to pass the same pipeline, or the gallery bit-rots.
mod common;

#[test]
fn all_examples_compile() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    let files = std::fs::read_dir(&dir)
        .expect("examples/ must exist")
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "nt"))
        .count();

    assert!(files > 0, "examples/ has no .nt files");

    let failures = common::run_ok_batch(&dir.to_string_lossy());
    assert!(
        failures.is_empty(),
        "Example compilation failures:\n  {}",
        failures.join("\n  ")
    );
}
