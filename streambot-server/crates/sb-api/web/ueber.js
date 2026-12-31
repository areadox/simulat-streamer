// Tab „Über & Fehler melden“: von wem das Programm ist, wie man Fehler meldet und welche fremde
// Software darin steckt. Die Lizenztexte stehen in lizenzen.txt (siehe scripts/lizenzen.mjs).
'use strict';

const REPO = 'https://github.com/areadox/simulat-streamer';

const ladeUeber = (() => {
  const web = (adresse, text) => `<a href="${adresse}" target="_blank" rel="noopener">${text}</a>`;

  // Die bekanntesten Bestandteile; vollständig ist nur lizenzen.txt
  const SOFTWARE = [
    ['FFmpeg', 'https://ffmpeg.org', 'Bild und Ton für den Multistream', 'GPL-3.0 / GPL-2.0 / LGPL-3.0'],
    ['Rust', 'https://www.rust-lang.org', 'Programmiersprache des Servers', 'MIT / Apache-2.0'],
    ['Tokio, Axum, Hyper', 'https://tokio.rs', 'Webserver und Verbindungen', 'MIT'],
    ['Reqwest, Rustls', 'https://github.com/rustls/rustls', 'Verschlüsselte Verbindungen zu Twitch und Co.', 'MIT / Apache-2.0 / ISC'],
    ['SQLite, rusqlite', 'https://www.sqlite.org', 'Datenbank', 'Public Domain / MIT'],
    ['QuickJS, rquickjs', 'https://github.com/DelSkayn/rquickjs', 'Skripte in Actions', 'MIT'],
    ['streamerz', 'https://github.com/PedroZamecki/streamerz', 'Codes für den Import aus Streamer.bot', 'MIT'],
    ['sherpa-onnx, espeak-ng, ONNX Runtime', 'https://github.com/k2-fsa/sherpa-onnx', 'Sprachprogramm für das Vorlesen, wird erst mit einer Stimme geladen', 'Apache-2.0 / GPL-3.0 / MIT'],
    ['Piper-Stimmen Thorsten, Kerstin, LJ Speech', 'https://huggingface.co/rhasspy/piper-voices', 'Stimmen für das Vorlesen, werden auf Wunsch geladen', 'CC0 / Public Domain'],
    ['OBS Studio, obs-websocket', 'https://github.com/obsproject', 'Grundlage des OBS-Plugins', 'GPL-2.0-or-later'],
    ['Monocypher', 'https://monocypher.org', 'Verschlüsselung im OBS-Plugin', 'BSD-2-Clause / CC0-1.0'],
    ['ws', 'https://github.com/websockets/ws', 'Verbindung im Stream-Deck-Plugin', 'MIT'],
    ['Tailscale, Caddy', 'https://github.com/tailscale/tailscale', 'Zugriff aus dem Internet (nur Server mit Docker)', 'BSD-3-Clause / Apache-2.0'],
    ['Orbitron, Rajdhani, Share Tech Mono', 'https://fonts.google.com', 'Schriften in Alerts und Werbung, geladen von Google Fonts', 'SIL OFL 1.1'],
  ];

  const browser = () => {
    const a = navigator.userAgent;
    const m = a.match(/(Firefox|Edg|OPR|Chrome|Version)\/(\d+)/g) || [];
    return (m.find(x => /Edg|OPR|Firefox/.test(x)) || m[0] || '?').replace('Edg/', 'Edge ').replace('OPR/', 'Opera ').replace('Version/', 'Safari ').replace('/', ' ');
  };

  // Angaben fürs Formular: nur Version und Art der Installation, nichts über Server oder Konto
  async function angaben() {
    if (!status.version) status = await api('GET', 'status');
    const u = ich && ich.admin ? await api('GET', 'update').catch(() => null) : null;
    const stand = u && u.eingerichtet && u.stand && u.stand.aktuell;
    return {
      version: status.version + (stand ? ` (${stand})` : ''),
      umgebung: `${netz.programm ? `Programm (${{ windows: 'Windows', macos: 'Mac', linux: 'Linux' }[netz.system] || netz.system})` : 'Server (Docker)'}, ${browser()}`,
    };
  }

  return async () => {
    const a = await angaben();
    const formular = `${REPO}/issues/new?` + new URLSearchParams({ template: 'fehler.yml', ...a });
    $('#ueber-inhalt').innerHTML = `
      <div class="karte">
        <h2>Simulat-Streamer</h2>
        <p>Entwickelt von <b>Areadox</b>. Copyright © 2026 areadox.</p>
        <p class="hinweis">Version ${esc(a.version)}</p>
        <div class="knoepfe">
          <a class="knopf" href="https://areadox.de" target="_blank" rel="noopener">areadox.de</a>
          <a class="knopf" href="${REPO}" target="_blank" rel="noopener">Quellcode auf GitHub</a>
          <a class="knopf" href="https://ko-fi.com/areadox" target="_blank" rel="noopener">Unterstützen (Ko-fi)</a>
        </div>
        <p>Freie Software unter der ${web(REPO + '/blob/main/LICENSE', 'GNU AGPL, Version 3')} oder neuer, das OBS-Plugin unter der ${web(REPO + '/blob/main/obs-plugin/LICENSE', 'GNU GPL, Version 2')} oder neuer. Du darfst alles nutzen, verändern und weitergeben. Es gibt keine Gewährleistung.</p>
      </div>
      <div class="karte">
        <h2>Fehler melden</h2>
        <p>Etwas geht nicht? Melde es auf GitHub, dort sehe ich es und kann nachfragen. Du brauchst dafür ein kostenloses GitHub-Konto.</p>
        <div class="knoepfe">
          <a class="knopf primaer" href="${esc(formular)}" target="_blank" rel="noopener">Fehler melden</a>
          <a class="knopf" href="${REPO}/issues/new?template=idee.yml" target="_blank" rel="noopener">Idee vorschlagen</a>
          <a class="knopf" href="${REPO}/issues" target="_blank" rel="noopener">Bekannte Fehler</a>
        </div>
        <ul>
          <li>Beschreibe, was du gemacht hast, was passiert ist und was du erwartet hast.</li>
          <li>Hilfreich sind die Meldung aus dem <a href="#log">Live-Log</a> und ein Bildschirmfoto.</li>
          <li><b>Meldungen sind öffentlich.</b> Keine Passwörter, Stream-Keys, Tokens oder Overlay-Adressen mitschicken.</li>
        </ul>
        <p class="hinweis">Ins Formular eingetragen werden nur diese Angaben: ${esc(a.version)}, ${esc(a.umgebung)}</p>
      </div>
      <div class="karte">
        <h2>Verwendete Open-Source-Software</h2>
        <p>Danke an alle, die daran arbeiten!</p>
        <details><summary>Die wichtigsten Bestandteile</summary><table class="tabelle"><thead><tr><th>Name</th><th>Wofür</th><th>Lizenz</th></tr></thead><tbody>${SOFTWARE.map(([name, adresse, wofuer, lizenz]) =>
          `<tr><td>${web(adresse, esc(name))}</td><td>${esc(wofuer)}</td><td>${esc(lizenz)}</td></tr>`).join('')}</tbody></table></details>
        <div class="knoepfe"><a class="knopf" href="lizenzen.txt" target="_blank">Alle Bestandteile und Lizenztexte</a></div>
      </div>
      <div class="karte">
        <h2>Dienste und Marken</h2>
        <p>Der Simulat-Streamer ist ein eigenständiges Projekt. Er gehört nicht zu Streamer.bot, Twitch, YouTube, Kick, OBS, Elgato, Discord, Steam oder den anderen Diensten, mit denen er sich verbindet. Namen und Logos gehören ihren Inhabern.</p>
        <ul>
          <li>GIF-Suche: ${web('https://klipy.com', 'Powered by KLIPY')}</li>
          <li>Sound-Suche: ${web('https://freesound.org', 'Freesound')}, nur Sounds mit CC0-Lizenz</li>
          <li>EVE Online und alle Bilder daraus: © 2014 CCP hf. All rights reserved.</li>
        </ul>
      </div>`;
  };
})();
