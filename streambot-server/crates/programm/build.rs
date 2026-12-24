//! Symbol und Angaben für die Eigenschaften der .exe.

fn main() {
    println!("cargo:rerun-if-changed=simulat-streamer.ico");
    for v in ["NUMMER", "COMMIT", "TEXT", "ZEIT", "TWITCH_CLIENT_ID"] {
        println!("cargo:rerun-if-env-changed=SIMULAT_{v}");
    }
    #[cfg(windows)]
    {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("simulat-streamer.ico")
            .set("ProductName", "Simulat-Streamer")
            .set("FileDescription", "Simulat-Streamer")
            .set("CompanyName", "areadox");
        r.compile().expect("Symbol einbetten");
    }
}
