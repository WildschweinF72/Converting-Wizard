fn main() {
    if !std::env::var("TARGET")
        .unwrap_or_default()
        .contains("windows")
    {
        return;
    }
    let root = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default();
    let resource = std::path::Path::new(&root)
        .join("icon")
        .join("resource.res");
    println!("cargo:rustc-link-arg={}", resource.display());
    println!("cargo:rerun-if-changed=icon/resource.res");
    println!("cargo:rerun-if-changed=icon/converting-wizard.ico");
}
