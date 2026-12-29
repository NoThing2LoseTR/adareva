fn main() {
    let whole = std::env::var("CARGO_PKG_VERSION").expect("the version").replace('+', ".");
    let version = whole.strip_suffix(".0").filter(|two| two.split('.').count() == 2).unwrap_or(&whole);
    println!("cargo:rustc-env=ADAREVA_VERSION={version}");
    println!("cargo:rerun-if-changed=build.rs");
    news();
}

fn news() {
    let places = [
        "../../SURUMLER.md",
    ];
    let found = places.iter().find(|p| std::path::Path::new(p).is_file());
    if let Some(file) = found {
        println!("cargo:rerun-if-changed={file}");
    }
    let text = found.map(|p| std::fs::read_to_string(p).expect("the releases")).unwrap_or_default();
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    std::fs::write(out.join("news.md"), text).expect("the news");
}
