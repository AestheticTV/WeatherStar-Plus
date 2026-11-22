//! Builds the WeatherSTAR Plus icon and version details into every program of the project
//! (wsplus.exe and extract.exe), so Explorer, the taskbar and Alt+Tab show them.

fn main() {
    println!("cargo:rerun-if-changed=assets/icon/wsplus.ico");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon/wsplus.ico")
            .set("ProductName", "WeatherSTAR Plus")
            .set("FileDescription", "WeatherSTAR Plus")
            .set("CompanyName", "WeatherSTAR Plus")
            .set("LegalCopyright", "WeatherSTAR Plus; personality artwork belongs to its creators (see About)");
        if let Err(e) = res.compile() {
            // Without the Windows SDK the programs still build, just without the icon.
            println!("cargo:warning=icon not embedded: {e}");
        }
    }
}
