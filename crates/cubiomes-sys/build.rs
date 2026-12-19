//! Compiles cubiomes (the xpple fork, vendored as a submodule) plus our shim.
//!
//! The fork uses C99 variable-length arrays, which MSVC's `cl` cannot compile,
//! so on MSVC targets we build with `clang-cl` (LLVM), whose objects link with
//! the MSVC toolchain as usual. The source list is read from the fork's own
//! CMakeLists.txt so new upstream files are picked up automatically.

use std::path::{Path, PathBuf};

fn main() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let vendor = root.join("vendor").join("cubiomes");
    let shim = root.join("shim");
    let cmake = vendor.join("CMakeLists.txt");
    if !cmake.exists() {
        panic!("cubiomes sources not found at {}. Run `git submodule update --init`.", vendor.display());
    }

    let sources = cmake_sources(&cmake);
    assert!(sources.iter().any(|s| s == "generator.c"), "unexpected CMakeLists.txt layout in {}", cmake.display());

    let mut build = cc::Build::new();
    build.include(&vendor).include(&shim).warnings(false).opt_level(3);
    for s in &sources {
        build.file(vendor.join(s));
    }
    build.file(shim.join("shim.c"));

    let target = std::env::var("TARGET").unwrap_or_default();
    if target.contains("msvc") {
        let clang = find_clang_cl().unwrap_or_else(|| {
            panic!(
                "clang-cl not found. cubiomes needs LLVM's clang-cl on Windows (MSVC cannot compile it).\n\
                 Install it with `winget install LLVM.LLVM`, or set SEEDMAP_CLANG_CL to clang-cl.exe."
            )
        });
        build.compiler(clang);
        build.flag("/clang:-fwrapv");
        build.flag("/clang:-w");
        build.define("_CRT_SECURE_NO_WARNINGS", None);
    } else {
        build.flag_if_supported("-fwrapv");
    }
    build.compile("cubiomes");

    println!("cargo:rerun-if-changed=shim/shim.c");
    println!("cargo:rerun-if-changed=shim/shim.h");
    println!("cargo:rerun-if-changed=vendor/cubiomes/CMakeLists.txt");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=SEEDMAP_CLANG_CL");
}

/// The `.c` entries of `set(SOURCES ...)` in the fork's CMakeLists.txt.
fn cmake_sources(path: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(path).expect("read CMakeLists.txt");
    let start = text.find("set(SOURCES").expect("no set(SOURCES in CMakeLists.txt") + "set(SOURCES".len();
    let end = start + text[start..].find(')').expect("unterminated set(SOURCES");
    text[start..end]
        .split_whitespace()
        .filter(|s| s.ends_with(".c"))
        .map(str::to_string)
        .collect()
}

fn find_clang_cl() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("SEEDMAP_CLANG_CL") {
        return Some(PathBuf::from(p));
    }
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            let p = dir.join("clang-cl.exe");
            if p.is_file() {
                return Some(p);
            }
        }
    }
    let mut candidates = vec![PathBuf::from(r"C:\Program Files\LLVM\bin\clang-cl.exe")];
    for vs in [r"C:\Program Files\Microsoft Visual Studio", r"C:\Program Files (x86)\Microsoft Visual Studio"] {
        if let Ok(years) = std::fs::read_dir(vs) {
            for y in years.flatten() {
                if let Ok(eds) = std::fs::read_dir(y.path()) {
                    for e in eds.flatten() {
                        candidates.push(e.path().join(r"VC\Tools\Llvm\x64\bin\clang-cl.exe"));
                    }
                }
            }
        }
    }
    candidates.into_iter().find(|p| p.is_file())
}
