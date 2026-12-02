//! Bundled standard-library packages: materialisation, imports, shadowing.

use std::fs;
use std::path::{Path, PathBuf};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "nitid-stdlib-test-{}-{}",
        std::process::id(),
        name
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create scratch dir");
    dir
}

#[test]
fn embedded_stdlib_materialises_packages() {
    let root = nitid::stdlib::materialize_embedded_stdlib().expect("materialise stdlib");

    for package in ["sdl", "gl", "gfx"] {
        let dir = root.join(package);
        assert!(dir.is_dir(), "missing bundled package '{}'", package);
        assert!(
            fs::read_dir(&dir)
                .expect("read package dir")
                .any(|entry| entry.ok().is_some_and(|e| e.path().extension().is_some_and(|x| x == "nt"))),
            "bundled package '{}' has no .nt files",
            package
        );
    }
}

#[test]
fn bundled_gfx_import_compiles_to_c() {
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("samples/stdlib_packages.nt");
    let source = fs::read_to_string(&sample).expect("read stdlib sample");
    let (_, files, _) =
        nitid::compile(&sample.to_string_lossy(), &source, "").expect("compile stdlib sample");

    let all_c: String = files.iter().map(|f| f.content.as_str()).collect();
    assert!(all_c.contains("Canvas_fill"), "gfx Canvas was not emitted");
    assert!(all_c.contains("sdl_event_type"), "sdl event wrapper was not emitted");
    assert!(all_c.contains("gl_clear"), "gl wrapper was not emitted");
}

#[test]
fn local_package_shadows_bundled_package() {
    let dir = scratch("shadow");
    let local_pkg = dir.join("gfx");
    fs::create_dir_all(&local_pkg).expect("create local gfx");
    fs::write(
        local_pkg.join("gfx.nt"),
        "package gfx;\nfn marker() -> int { return 7; }\n",
    )
    .expect("write local gfx");

    let main = dir.join("main.nt");
    let source = "import gfx;\nprintf(\"%d\\n\", gfx.marker());\n";
    fs::write(&main, source).expect("write main");

    let (_, files, _) = nitid::compile(&main.to_string_lossy(), source, "")
        .expect("local package should compile");

    let all_c: String = files.iter().map(|f| f.content.as_str()).collect();
    assert!(all_c.contains("gfx_marker"), "local gfx was not used:\n{}", all_c);
    assert!(!all_c.contains("Canvas_fill"), "bundled gfx leaked into local import");

    let _ = fs::remove_dir_all(&dir);
}
