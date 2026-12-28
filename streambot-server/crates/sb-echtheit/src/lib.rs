//! Prüft, ob eine Datei wirklich vom Workflow dieses Projekts auf GitHub gebaut wurde.
//!
//! GitHub stellt dafür beim Veröffentlichen einen Nachweis aus („Artifact Attestation“). Einen eigenen
//! Schlüssel gibt es nicht, also auch keinen, der verloren gehen oder gestohlen werden kann: Der
//! Workflow weist sich bei Sigstore aus und bekommt ein Zertifikat, das nur ein paar Minuten gilt.
//! Darin stehen Repo, Branch und Workflow, und jede Unterschrift landet in einem öffentlichen
//! Verzeichnis. Eine ausgetauschte Datei im Release fällt damit auf. Wer Änderungen auf `main` bringen
//! darf, bekommt dagegen einen gültigen Nachweis.

use anyhow::{Context, Result, ensure};
use sigstore_trust_root::{SigstoreInstance, TrustedRoot, TufConfig};
use sigstore_types::Bundle;
use sigstore_verify::{IdentityMatcher, VerificationPolicy, verify};
use std::path::Path;
use std::time::Duration;

const AUSSTELLER: &str = "https://token.actions.githubusercontent.com";
const WORKFLOW: &str =
    "https://github.com/areadox/simulat-streamer/.github/workflows/programm-freigeben.yaml";
/// Feste Nummern des Repos und seines Besitzers bei GitHub. Den Namen könnte nach einer Umbenennung
/// jemand anderes bekommen, die Nummern nicht. Außerdem darf jedes fremde Repo unseren Workflow
/// aufrufen; dann steht im Nachweis dessen Nummer.
const REPO: &str = "1510115027";
const BESITZER: &str = "26746473";
/// Nur dieser Branch wird veröffentlicht.
pub const BRANCH: &str = "refs/heads/main";

/// Die Schlüssel, mit denen Sigstore selbst unterschreibt. Sie wechseln ab und zu, deshalb kommen
/// sie nach Möglichkeit frisch aus dem Netz (gesichert mit TUF). Geht das nicht, gelten die
/// mitgelieferten, damit ein Ausfall dort kein Update verhindert.
pub async fn schluessel(http: &reqwest::Client, ablage: &Path) -> Result<TrustedRoot> {
    let config = TufConfig::production()
        .with_http_client(http.clone())
        .with_cache_dir(ablage.into());
    let grund =
        match tokio::time::timeout(Duration::from_secs(40), TrustedRoot::from_tuf(config)).await {
            Ok(Ok(k)) => return Ok(k),
            Ok(Err(e)) => e.to_string(),
            Err(_) => "keine Antwort".into(),
        };
    tracing::warn!("Schlüssel von Sigstore nicht geladen, nehme die mitgelieferten: {grund}");
    Ok(TrustedRoot::from_embedded(SigstoreInstance::PublicGood)?)
}

/// Gehört `nachweis` zu `datei`, und stammt er aus unserem Workflow auf `branch`?
pub fn pruefen(datei: &[u8], nachweis: &str, schluessel: &TrustedRoot, branch: &str) -> Result<()> {
    let nachweis: Bundle = serde_json::from_str(nachweis).context("Nachweis nicht lesbar")?;
    let wer = VerificationPolicy::new(
        IdentityMatcher::Uri(format!("{WORKFLOW}@{branch}")),
        AUSSTELLER,
    );
    let ergebnis = verify(datei, &nachweis, &wer, schluessel)?;
    let angaben = &ergebnis
        .certificate()
        .context("Nachweis ohne Zertifikat")?
        .ci_claims;
    for (was, ist, soll) in [
        ("Repo", &angaben.source_repository_identifier, REPO),
        (
            "Besitzer",
            &angaben.source_repository_owner_identifier,
            BESITZER,
        ),
        ("Branch", &angaben.source_repository_ref, branch),
        ("Rechner", &angaben.runner_environment, "github-hosted"),
    ] {
        ensure!(
            ist.as_deref() == Some(soll),
            "{was} im Nachweis ist {}, erwartet {soll}",
            ist.as_deref().unwrap_or("leer")
        );
    }
    Ok(())
}
