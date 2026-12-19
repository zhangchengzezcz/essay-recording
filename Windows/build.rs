fn main() {
    // Read the same control IDs as the Win32 resource compiler.
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let header = std::fs::read_to_string("resources/control_ids.h").unwrap();
    let mut constants = String::new();
    for line in header.lines() {
        let fields: Vec<_> = line.split_whitespace().collect();
        if let ["#define", name, value] = fields.as_slice() {
            constants.push_str(&format!("pub const {name}: i32 = {value};\n"));
        }
    }
    std::fs::write(out.join("control_ids.rs"), constants).unwrap();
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
        .file("native/reader.cpp")
        .file("native/layout.cpp")
        .file("native/record_button.cpp")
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
