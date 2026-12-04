//! Bundled standard-library package sources.
//!
//! The repository copy under `stdlib/` is used during development. Installed
//! binaries may not have that directory next to them, so the same sources are
//! embedded here and materialised into a per-version cache directory on first
//! use. Import resolution still sees ordinary files; no virtual filesystem is
//! needed.

use std::fs;
use std::path::PathBuf;
use std::sync::OnceLock;

/// All bundled packages and their files. Paths are relative to the package
/// directory and must match the `package` declaration inside each file.
const PACKAGES: &[(&str, &[(&str, &str)])] = &[
    (
        "sdl",
        &[("sdl.nt", include_str!("../stdlib/sdl/sdl.nt"))],
    ),
    (
        "gl",
        &[("gl.nt", include_str!("../stdlib/gl/gl.nt"))],
    ),
    (
        "gfx",
        &[
            ("arena.nt", include_str!("../stdlib/gfx/arena.nt")),
            ("canvas.nt", include_str!("../stdlib/gfx/canvas.nt")),
            ("gl_objects.nt", include_str!("../stdlib/gfx/gl_objects.nt")),
            ("shader.nt", include_str!("../stdlib/gfx/shader.nt")),
            ("texture.nt", include_str!("../stdlib/gfx/texture.nt")),
            ("window.nt", include_str!("../stdlib/gfx/window.nt")),
        ],
    ),
];

/// Whether the bundled standard library knows `package_name`.
pub fn has_package(package_name: &str) -> bool {
    PACKAGES.iter().any(|(name, _)| *name == package_name)
}

/// Materialise every bundled package into a cache directory and return its
/// root. The directory name includes the crate version so upgrades do not mix
/// old and new sources.
///
/// Writes are idempotent: the files are overwritten on each process start so a
/// previously interrupted write cannot leave a stale package behind.
pub fn materialize_embedded_stdlib() -> Result<PathBuf, String> {
    static ROOT: OnceLock<Result<PathBuf, String>> = OnceLock::new();

    ROOT.get_or_init(|| {
        let root = std::env::temp_dir().join(format!(
            "nitid-stdlib-{}",
            env!("CARGO_PKG_VERSION")
        ));

        for (package, files) in PACKAGES {
            let package_dir = root.join(package);
            fs::create_dir_all(&package_dir).map_err(|e| {
                format!(
                    "failed to create bundled stdlib directory '{}': {}",
                    package_dir.display(),
                    e
                )
            })?;

            for (file_name, content) in *files {
                let path = package_dir.join(file_name);
                fs::write(&path, content).map_err(|e| {
                    format!(
                        "failed to write bundled stdlib file '{}': {}",
                        path.display(),
                        e
                    )
                })?;
            }
        }

        Ok(root)
    })
    .clone()
}
