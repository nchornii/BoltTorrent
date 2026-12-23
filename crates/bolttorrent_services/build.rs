//! `bolttorrent-server`: the icon and version in Explorer's Properties, and the DLLs that wait
//! until they are needed.

#[path = "../windows_app.rs"]
mod windows_app;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    windows_app::embed("bolttorrent-server", "BoltTorrent server");
    let is = |name: &str, value: &str| std::env::var(name).as_deref() == Ok(value);
    if is("CARGO_CFG_TARGET_OS", "windows") && is("CARGO_CFG_TARGET_ENV", "msvc") {
        // Windows tells a program that has user32.dll loaded about a shutdown through its windows
        // only. A task that runs whether anybody is signed in or not has none
        // (`server_mode::signals`). The other two bring user32.dll along.
        for dll in ["user32.dll", "shell32.dll", "ole32.dll"] {
            println!("cargo:rustc-link-arg-bin=bolttorrent-server=/DELAYLOAD:{dll}");
        }
        println!("cargo:rustc-link-arg-bin=bolttorrent-server=delayimp.lib");
    }
}
