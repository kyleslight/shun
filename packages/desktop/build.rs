use std::{env, process::Command};

fn main() {
    println!("cargo:rerun-if-env-changed=SHUN_DESKTOP_VERSION");
    let version =
        env::var("SHUN_DESKTOP_VERSION").unwrap_or_else(|_| env!("CARGO_PKG_VERSION").into());
    println!("cargo:rustc-env=SHUN_BUNDLE_VERSION={version}");
    let target = env::var("CARGO_CFG_TARGET_OS").unwrap();
    if target == "windows" {
        println!("cargo:rerun-if-changed=shun.rc");
        println!("cargo:rerun-if-changed=../../resources/app-icon.ico");
        embed_resource::compile("shun.rc", embed_resource::ParamsIncludeDirs(["../../resources"]))
            .manifest_required()
            .expect("Failed to embed the Shun application icon");
    }
    if target != "macos" {
        return;
    }
    println!("cargo:rerun-if-changed=Screenshot.swift");
    println!("cargo:rerun-if-changed=PreviewPage.swift");
    let out = env::var("OUT_DIR").unwrap();
    let arch = match env::var("CARGO_CFG_TARGET_ARCH").unwrap().as_str() {
        "aarch64" => "arm64",
        "x86_64" => "x86_64",
        _ => panic!("Unsupported Mac architecture"),
    };
    assert!(
        Command::new("swiftc")
            .args([
                "-O",
                "-target",
                &format!("{arch}-apple-macosx12.0"),
                "-parse-as-library",
                "-emit-library",
                "-static",
                "Screenshot.swift",
                "PreviewPage.swift",
                "-o",
                &format!("{out}/libShunCapture.a")
            ])
            .status()
            .unwrap()
            .success()
    );
    println!("cargo:rustc-link-search=native={out}");
    println!("cargo:rustc-link-search=native=/usr/lib/swift");
    println!("cargo:rustc-link-lib=static=ShunCapture");
    println!("cargo:rustc-link-lib=framework=Carbon");
    println!("cargo:rustc-link-lib=framework=WebKit");
}
