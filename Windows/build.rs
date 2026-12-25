fn main() {
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    println!("cargo:rustc-link-arg=/MANIFEST:NO");
    println!("cargo:rerun-if-changed=native");
    println!("cargo:rerun-if-changed=resources");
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
        "windowsapp",
        "comctl32",
        "shell32",
        "mfplat",
        "mfreadwrite",
        "mfuuid",
        "ole32",
        "oleaut32",
        "user32",
        "gdi32",
        "uuid",
        "wintrust",
        "crypt32",
    ] {
        println!("cargo:rustc-link-lib={lib}");
    }
    let res = out.join("app.res");
    assert!(std::process::Command::new("rc.exe")
        .args(["/nologo", "/fo"])
        .arg(&res)
        .arg("resources/app.rc")
        .status()
        .unwrap()
        .success());
    println!("cargo:rustc-link-arg={}", res.display());
}
