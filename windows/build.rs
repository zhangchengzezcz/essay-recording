fn main() {
    println!("cargo:rustc-link-arg=/MANIFEST:NO");
    println!("cargo:rerun-if-changed=native");
    cc::Build::new()
        .cpp(true)
        .std("c++17")
        .flag("/EHsc")
        .flag("/utf-8")
        .define("UNICODE", None)
        .define("_UNICODE", None)
        .file("native/bridge.cpp")
        .compile("recorder");
    for lib in [
        "gdiplus",
        "shell32",
        "mfplat",
        "mfreadwrite",
        "mfuuid",
        "ole32",
        "oleaut32",
        "user32",
        "gdi32",
        "uuid",
    ] {
        println!("cargo:rustc-link-lib={lib}");
    }
    let res = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("app.res");
    assert!(std::process::Command::new("rc.exe")
        .args(["/nologo", "/fo"])
        .arg(&res)
        .arg("native/app.rc")
        .status()
        .unwrap()
        .success());
    println!("cargo:rustc-link-arg={}", res.display());
}
