fn main() {
    println!("cargo:rustc-link-arg=-Wl,-rpath,/usr/lib/swift");
    let dir = std::env::var("OUT_DIR").unwrap();
    let swift = format!("{dir}/features.o");
    assert!(std::process::Command::new("xcrun")
        .args([
            "swiftc",
            "-target",
            "arm64-apple-macosx15.0",
            "-parse-as-library",
            "-whole-module-optimization",
            "-O",
            "-module-cache-path",
            &format!("{dir}/cache"),
            "-emit-object",
            "src/Text.swift",
            "src/Capture.swift",
            "-o",
            &swift
        ])
        .status()
        .unwrap()
        .success());
    println!("cargo:rustc-link-arg={swift}");
    println!("cargo:rustc-link-search=native=/usr/lib/swift");
    let sdk = std::process::Command::new("xcrun")
        .arg("--show-sdk-path")
        .output()
        .unwrap();
    println!(
        "cargo:rustc-link-search=native={}/usr/lib/swift",
        String::from_utf8(sdk.stdout).unwrap().trim()
    );
    println!("cargo:rerun-if-changed=src/Text.swift");
    println!("cargo:rerun-if-changed=src/Capture.swift");
    let path = std::env::var("OUT_DIR").unwrap() + "/ui.o";
    assert!(std::process::Command::new("xcrun")
        .args([
            "clang",
            "-fobjc-arc",
            "-fblocks",
            "-Wall",
            "-c",
            "src/ui.m",
            "-o",
            &path
        ])
        .status()
        .unwrap()
        .success());
    println!("cargo:rustc-link-arg={path}");
    for f in ["AppKit", "Foundation", "Carbon", "Vision"] {
        println!("cargo:rustc-link-lib=framework={f}");
    }
    println!("cargo:rerun-if-changed=src/ui.m");
}
