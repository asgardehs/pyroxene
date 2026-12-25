// Puts the Pyroxene icon on the program file (Windows). If the resource compiler isn't
// available the build still succeeds; the window icon is set at run time either way.
fn main() {
    println!("cargo:rerun-if-changed=assets/brand/pyroxene.ico");
    // cfg(windows) is the machine doing the build, the only one winresource is there for;
    // CARGO_CFG_TARGET_OS is the system the program is for
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/brand/pyroxene.ico");
        res.set("ProductName", "Pyroxene");
        res.set("FileDescription", "Pyroxene Markdown editor");
        if let Err(e) = res.compile() {
            println!("cargo:warning=program icon not embedded: {e}");
        }
    }
}
