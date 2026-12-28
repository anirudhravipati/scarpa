// Build script for the Scarpa kernel spike cdylib.
//
// 1. Compiles cpp/occt_shim.cpp (OCCT 8.0.2 C++ shim) with the MSVC toolset
//    found by the `cc` crate and statically links it into the cdylib.
// 2. Links the OCCT 8.0.2 import libraries from the official Windows/MSVC
//    release (`opencascade-8.0.2-vc14-64`), looked up through OCCT_ROOT or
//    spikes/kernel/build/occt/opencascade-8.0.2-vc14-64 (the path build.ps1
//    extracts to).
//
// Manifold is built by manifold3d-sys (its own build script runs cmake on the
// vendored Manifold 4.0.0 C++ source).

use std::env;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=cpp/occt_shim.cpp");
    println!("cargo:rerun-if-env-changed=OCCT_ROOT");

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let occt_root = match env::var("OCCT_ROOT") {
        Ok(value) if !value.is_empty() => PathBuf::from(value),
        _ => manifest_dir
            .join("..")
            .join("build")
            .join("occt")
            .join("opencascade-8.0.2-vc14-64"),
    };
    let include_dir = occt_root.join("inc");
    let lib_dir = occt_root.join("win64").join("vc14").join("lib");
    if !include_dir.join("BRepPrimAPI_MakeBox.hxx").exists() {
        panic!(
            "OCCT 8.0.2 headers not found at {} — set OCCT_ROOT or run spikes/kernel/build.ps1 (which extracts the official release there)",
            include_dir.display()
        );
    }

    let mut shim = cc::Build::new();
    shim.cpp(true)
        // OCCT 8.0.2 headers are C++17 (std::in_place_t in NCollection_TListNode):
        // without /std:c++17, MSVC (VS 18 14.51 here) fails with C2061
        // 'in_place_t' and then a cascade of C2989s.
        .std("c++17")
        .include(&include_dir)
        .file("cpp/occt_shim.cpp")
        .opt_level(2)
        .warnings(false);
    shim.compile("occt_shim");

    println!("cargo:rustc-link-search=native={}", lib_dir.display());
    // Toolkits used by the shim (BRepPrimAPI_*: TKPrim, BRepAlgoAPI_Cut: TKBO,
    // BRepOffsetAPI_ThruSections: TKOffset, BRepGProp/BRepCheck_Analyzer:
    // TKTopAlgo, TopExp_Explorer: TKBRep) plus the foundation toolkits they
    // depend on. Import libraries for the release DLLs in win64/vc14/bin.
    for toolkit in [
        "TKernel",
        "TKMath",
        "TKG2d",
        "TKG3d",
        "TKGeomBase",
        "TKBRep",
        "TKGeomAlgo",
        "TKTopAlgo",
        "TKPrim",
        "TKBO",
        "TKBool",
        "TKOffset",
        "TKShHealing",
    ] {
        println!("cargo:rustc-link-lib=dylib={toolkit}");
    }
}
