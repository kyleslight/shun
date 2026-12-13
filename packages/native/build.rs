fn main() {
    println!("cargo:rerun-if-env-changed=SHUN_DESKTOP_VERSION");
    let version = std::env::var("SHUN_DESKTOP_VERSION")
        .unwrap_or_else(|_| env!("CARGO_PKG_VERSION").into());
    println!("cargo:rustc-env=SHUN_BUNDLE_VERSION={version}");
}
