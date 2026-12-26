//! Twitch mit VOD-Spur: FFmpeg liefert zwei FLV-Ströme (Bild + Live-Tonspur, Bild + VOD-Tonspur),
//! wir senden selbst per RTMP und hängen die VOD-Spur so an, wie OBS es für Twitch tut.

use crate::rtmp::{self, Sender, Tag};
use crate::{
    Multistream, Ziel,
    ffmpeg::{Beendet, einspeisen, ffmpeg, starten},
    schwaerzen, ziel_url,
};
use anyhow::{Context, Result, bail};
use std::collections::VecDeque;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::net::TcpListener;
use tokio::process::Child;
use tokio::sync::mpsc;

enum Von {
    Haupt(Tag),
    Vod(Tag),
    Ende(&'static str, String),
}

impl Multistream {
    /// Ein Durchgang. Gibt den Fehlertext zurück, wenn die Verbindung endet; `Ok` heißt, der
    /// Stream ist wie gewünscht beendet und abgemeldet.
    pub(crate) async fn vod_durchgang(
        &self,
        ziel: &Ziel,
        port: u16,
        alle: &[Ziel],
        beendet: &Beendet,
    ) -> Result<()> {
        let spur = ziel.tonspur.max(1) - 1;
        let vod = ziel.vodspur.max(1) - 1;
        let lauscher = TcpListener::bind("127.0.0.1:0").await?;
        let vod_port = lauscher.local_addr()?.port();
        let mut kind = starten(
            ffmpeg()
                .args(["-hide_banner", "-nostats", "-loglevel", "info", "-i"])
                .arg("pipe:0")
                .args(["-map", "0:v:0", "-map"])
                .arg(format!("0:a:{spur}"))
                .args([
                    "-c",
                    "copy",
                    "-f",
                    "flv",
                    "-flvflags",
                    "no_duration_filesize",
                    "pipe:1",
                ])
                .args(["-map", "0:v:0", "-map"])
                .arg(format!("0:a:{vod}"))
                .args([
                    "-c",
                    "copy",
                    "-f",
                    "flv",
                    "-flvflags",
                    "no_duration_filesize",
                ])
                .arg(format!("tcp://127.0.0.1:{vod_port}"))
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped()),
        )?;

        let eingabe = kind.stdin.take().expect("stdin");
        tokio::select! {
            r = self.vod_senden(ziel, alle, beendet, &mut kind, lauscher) => r,
            _ = einspeisen(port, eingabe, beendet.clone(), &ziel.id) => bail!("FFmpeg reagiert nicht"),
        }
    }

    async fn vod_senden(
        &self,
        ziel: &Ziel,
        alle: &[Ziel],
        beendet: &Beendet,
        kind: &mut Child,
        lauscher: TcpListener,
    ) -> Result<()> {
        let (tx, mut rx) = mpsc::channel::<Von>(512);
        // FFmpeg-Meldungen
        let stderr = kind.stderr.take().expect("stderr");
        let t = tx.clone();
        let (vs, ts_) = (ziel.vodspur, ziel.tonspur);
        tokio::spawn(async move {
            let mut z = BufReader::new(stderr).lines();
            let mut fehler = String::new();
            while let Ok(Some(l)) = z.next_line().await {
                if l.contains("matches no streams") {
                    fehler = format!("OBS schickt nicht beide Tonspuren ({ts_} und {vs})");
                } else if l.contains("rror") || l.contains("failed") {
                    fehler = l.trim().to_string();
                }
            }
            let _ = t.send(Von::Ende("ffmpeg", fehler)).await;
        });
        // Haupt-Strom von stdout
        let mut out = kind.stdout.take().expect("stdout");
        let t = tx.clone();
        tokio::spawn(async move {
            let e = async {
                rtmp::flv_kopf(&mut out).await?;
                loop {
                    let tag = rtmp::flv_tag(&mut out).await?;
                    if t.send(Von::Haupt(tag)).await.is_err() {
                        return Ok::<_, anyhow::Error>(());
                    }
                }
            }
            .await;
            let _ = t
                .send(Von::Ende(
                    "haupt",
                    e.err().map(|e| e.to_string()).unwrap_or_default(),
                ))
                .await;
        });
        // VOD-Strom über TCP
        let t = tx.clone();
        tokio::spawn(async move {
            let e = async {
                let (mut s, _) = tokio::time::timeout(Duration::from_secs(15), lauscher.accept())
                    .await
                    .context("FFmpeg liefert die VOD-Spur nicht")??;
                rtmp::flv_kopf(&mut s).await?;
                loop {
                    let tag = rtmp::flv_tag(&mut s).await?;
                    if t.send(Von::Vod(tag)).await.is_err() {
                        return Ok::<_, anyhow::Error>(());
                    }
                }
            }
            .await;
            let _ = t
                .send(Von::Ende(
                    "vod",
                    e.err().map(|e| e.to_string()).unwrap_or_default(),
                ))
                .await;
        });
        drop(tx);

        // Erst verbinden, wenn FFmpeg Daten liefert.
        let mut vorrat: VecDeque<Von> = VecDeque::new();
        let erstes = tokio::time::timeout(Duration::from_secs(20), rx.recv())
            .await
            .context("Kein Bild von OBS")?;
        match erstes {
            Some(Von::Ende(_, f)) => bail!(if f.is_empty() {
                "FFmpeg beendet".into()
            } else {
                f
            }),
            Some(v) => vorrat.push_back(v),
            None => bail!("FFmpeg beendet"),
        }
        let url = ziel_url(ziel);
        let mut sender = Sender::verbinden(&url)
            .await
            .map_err(|e| anyhow::anyhow!(schwaerzen(&e.to_string(), alle)))?;
        self.setze_ziel(&ziel.id, "live", "");

        let mut m = Mischer::default();
        let mut angekuendigt = false;
        loop {
            let v = match vorrat.pop_front() {
                Some(v) => v,
                None => match rx.recv().await {
                    Some(v) => v,
                    None => break,
                },
            };
            let raus = match v {
                Von::Ende(quelle, _) if beendet.borrow().contains(&ziel.id) => {
                    // die anderen Quellen enden früher, der Haupt-Strom hat dann noch Pakete
                    if quelle != "haupt" {
                        continue;
                    }
                    return sender.abmelden().await;
                }
                Von::Ende(quelle, f) => {
                    let _ = kind.start_kill();
                    if f.is_empty() {
                        bail!("Verbindung beendet ({quelle})");
                    }
                    bail!(schwaerzen(&f, alle));
                }
                Von::Haupt(t) => m.haupt(t),
                Von::Vod(t) => {
                    m.vod(t);
                    Vec::new()
                }
            };
            for (typ, ts, daten) in raus {
                if typ == 18 && !angekuendigt {
                    sender.senden(18, 0, &daten).await?;
                    sender.senden(18, 0, &rtmp::vod_ankuendigung()).await?;
                    angekuendigt = true;
                    continue;
                }
                if !angekuendigt {
                    sender.senden(18, 0, &rtmp::vod_ankuendigung()).await?;
                    angekuendigt = true;
                }
                sender.senden(typ, ts, &daten).await?;
            }
        }
        let _ = kind.start_kill();
        bail!("Verbindung beendet")
    }
}

