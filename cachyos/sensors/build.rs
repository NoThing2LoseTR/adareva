fn main() {
    let whole = std::env::var("CARGO_PKG_VERSION").expect("the version").replace('+', ".");
    let version = whole.strip_suffix(".0").filter(|two| two.split('.').count() == 2).unwrap_or(&whole);
    println!("cargo:rustc-env=ADAREVA_VERSION={version}");
    println!("cargo:rerun-if-changed=build.rs");
}
