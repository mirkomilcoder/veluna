fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let mut resources = winresource::WindowsResource::new();
    // The DLL is loaded into other programs: complete publisher details, as
    // on veluna.exe, are what antivirus heuristics expect (issue #82), and
    // code signing checks that every signed file names the same product.
    resources.set("ProductName", "Veluna");
    resources.set("FileDescription", "Veluna genie minimize hook");
    resources.set("CompanyName", "Mirkomil Noraliyev");
    resources.set("LegalCopyright", "Copyright (c) 2026 Mirkomil Noraliyev");
    resources.set("OriginalFilename", "veluna_hook.dll");
    resources.set("InternalName", "veluna_hook");
    if let Err(error) = resources.compile() {
        println!("cargo:warning=no se pudieron incrustar los recursos: {error}");
    }
}
