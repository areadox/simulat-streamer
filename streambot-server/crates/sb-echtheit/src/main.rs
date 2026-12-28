//! Prüft einen Nachweis genauso wie das installierte Programm: `sb-echtheit <Datei> <Nachweis> [<Branch>]`.
//! Der Workflow ruft das vor dem Veröffentlichen auf. Sonst fiele erst bei den Benutzern auf, dass
//! das Programm einen Nachweis nicht versteht.

use anyhow::{Context, Result};

#[tokio::main]
async fn main() -> Result<()> {
    // zeigt, falls die Schlüssel von Sigstore nicht aus dem Netz kamen
    tracing_subscriber::fmt().init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [datei, nachweis, rest @ ..] = args.as_slice() else {
        anyhow::bail!("Aufruf: sb-echtheit <Datei> <Nachweis> [<Branch>]");
    };
    let branch = rest.first().map_or(sb_echtheit::BRANCH, String::as_str);
    let ablage = std::env::temp_dir().join("sb-echtheit");
    let schluessel = sb_echtheit::schluessel(&reqwest::Client::new(), &ablage).await?;
    let inhalt = std::fs::read(datei).with_context(|| datei.clone())?;
    let text = std::fs::read_to_string(nachweis).with_context(|| nachweis.clone())?;
    sb_echtheit::pruefen(&inhalt, &text, &schluessel, branch)?;
    println!("{datei} ist echt ({branch})");
    Ok(())
}