/// Bringt die VOD-Spur auf die Zeitachse des Haupt-Stroms (über das gemeinsame Bild) und
/// sortiert sie zeitlich zwischen die Haupt-Pakete.
#[derive(Default)]
pub(crate) struct Mischer {
    /// Zeit des ersten Bildes im Haupt- bzw. VOD-Strom
    bild_haupt: Option<u32>,
    bild_vod: Option<u32>,
    /// VOD-Audio vor dem ersten Bild (noch ohne Versatz)
    vod_roh: Vec<Tag>,
    /// fertige VOD-Pakete (Zeit im Haupt-Strom)
    vod_bereit: VecDeque<(u32, Vec<u8>)>,
    meta: bool,
}

impl Mischer {
    fn versatz(&self) -> Option<i64> {
        Some(self.bild_haupt? as i64 - self.bild_vod? as i64)
    }

    fn einordnen(&mut self, t: Tag) {
        if let Some(v) = self.versatz() {
            let ts = (t.ts as i64 + v).max(0) as u32;
            self.vod_bereit.push_back((ts, rtmp::vod_audio(&t.daten)));
        } else {
            self.vod_roh.push(t);
        }
    }

    fn roh_freigeben(&mut self) {
        if self.versatz().is_some() {
            for t in std::mem::take(&mut self.vod_roh) {
                self.einordnen(t);
            }
        }
    }

    pub(crate) fn vod(&mut self, t: Tag) {
        match t.typ {
            9 => {
                if self.bild_vod.is_none() {
                    self.bild_vod = Some(t.ts);
                    self.roh_freigeben();
                }
            }
            8 => self.einordnen(t),
            _ => {}
        }
        // Nicht unbegrenzt puffern, falls der Haupt-Strom hängt.
        while self.vod_bereit.len() > 2000 {
            self.vod_bereit.pop_front();
        }
    }

    /// Haupt-Paket verarbeiten; gibt die zu sendenden Nachrichten zurück (typ, zeit, daten).
    pub(crate) fn haupt(&mut self, t: Tag) -> Vec<(u8, u32, Vec<u8>)> {
        let mut raus = Vec::new();
        if t.typ == 18 {
            if !self.meta {
                self.meta = true;
                raus.push((18, 0, rtmp::mit_set_data_frame(&t.daten)));
            }
            return raus;
        }
        if t.typ == 9 && self.bild_haupt.is_none() {
            self.bild_haupt = Some(t.ts);
            self.roh_freigeben();
        }
        while let Some((ts, _)) = self.vod_bereit.front() {
            if *ts > t.ts {
                break;
            }
            let (ts, d) = self.vod_bereit.pop_front().unwrap();
            raus.push((18, ts, d));
        }
        raus.push((t.typ, t.ts, t.daten));
        raus
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tag(typ: u8, ts: u32) -> Tag {
        Tag {
            typ,
            ts,
            daten: vec![0xAF, 1],
        }
    }

    #[test]
    fn mischer_ordnet_ein() {
        let mut m = Mischer::default();
        // VOD-Strom ist 40 ms „früher“ gestartet
        m.vod(tag(8, 0)); // Sequenz-Kopf, vor dem Bild
        m.vod(tag(9, 0));
        m.vod(tag(8, 23));
        let r = m.haupt(tag(18, 0));
        assert_eq!(r.len(), 1);
        let r = m.haupt(tag(9, 40));
        // Versatz +40: VOD 0 → 40, VOD 23 → 63; bei Haupt 40 kommt nur der Kopf mit
        assert_eq!(
            r.iter().map(|x| (x.0, x.1)).collect::<Vec<_>>(),
            vec![(18, 40), (9, 40)]
        );
        let r = m.haupt(tag(8, 70));
        assert_eq!(
            r.iter().map(|x| (x.0, x.1)).collect::<Vec<_>>(),
            vec![(18, 63), (8, 70)]
        );
    }
}
