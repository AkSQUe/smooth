//! Gives the program its icon, its manifest and what Explorer says about it.
fn main() {
    println!("cargo:rerun-if-changed=res");
    // Set by an update from the repository; a build by hand knows only where the repository is.
    let var = |k: &str| {
        println!("cargo:rerun-if-env-changed={k}");
        std::env::var(k).ok()
    };
    let repo = || std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default()).join(r"..\..").to_string_lossy().into_owned();
    println!("cargo:rustc-env=SMOOTH_COMMIT={}", var("SMOOTH_COMMIT").unwrap_or_default());
    println!("cargo:rustc-env=SMOOTH_REPO={}", var("SMOOTH_REPO").unwrap_or_else(repo));
    let mut r = winresource::WindowsResource::new();
    r.set_icon("res/smooth.ico")
        .set_manifest_file("res/smooth.manifest")
        .set("ProductName", "Smooth")
        .set("FileDescription", "Smooth")
        .set("CompanyName", "Smooth contributors")
        .set("OriginalFilename", "smooth.exe")
        .set("InternalName", "smooth")
        .set("LegalCopyright", "Smooth contributors, GPL-3.0");
    if let Err(e) = r.compile() {
        // The program works without it, for those who build without the resource compiler.
        println!("cargo:warning=no icon: {e}");
    }
}
