fn main() {
    pack_languages();
    pack_upkeep();
    pack_says();
    news();
    println!("cargo:rustc-env=ADAREVA_VERSION={}", version());
    println!("cargo:rerun-if-changed=res/app.rc");
    println!("cargo:rerun-if-changed=res/app.manifest");
    println!("cargo:rerun-if-changed=res/adareva.ico");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    }
    let store = std::env::var_os("CARGO_FEATURE_STORE").is_some();
    let arm = std::env::var("CARGO_CFG_TARGET_ARCH").is_ok_and(|a| a == "aarch64");
    let rc = if store || arm { other_resources(store, arm) } else { app_resources() };
    embed_resource::compile(rc, embed_resource::NONE)
        .manifest_required()
        .expect("failed to compile res/app.rc");
}

fn news() {
    let places = [
        "../SURUMLER.md",
    ];
    let found = places.iter().find(|p| std::path::Path::new(p).is_file());
    if let Some(file) = found {
        println!("cargo:rerun-if-changed={file}");
    }
    let text = found.map(|p| std::fs::read_to_string(p).expect("the releases")).unwrap_or_default();
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    std::fs::write(out.join("news.md"), text).expect("the news");
}

fn version() -> String {
    let whole = std::env::var("CARGO_PKG_VERSION").expect("the version").replace('+', ".");
    match whole.strip_suffix(".0") {
        Some(two) if two.split('.').count() == 2 => two.into(),
        _ => whole,
    }
}

fn app_resources() -> std::path::PathBuf {
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    let res = std::env::current_dir().expect("the project's folder").join("res");
    let version = version();
    let four = version.split('.').chain(["0"; 4]).take(4).collect::<Vec<_>>().join(",");
    let mut text = std::fs::read_to_string("res/app.rc").expect("app.rc");
    for file in ["app.manifest", "adareva.ico"] {
        assert_eq!(text.matches(file).count(), 1, "one {file}");
        text = text.replace(file, &res.join(file).display().to_string().replace('\\', "/"));
    }
    text = text.replace("0,0,0,0", &four).replace("0.0.0", &version);
    std::fs::write(out.join("app.rc"), text).expect("app.rc");
    out.join("app.rc")
}

fn other_resources(store: bool, arm: bool) -> std::path::PathBuf {
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    let here = std::env::current_dir().expect("the project's folder");
    let manifest = std::fs::read_to_string("res/app.manifest").expect("app.manifest");
    let kept: Vec<&str> = manifest.lines().filter(|l| !(store && l.trim_start().starts_with("<msix "))).collect();
    assert_eq!(kept.len() + usize::from(store), manifest.lines().count(), "one <msix> line");
    let (x64, arm64) = ("processorArchitecture=\"amd64\"", "processorArchitecture=\"arm64\"");
    let text = kept.join("\n");
    assert_eq!(text.matches(x64).count(), 1, "one processor");
    let text = if arm { text.replace(x64, arm64) } else { text };
    std::fs::write(out.join("other.manifest"), text).expect("other.manifest");
    let path = |p: std::path::PathBuf| p.display().to_string().replace('\\', "/");
    let rc = format!("1 24 \"{}\"\n1 ICON \"{}\"\n", path(out.join("other.manifest")), path(here.join("res/adareva.ico")));
    std::fs::write(out.join("other.rc"), rc).expect("other.rc");
    out.join("other.rc")
}

fn pack_languages() {
    println!("cargo:rustc-check-cfg=cfg(plain_languages)");
    if !cfg!(windows) {
        println!("cargo:rustc-cfg=plain_languages");
    }
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    println!("cargo:rerun-if-changed=src/i18n/lang");
    for file in std::fs::read_dir("src/i18n/lang").expect("the languages") {
        let file = file.expect("a language").path();
        println!("cargo:rerun-if-changed={}", file.display());
        let text = std::fs::read(&file).expect("a language");
        let name = file.with_extension("packed");
        std::fs::write(out.join(name.file_name().expect("its name")), pack(&text)).expect("a packed language");
    }
}

fn pack_upkeep() {
    let mut all = Vec::new();
    for part in ["araclar", "adareva"] {
        let file = format!("src/upkeep/bakim/{part}.ps1");
        println!("cargo:rerun-if-changed={file}");
        let text = std::fs::read(&file).expect("the maintenance's script");
        all.extend_from_slice(text.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&text));
        all.push(b'\n');
    }
    let table = "src/upkeep/bakim/ingilizce.tsv";
    println!("cargo:rerun-if-changed={table}");
    let mut english = String::from_utf8(all.clone()).expect("the script in UTF-8");
    for line in std::fs::read_to_string(table).expect("the script's words in English").lines() {
        let (turkish, words) = line.split_once('\t').expect("a tab between the two");
        assert!(english.contains(turkish), "the script doesn't say {turkish}");
        english = english.replace(turkish, words);
    }
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    for (name, script) in [("bakim-tr.packed", &all[..]), ("bakim-en.packed", english.as_bytes())] {
        std::fs::write(out.join(name), miniz_oxide::deflate::compress_to_vec(script, 10)).expect("the packed script");
    }
}

fn pack_says() {
    let file = "src/tools/filee/says.txt";
    println!("cargo:rerun-if-changed={file}");
    let text = std::fs::read(file).expect("the converter's answers");
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    std::fs::write(out.join("says.packed"), miniz_oxide::deflate::compress_to_vec(&text, 10)).expect("the packed answers");
}

#[cfg(windows)]
#[link(name = "cabinet", kind = "raw-dylib")]
unsafe extern "system" {
    fn CreateCompressor(algorithm: u32, allocation: *const std::ffi::c_void, handle: *mut isize) -> i32;
    fn Compress(handle: isize, data: *const u8, size: usize, out: *mut u8, room: usize, written: *mut usize) -> i32;
    fn CloseCompressor(handle: isize) -> i32;
}

#[cfg(not(windows))]
fn pack(data: &[u8]) -> Vec<u8> {
    data.to_vec()
}

#[cfg(windows)]
fn pack(data: &[u8]) -> Vec<u8> {
    const LZMS: u32 = 5;
    let (mut handle, mut size) = (0isize, 0usize);
    let mut out = vec![0u8; data.len() + 4096];
    unsafe {
        assert!(CreateCompressor(LZMS, std::ptr::null(), &mut handle) != 0, "Windows' compression");
        assert!(Compress(handle, data.as_ptr(), data.len(), out.as_mut_ptr(), out.len(), &mut size) != 0, "packing a language");
        CloseCompressor(handle);
    }
    out.truncate(size);
    out
}
