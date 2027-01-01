// Tab „Dienste“: alle Streaming-Dienste an einer Stelle (Status, an/aus, Einstellungen).
// - eingebaute Dienste (Twitch, OBS, Spenden …) nutzen die Einstellungen aus app.js
// - fremde Dienste ohne Schnittstelle (Tangia, Sound Alerts …) stehen in dienste.json und laufen
//   über ihren Overlay-Link: als Ebene in „Alle Overlays zusammen“ (kleine Seite dienste/<id>.html,
//   die den Link lädt) oder als eigene Browserquelle, die der Server in OBS anlegt.
// Wird vor app.js geladen: hier oben nichts ausführen, was app.js braucht.
'use strict';

const DN_DATEI = 'dienste.json';
const DN_VORLAGEN = {
  tangia: { name: 'Tangia', website: 'https://www.tangia.co' },
  soundalerts: { name: 'Sound Alerts', website: 'https://soundalerts.com' },
  streamelements: { name: 'StreamElements-Overlay', website: 'https://streamelements.com/dashboard' },
  streamlabs: { name: 'Streamlabs-Overlay', website: 'https://streamlabs.com/dashboard' },
  eigen: { name: '', website: '' },
};
const dnZeit = z => new Date(z).toLocaleString('de-DE', { day: '2-digit', month: '2-digit', hour: '2-digit', minute: '2-digit' });
const DN_WEB = {
  twitch: 'https://dashboard.twitch.tv', youtube: 'https://studio.youtube.com', kick: 'https://kick.com',
  streamelements: 'https://streamelements.com/dashboard', streamlabs: 'https://streamlabs.com/dashboard', kofi: 'https://ko-fi.com', paypal: 'https://www.paypal.com/activities/',
  freesound: 'https://freesound.org', klipy: 'https://klipy.com', eve: 'https://developers.eveonline.com', steam: 'https://steamcommunity.com',
};
// Eigene Programme, die sich mit `ToolAnmelden` am WebSocket melden (sb-api/src/ws.rs). Ein neues
// Tool ist eine Zeile hier. `einstAb` = erste Version, die ihre Einstellungen
// meldet (`ToolEinstellungen`). Optional: `obsQuellen` (Textfelder mit einer OBS-Quelle pro Zeile, die man hier
// aus OBS auswählt oder neu anlegt), `einst` (öffnet Einstellungen auf dem Server), `steuern`
// (Bedienung aus fernsteuerung.js, steht auch im eigenen Reiter) und `inhalt(tool, offline)` (HTML unter dem Stand; offline = Antwort von offline.liste).
const DN_TOOLS = [
  { id: 'giveaway_tool', einstAb: '0.0.21', steuern: fsGiveaway, name: 'Giveaway-Tool', repo: 'areadox/giveaway_tool', ab: '0.0.19',
    text: 'Verlosungen mit OBS-Overlay. Chat, Auslöser für Actions und Steuerung laufen über diesen Server.', inhalt: dnGiveaway },
  { id: 'jellyfin_overlay', einstAb: '0.0.8', steuern: fsMusik, name: 'Jellyfin Stream Music', repo: 'areadox/jellyfin_overlay', ab: '0.0.6', einst: dnMusik,
    obsQuellen: { 'obs.server_sources': { art: 'browser_source', name: 'Jellyfin Player', url: 'http://127.0.0.1:8787/player' }, 'obs.app_sources': { art: 'wasapi_process_output_capture', name: 'Musik-App' } },
    text: 'Spielt Musik von Jellyfin, Emby, Plex oder Navidrome im Stream. Songwünsche aus dem Chat und mit Kanalpunkten, dazu das laufende Lied für Befehle, Actions und Overlays.', inhalt: dnMusikInhalt },
  { id: 'kanalwache', einstAb: '0.0.49', name: 'Kanalwache', repo: 'areadox/Kanalwache', ab: '0.0.48',
    text: 'Meldet, wenn einer deiner Lieblingskanäle live geht. Dafür gibt es bei Actions den Trigger „Kanalwache: Lieblingskanal ist live“.' },
  { id: 'chatgameoverlay', einstAb: '0.0.13', name: 'ChatGameOverlay', repo: 'areadox/ChatGameOverlay', ab: '0.0.12',
    text: 'Chat als durchsichtiges Fenster über dem Spiel. Der Server liefert dazu den Chat von YouTube und Kick, den du oben unter „Plattformen“ einschaltest.' },
  { id: 'chat_collection', einstAb: '0.0.14', steuern: fsSammlung, name: 'Chat-Collection', repo: 'areadox/streamer-hilfen', ab: '0.0.13',
    text: 'Sammelspiel für den Chat. Mit Server antwortet es ohne eigenes Token, YouTube und Kick spielen mit, und Zuschauer ziehen per Kanalpunkte (Schritt „Overlay-Aktion“).' },
];
const dnSeite = id => `dienste/${id}.html`;
const dnIstDienst = pfad => pfad.startsWith('dienste/');

async function dnLesen(datei, leer) {
  const r = await fetch(overlayBasis() + datei + '?v=' + Date.now(), { cache: 'no-store' });
  if (r.status === 404) return leer;
  if (!r.ok) throw new Error(`${datei} konnte nicht gelesen werden`);
  return r.json();
}
const dnListe = async () => (await dnLesen(DN_DATEI, {})).dienste || [];
const dnListeSpeichern = dienste => jsonSchreiben(DN_DATEI, { dienste });

// ---------- Anzeige ----------
// zustand: 'an' (grün), 'fehler' (rot), 'aus' (grau); schalter: true/false oder null = kein Schalter
function dnKarte(k) {
  return `<div class="dn-karte ${k.zustand}" data-dn-karte="${esc(k.id || k.name)}">
    <div class="dn-kopf"><span class="punkt ${k.zustand === 'fehler' ? '' : k.zustand}"></span><h3><button class="dn-klapp">${esc(k.name)}</button></h3>
      ${k.schalter == null ? '' : `<label class="schalter" title="${k.schalter ? 'ausschalten' : 'einschalten'}"><input type="checkbox" data-dn-an="${esc(k.id)}" aria-label="${esc(k.name)} an oder aus" ${k.schalter ? 'checked' : ''}><i></i></label>`}</div>
    <p class="dn-stand">${esc(k.stand)}</p>
    ${k.inhalt || ''}
    <div class="dn-knoepfe">${k.knopf ? `<button data-dn-einst="${esc(k.id)}">${esc(k.knopf)}</button>` : ''}${k.extra || ''}${k.web ? `<a class="knopf dn-web" href="${esc(k.web)}" target="_blank" rel="noopener">Webseite ↗</a>` : ''}</div>
  </div>`;
}

let dnAktionen = {};

// Eingeklappte Karten zeigen nur Name und Status. Gemerkt wird das je Browser.
const dnZu = new Set((() => { try { return JSON.parse(localStorage.getItem('diensteZu')) || []; } catch (e) { return []; } })());
function dnKlappen() {
  const karten = [...document.querySelectorAll('#dn-inhalt [data-dn-karte]')];
  karten.forEach(k => {
    const zu = dnZu.has(k.dataset.dnKarte);
    k.classList.toggle('zu', zu);
    k.querySelector('.dn-klapp').setAttribute('aria-expanded', String(!zu));
  });
  $('#dn-alle').textContent = karten.every(k => dnZu.has(k.dataset.dnKarte)) ? 'Alle ausklappen' : 'Alle einklappen';
}
function dnKlappeUm(ids, zu) {
  ids.forEach(id => zu ? dnZu.add(id) : dnZu.delete(id));
  localStorage.setItem('diensteZu', JSON.stringify([...dnZu]));
  dnKlappen();
}

// EVE Online: eigene App eintragen und Charaktere für die ISK-Zähler anmelden
async function dnEve() {
  let d = await op('eve.konten');
  const dlg = document.createElement('dialog');
  dlg.className = 'dialog so-einst';
  document.body.appendChild(dlg);
  const fertig = new Promise(ok => dlg.addEventListener('close', () => { dlg.remove(); ok(); }));
  const q = s => dlg.querySelector(s);
  let offen = false;   // Anmeldung läuft, Adresse wird erwartet
  const zeichnen = () => {
    dlg.innerHTML = `<h2>EVE Online</h2>
      <p class="hinweis">Für die Zähler <i>ISK verdient</i>, <i>ISK Gewinn</i> und <i>ISK pro Stunde</i>. Der Server darf damit nur den Kontostand lesen und zeigt ihn nirgends an, nur die Veränderung seit Streamstart.</p>
      ${d.konten.map(k => `<p class="zeile"><span><b>${esc(k.name)}</b>${k.fehler ? ` <span class="dn-warn">${esc(k.fehler)}</span>` : ''}</span><button class="klein gefahr" data-weg="${k.id}">Entfernen</button></p>`).join('')}
      ${d.clientId ? `<div class="knoepfe"><button class="primaer" data-an>${d.konten.length ? 'Weiteren Charakter anmelden' : 'Mit EVE Online anmelden'}</button></div>` : ''}
      ${offen ? `<p>Nach der Anmeldung landet der Browser auf einer Seite, die nicht lädt („localhost“). Das ist richtig so: <b>die ganze Adresse oben aus der Adresszeile kopieren</b> und hier einfügen.</p>
        <div class="formular"><label>Adresse nach der Anmeldung <input data-url autocomplete="off" placeholder="${esc(d.weiterleitung)}?code=…"></label></div>
        <div class="knoepfe"><button class="primaer" data-fertig>Anmeldung abschließen</button></div>` : ''}
      <details ${d.clientId ? '' : 'open'}><summary>Zugang einrichten (einmalig)</summary>
        <ol>
          <li>Auf <a href="https://developers.eveonline.com" target="_blank" rel="noopener">developers.eveonline.com</a> mit deinem EVE-Konto anmelden und eine neue App (Application) anlegen. Name und Beschreibung sind frei wählbar.</li>
          <li>Als Berechtigung (Scope) nur diese auswählen: <code>${esc(d.recht)}</code> <button class="klein" data-kopie="${esc(d.recht)}">kopieren</button></li>
          <li>Als Callback URL eintragen: <code>${esc(d.weiterleitung)}</code> <button class="klein" data-kopie="${esc(d.weiterleitung)}">kopieren</button></li>
          <li>Die Client-ID der App hier eintragen. Den Secret Key braucht der Server nicht.</li>
        </ol>
        <div class="formular"><label>Client-ID <input data-id value="${esc(d.clientId)}" autocomplete="off"></label></div>
        <div class="knoepfe"><button data-speichern>Speichern</button></div>
        <p class="hinweis">Streamen mehrere von euch, reicht eine App. Jeder trägt dieselbe Client-ID in seinem Konto ein und meldet seinen eigenen Charakter an.</p>
      </details>
      <div class="knoepfe" style="margin-top:12px"><button data-zu>Schließen</button></div>`;
    q('[data-zu]').onclick = () => dlg.close();
    dlg.querySelectorAll('[data-kopie]').forEach(b => b.onclick = versuch(async () => { await kopieren(b.dataset.kopie); toast('Kopiert'); }));
    dlg.querySelectorAll('[data-weg]').forEach(b => b.onclick = versuch(async () => {
      if (!confirm('Diesen Charakter entfernen?')) return;
      d = await op('eve.abmelden', { id: Number(b.dataset.weg) }); zeichnen();
    }));
    q('[data-speichern]').onclick = versuch(async () => {
      const id = q('[data-id]').value.trim();
      if (!id) throw new Error('Bitte die Client-ID eintragen');
      d = await op('eve.clientId', { clientId: id }); offen = false; zeichnen(); toast('Gespeichert');
    });
    if (q('[data-an]')) q('[data-an]').onclick = versuch(async () => {
      const r = await op('eve.anmelden');
      window.open(r.url, '_blank', 'noopener');
      offen = true; zeichnen(); q('[data-url]').focus();
    });
    if (q('[data-fertig]')) q('[data-fertig]').onclick = versuch(async () => {
      const r = await op('eve.anmeldungAbschliessen', { url: q('[data-url]').value.trim() });
      offen = false; d = await op('eve.konten'); zeichnen();
      toast(`${r.name} ist angemeldet`);
    });
  };
  zeichnen();
  dlg.showModal();
  await fertig;
}

// Steam: eigenen Schlüssel und Profil eintragen
async function dnSteam() {
  const s = await op('steam.stand');
  const dlg = document.createElement('dialog');
  dlg.className = 'dialog so-einst';
  dlg.innerHTML = `<h2>Steam</h2>
    <p class="hinweis">Damit weiß der Server, welches Spiel gerade läuft, und bekommt neue Erfolge mit. Gespeichert werden nur der Schlüssel (verschlüsselt), deine Steam-ID und dein Name.</p>
    ${s.verbunden ? `<p class="zeile"><span><b>${esc(s.name)}</b>${s.fehler ? ` <span class="dn-warn">${esc(s.fehler)}</span>` : ''}</span><button class="klein gefahr" data-weg>Entfernen</button></p>` : ''}
    <ol>
      <li>Auf <a href="https://steamcommunity.com/dev/apikey" target="_blank" rel="noopener">steamcommunity.com/dev/apikey</a> anmelden und einen Schlüssel anlegen. Als Domänenname reicht <code>localhost</code>. Den Schlüssel niemandem zeigen, auch nicht im Stream.</li>
      <li>In Steam im eigenen Profil: <i>Profil bearbeiten → Privatsphäre-Einstellungen</i>. „Mein Profil“ und „Spieldetails“ auf <b>Öffentlich</b> stellen und den Haken bei „Gesamtspielzeit immer privat halten“ entfernen.</li>
      <li>Schlüssel und Adresse deines Profils hier eintragen.</li>
    </ol>
    <form class="formular">
      <label>Schlüssel <input name="schluessel" type="password" autocomplete="off" placeholder="${s.verbunden ? 'gespeichert, leer lassen zum Behalten' : ''}"></label>
      <label>Adresse deines Profils <input name="profil" autocomplete="off" value="${s.id ? 'https://steamcommunity.com/profiles/' + esc(s.id) : ''}" placeholder="https://steamcommunity.com/id/…"></label>
      <label>Sprache der Erfolge <select name="sprache"><option value="de">Deutsch</option><option value="en" ${s.englisch ? 'selected' : ''}>English</option></select></label>
      <div class="knoepfe"><button class="primaer">Verbinden</button><button type="button" data-zu>Schließen</button></div>
    </form>
    <p><button type="button" data-spiele>Aufnahme in OBS und eigene Spiele …</button></p>
    <p class="hinweis">Inoffizielles Angebot, nicht von Valve. Steam ist eine Marke der Valve Corporation.</p>`;
  document.body.appendChild(dlg);
  const fertig = new Promise(ok => dlg.addEventListener('close', () => { dlg.remove(); ok(); }));
  const f = dlg.querySelector('form').elements;
  dlg.querySelector('[data-zu]').onclick = () => dlg.close();
  dlg.querySelector('[data-spiele]').onclick = versuch(() => spieleDialog());
  if (s.verbunden) dlg.querySelector('[data-weg]').onclick = versuch(async () => {
    if (!confirm('Steam entfernen?')) return;
    await op('steam.trennen');
    dlg.close();
  });
  dlg.querySelector('form').onsubmit = versuch(async e => {
    e.preventDefault();
    const r = await op('steam.verbinden', { schluessel: f.schluessel.value.trim(), profil: f.profil.value.trim(), englisch: f.sprache.value === 'en' });
    toast(r.oeffentlich ? `Verbunden mit ${r.name}` : `Verbunden mit ${r.name}, aber das Profil ist nicht öffentlich`);
    dlg.close();
  });
  dlg.showModal();
  await fertig;
}
// EVE-Namen: das Giveaway-Tool nimmt die gemerkten Piloten des EVE-Moduls der Offline-Tools
function dnGiveaway(tool, offline) {
  const eve = offline && offline.module.find(m => m.id === 'eve');
  if (!eve) return '';
  const knopf = '<p><a class="knopf klein" href="#offline">Zu den Offline-Tools</a></p>';
  if (!eve.einst) return `<p class="hinweis">Installierst du bei den Offline-Tools das Modul EVE Online, nimmt das Giveaway-Tool die dort gemerkten Piloten.</p>${knopf}`;
  if (!eve.einst.an) return `<p class="hinweis">Das EVE-Modul der Offline-Tools ist ausgeschaltet, das Giveaway-Tool nutzt seine eigene EVE-Einstellung.</p>${knopf}`;
  const ich = eve.einst.aus.includes('ich') ? '' : eve.einst.befehle.ich;
  return `<p class="hinweis">EVE-Piloten kommen vom Server. Gemerkt: ${Object.keys(eve.namen).filter(k => k.startsWith('twitch:')).length}</p>`
    + (ich ? `<p class="hinweis">Zuschauer tragen sich mit <code>${esc(ich)} Pilotenname</code> ein${tool ? ', auch im Stream' : ''}.</p>`
      : '<p class="dn-warn">Der Befehl zum Eintragen des Piloten ist bei den Offline-Tools abgewählt.</p>');
}

// Adresse und Passwort für ein eigenes Programm
function dnToolVerbinden(t) {
  return new Promise(fertig => {
    const w = (status.modules && status.modules.websocket) || {};
    const adresse = netz.standort === 'internet' ? `wss://${location.host}/u/${ich.name}` : `ws://${location.hostname}:${w.port || 8080}/u/${ich.name}`;
    const dlg = document.createElement('dialog');
    dlg.className = 'dn-dialog';
    dlg.innerHTML = `<div class="dn-dialogkopf"><h2>${esc(t.name)} verbinden</h2><button data-zu>Schließen</button></div>
      ${netz.standort === 'internet' ? '<p class="dn-warn">Der Server steht im Internet und nimmt nur verschlüsselte Verbindungen an. Programme, die das nicht können, lassen sich dann nicht verbinden.</p>' : ''}
      <ol>
        <li><a href="https://github.com/${esc(t.repo)}/releases" target="_blank" rel="noopener">Programm herunterladen</a>${t.ab ? ` (mindestens Version ${esc(t.ab)})` : ''} und starten.</li>
        <li>In seinen Einstellungen die Verbindung zum Server einschalten und diese Adresse eintragen: <code>${esc(adresse)}</code> <button class="klein" data-kopie>kopieren</button></li>
        <li>${ich.wsPassword ? 'Dazu dein WebSocket-Passwort: <button class="klein" data-passwort>Passwort kopieren</button>' : 'Ein WebSocket-Passwort hast du nicht festgelegt, das Feld bleibt leer.'}</li>
      </ol>
      <p class="hinweis">Sobald das Programm verbunden ist, wird die Karte grün.</p>`;
    document.body.appendChild(dlg);
    dlg.addEventListener('close', () => { dlg.remove(); fertig(); });
    dlg.querySelector('[data-zu]').onclick = () => dlg.close();
    dlg.querySelector('[data-kopie]').onclick = versuch(async () => { await kopieren(adresse); toast('Adresse kopiert'); });
    const pw = dlg.querySelector('[data-passwort]');
    if (pw) pw.onclick = versuch(async () => { await kopieren(ich.wsPassword); toast('Passwort kopiert'); });
    dlg.showModal();
  });
}

function dnEveKarte(eve, tools) {
  const ev = eve || { konten: [] }, evFehler = ev.konten.find(k => k.fehler);
  return {
    name: 'EVE Online', web: DN_WEB.eve, knopf: ev.konten.length ? 'Einstellen' : 'Einrichten',
    zustand: !ev.konten.length ? 'aus' : evFehler ? 'fehler' : 'an',
    stand: !ev.konten.length ? 'nicht eingerichtet' : evFehler ? `${evFehler.name}: ${evFehler.fehler}` : 'angemeldet: ' + ev.konten.map(k => k.name).join(', '),
    inhalt: '<p class="hinweis">Für die ISK-Zähler. Bilder und Charakter-Anzeige gehen ohne Anmeldung.</p>',
    extra: (tools || {}).giveaway_tool ? '<a class="knopf" href="#dienste/eve">Giveaway-Preise</a>' : '',
  };
}
function dnToolKarte(t, tools, offline, versionen) {
  const x = (tools || {})[t.id], neu = (versionen || []).find(v => v.id === t.id && v.update);
  return {
    name: t.name, web: 'https://github.com/' + t.repo, zustand: !x ? 'aus' : x.fehler ? 'fehler' : 'an',
    stand: !x ? 'nicht verbunden' : x.fehler || x.stand || 'verbunden',
    inhalt: `<p class="hinweis">${esc(t.text)}</p>${x && x.version ? `<p class="hinweis">Version ${esc(x.version)}</p>` : ''}${neu ? `<p><b>Neue Version ${esc(neu.release.version)}</b> <a class="knopf klein" href="${esc(neu.release.seite)}" target="_blank" rel="noopener">Herunterladen ↗</a></p>` : ''}${t.inhalt ? t.inhalt(x, offline) : ''}`,
    knopf: t.einst ? 'Songwünsche einstellen' : '',
    extra: `${x && t.steuern ? `<a class="knopf primaer" href="#dienste/${esc(t.id)}">Steuern</a>` : ''}<button data-dn-tool="${esc(t.id)}">${x ? 'Adresse' : 'Verbinden'}</button>`,
  };
}

// ---------- Reiter ----------
// Jedes verbundene Programm und EVE Online bekommen einen Reiter neben „Dienste“ (#dienste/<id>), mit
// Bedienung und Einstellungen. Ein offener Reiter bleibt stehen, auch wenn sein Programm sich trennt.
let dnOffen = null;   // {id, enden, kartenStand}
async function dnReiter() {
  if (!ich) await ladeIch();
  await ladeStatus();
  const leise = (name, p) => op(name, p).catch(() => null);
  const m = status.modules, tools = m.tools || {};
  const [offline, preise] = await Promise.all([leise('offline.liste'), tools.giveaway_tool ? leise('giveaway.preise') : null]);
  const wahl = adresse()[0] === 'dienste' ? adresse()[1] : '';
  const eveModul = offline && offline.module.find(x => x.id === 'eve' && x.einst), pe = preise && preise.eve;
  const l = [];
  if (wahl === 'eve' || eveModul || ((m.eve || {}).konten || []).length || pe && (pe.eingerichtet || pe.verbunden))
    l.push({ id: 'eve', name: 'EVE Online', text: 'Giveaway-Preise aus deinen Assets und alles andere rund um EVE.', hilfe: 'eve' });
  for (const t of DN_TOOLS) if (tools[t.id] || wahl === t.id) l.push({ id: t.id, name: t.name, text: t.text, hilfe: 'dienste', tool: t });

  const leiste = document.querySelector('.verbund [data-tab="dienste"]').parentElement;
  const html = l.map(r => `<button data-dn-reiter="${esc(r.id)}">${esc(r.name)}</button>`).join('');
  if (leiste.dataset.reiter !== html) {
    leiste.dataset.reiter = html;
    leiste.querySelectorAll('[data-dn-reiter]').forEach(b => b.remove());
    leiste.firstElementChild.insertAdjacentHTML('afterend', html);
    leiste.querySelectorAll('[data-dn-reiter]').forEach(b => b.onclick = () => { location.hash = 'dienste/' + b.dataset.dnReiter; });
  }
  if (!$('#dienste').classList.contains('aktiv')) return { offen: true };
  const r = l.find(r => r.id === wahl) || null;
  leiste.firstElementChild.classList.toggle('aktiv', !r);
  leiste.querySelectorAll('[data-dn-reiter]').forEach(b => b.classList.toggle('aktiv', !!r && b.dataset.dnReiter === r.id));
  $('#menue-titel').textContent = $('#seite-titel').textContent = r ? r.name : leiste.firstElementChild.textContent;
  $('#seite-text').textContent = r ? r.text : SEITEN.dienste[0];
  $('#seite-hilfe').href = '#hilfe/' + (r ? r.hilfe : SEITEN.dienste[1]);
  $('#dn-inhalt').hidden = !!r;
  const box = $('#dn-reiter');
  box.hidden = !r;
  if (dnOffen && (!r || dnOffen.id !== r.id)) { dnOffen.enden.forEach(f => f()); dnOffen = null; box.innerHTML = ''; }
  if (!r) return { offen: false, offline };

  if (!dnOffen) {
    const teile = r.id === 'eve' ? [['Giveaway-Preise', fsPreise]] : r.tool.steuern ? [['Steuern', r.tool.steuern]] : [];
    // Die Preise stehen nur an einer Stelle: bei EVE Online, wenn es den Reiter gibt
    const preiseBeiEve = l.some(x => x.id === 'eve');
    if (r.id === 'giveaway_tool' && !preiseBeiEve) teile.push(['Preise', fsPreise]);
    if (r.tool) teile.push(['Einstellungen', fsEinstellungen(r.tool)]);
    const breit = titel => titel !== 'Steuern';
    const html = teile.map(([titel, bau]) => `<div class="karte ${breit(titel) ? 'dn-breit' : ''}"><h2>${titel}</h2><div data-dn-teil></div></div>`);
    // bei Programmen steht die Verbindung neben der Bedienung, bei EVE kommen die Karten unter die Preise
    html.splice(r.tool && !r.tool.steuern ? 0 : 1, 0, `<div class="dn-reiterkarten ${r.tool ? '' : 'dn-breit'}"></div>`);
    box.innerHTML = html.join('');
    dnOffen = { id: r.id, enden: [...box.querySelectorAll('[data-dn-teil]')].map((el, i) => fsBinden(el, teile[i][1])), kartenStand: '' };
  }
  const versionen = r.tool ? await leise('tools.liste', { nurGemeldete: true }) : null;
  if (!dnOffen || dnOffen.id !== r.id) return { offen: true };
  const karten = r.tool ? dnKarte({ id: 'tool', schalter: null, ...dnToolKarte({ ...r.tool, steuern: null, text: '' }, tools, offline, versionen), name: 'Verbindung' })
      + (r.id === 'giveaway_tool' && l.some(x => x.id === 'eve') ? '<p><a class="knopf" href="#dienste/eve">Giveaway-Preise bearbeiten</a></p>' : '')
    : dnKarte({ id: 'eve', schalter: null, ...dnEveKarte(m.eve), name: 'ISK-Zähler' })
      + dnKarte({ id: 'eve-offline', schalter: null, name: 'Chatbefehle und Piloten', zustand: eveModul && eveModul.einst.an ? 'an' : 'aus',
        stand: !eveModul ? 'nicht installiert' : eveModul.einst.an ? 'eingeschaltet' : 'ausgeschaltet',
        inhalt: '<p class="hinweis">Das EVE-Modul der Offline-Tools beantwortet Fragen im Chat und merkt sich, wie deine Zuschauer in EVE heißen.</p>',
        extra: '<a class="knopf" href="#offline">Zu den Offline-Tools</a>' });
  if (dnOffen.kartenStand !== karten) {
    dnOffen.kartenStand = karten;
    const el = box.querySelector('.dn-reiterkarten');
    el.innerHTML = karten;
    const danach = fn => versuch(async () => { try { await fn(); } finally { await ladeDienste(); } });
    el.querySelectorAll('[data-dn-einst]').forEach(b => b.onclick = danach(r.tool ? r.tool.einst : dnEve));
    el.querySelectorAll('[data-dn-tool]').forEach(b => b.onclick = danach(() => dnToolVerbinden(r.tool)));
  }
  return { offen: true };
}
window.addEventListener('hashchange', () => {
  if (adresse()[0] === 'dienste' && $('#dienste').classList.contains('aktiv')) versuch(ladeDienste)();
});
// „Dienste“ in der Leiste führt aus einem Reiter zurück. Nur echte Klicks: app.js klickt den Knopf auch
// selbst, um eine Adresse wie #dienste/eve zu öffnen.
document.querySelector('.verbund [data-tab="dienste"]').addEventListener('click', e => {
  if (e.isTrusted && adresse()[0] === 'dienste' && adresse()[1]) location.hash = 'dienste';
});

async function ladeDienste() {
  const { offen, offline } = await dnReiter();
  if (offen) return;
  const leise = (name, p) => op(name, p).catch(() => null);
  const [si, bot, com, ms, msSt, eigene, ebenen, versionen] = await Promise.all([
    leise('streaminfo.get'), leise('discordBot.status'), leise('community.config'),
    leise('multistream.config'), leise('multistream.status'), dnListe(), leise('overlays.ebenen'), leise('tools.liste', { nurGemeldete: true }), ladeNetz()]);
  const m = status.modules, akt = {};
  const karte = (id, x, aktionen) => { akt[id] = aktionen || {}; return dnKarte(Object.assign({ id, zustand: 'aus', schalter: null }, x)); };

  // Plattformen
  const tw = m.twitch || {}, pl = tw.pendingLogin;
  const konto = (rolle, titel) => `<p class="zeile"><span><b>${titel}:</b> ${tw[rolle] ? esc(tw[rolle].name) : '<span class="hinweis">nicht angemeldet</span>'}</span>${tw[rolle]
    ? `<button class="klein gefahr" data-dn-logout="${rolle}" title="trennen">✕</button>` : `<button class="klein" data-dn-login="${rolle}">anmelden</button>`}</p>`;
  const rechteFehlen = tw.broadcaster && (tw.missingScopes || []).length;
  const plattformen = [
    karte('twitch', {
      name: 'Twitch', web: DN_WEB.twitch,
      zustand: tw.broadcaster ? (tw.eventsub ? 'an' : 'fehler') : 'aus',
      stand: !tw.configured ? (netz.programm ? 'Client-ID fehlt, bitte in der Übersicht eintragen' : 'TWITCH_CLIENT_ID fehlt in der .env') : !tw.broadcaster ? 'nicht verbunden' : tw.eventsub ? 'verbunden, Ereignisse kommen an' : 'angemeldet, aber Ereignisse kommen nicht an',
      inhalt: !tw.configured ? '' : konto('broadcaster', 'Kanal') + konto('bot', 'Bot')
        + (rechteFehlen ? '<p class="dn-warn">Es fehlen Berechtigungen. <button class="klein" data-dn-login="broadcaster">Neu anmelden</button></p>' : '')
        + (pl ? `<div class="dn-code">Code auf <a href="${esc(pl.verificationUri)}" target="_blank" rel="noopener">twitch.tv</a> eingeben (${pl.role === 'bot' ? 'Bot-Konto' : 'Kanal'}):<div class="code-box">${esc(pl.userCode)}</div></div>` : ''),
      extra: tw.configured ? '' : '<a class="knopf" href="#hilfe/twitch">Anleitung</a>',
    }),
    ...[['youtube', 'YouTube'], ['kick', 'Kick']].map(([id, name]) => {
      const x = (si || {})[id] || {};
      return karte(id, {
        name, web: DN_WEB[id], zustand: x.verbunden ? 'an' : 'aus',
        stand: x.verbunden ? 'verbunden' + (x.name ? ' als ' + x.name : '') : x.clientGesetzt ? 'Zugang gespeichert, noch nicht angemeldet' : 'nicht eingerichtet',
        knopf: x.verbunden ? 'Einstellen' : 'Einrichten',
      }, { einst: dnKonten });
    }),
  ];

  // OBS und Übertragung
  const o = m.obs || {};
  const ziele = ms ? ms.ziele.filter(z => z.an) : [];
  const live = msSt && msSt.eingang === 'live';
  const stream = [
    karte('obs', {
      name: 'OBS', schalter: !!o.enabled, knopf: o.host ? 'Einstellen' : 'Einrichten',
      zustand: !o.enabled ? 'aus' : o.connected ? 'an' : 'fehler',
      stand: !o.enabled ? 'ausgeschaltet' : o.info || (o.connected ? 'verbunden' : 'getrennt'),
      inhalt: o.enabled && !o.connected && o.host ? `<p class="hinweis">${esc(o.host)}:${esc(o.port)}</p>` : '',
    }, { einst: obsEinstellen, an: an => an && !o.host ? obsEinstellen() : op('obs.configure', { enabled: an }) }),
    karte('multistream', {
      name: 'Multistream', schalter: ms ? !!ms.an : null, knopf: 'Zum Multistream',
      zustand: !ms || !ms.an ? 'aus' : msSt && (msSt.eingang === 'fehler' || !msSt.ffmpeg) ? 'fehler' : 'an',
      stand: !ms || !ms.an ? 'ausgeschaltet' : live ? 'OBS sendet gerade' : msSt && msSt.fehler ? msSt.fehler : 'bereit',
      inhalt: ziele.length ? `<p class="hinweis">Ziele: ${esc(ziele.map(z => z.name || z.plattform).join(', '))}</p>` : '<p class="hinweis">noch keine Ziele</p>',
    }, {
      einst: () => zumTab('multistream'),
      an: an => {
        if (an && !ziele.length) return zumTab('multistream');
        if (!an && live && !confirm('OBS sendet gerade. Multistream wirklich ausschalten? Die Übertragung bricht dann ab.')) return;
        return op('multistream.setConfig', { ...ms, an });
      },
    }),
  ];

  // Zugang aus dem Internet
  const zugang = [];
  if (netz.standort === 'internet') zugang.push(karte('adresse', { name: 'Adresse im Internet', zustand: 'an', stand: netz.adresse,
    inhalt: '<p class="hinweis">Gilt für Weboberfläche, Overlays, Kick und Ko-fi. Verschlüsselt über HTTPS.</p>' }));
  if (netz.tailscale) {
    const t = netz.tailscale, s = dnTailscale(t);
    zugang.push(karte('tailscale', { name: netz.standort === 'internet' ? 'OBS zu Hause (Tailscale)' : 'Adresse für Kick und Ko-fi (Tailscale)', schalter: t.an, ...s,
      extra: t.an && t.angemeldet && !netz.programm ? '<button class="gefahr" id="dn-ts-ab">Abmelden</button>' : '', web: 'https://login.tailscale.com/admin/machines' },
    { an: an => api('POST', 'internet', { an }) }));
  } else if (netz.standort !== 'internet') {
    zugang.push(karte('adresse', { name: 'Adresse für Kick und Ko-fi', zustand: netz.adresse ? 'an' : 'aus', stand: netz.adresse || 'noch keine, das schaltet der Admin ein' }));
  }

  // Community
  const hooks = com ? com.discord.webhooks : [], liveAn = !!(com && com.discord.live.enabled);
  const setLive = enabled => op('community.setConfig', { discord: { live: { ...com.discord.live, enabled } } });
  const community = [
    karte('discord', {
      name: 'Discord-Meldungen', knopf: hooks.length ? 'Einstellen' : 'Einrichten', schalter: com ? liveAn : null,
      zustand: liveAn ? (hooks.length ? 'an' : 'fehler') : 'aus',
      stand: liveAn ? (hooks.length ? 'Live-Meldung ist an' : 'Webhook fehlt') : 'Live-Meldung ist aus',
      inhalt: `<p class="hinweis">${hooks.length ? 'Webhooks: ' + esc(hooks.map(h => h.name).join(', ')) : 'noch kein Webhook'}</p>`,
    }, { einst: dnDiscord, an: an => an && !hooks.length ? dnDiscord() : setLive(an) }),
    karte('discordbot', {
      name: 'Discord-Bot', knopf: bot && bot.hasToken ? 'Einstellen' : 'Einrichten', schalter: bot ? !!bot.enabled : null,
      zustand: !bot || !bot.enabled ? 'aus' : bot.connected ? 'an' : 'fehler',
      stand: !bot || !bot.enabled ? 'ausgeschaltet' : !bot.hasToken ? 'Token fehlt' : bot.info || (bot.connected ? 'verbunden' : 'getrennt'),
    }, { einst: dnDiscord, an: an => an && !bot.hasToken ? dnDiscord() : op('discordBot.configure', { enabled: an }) }),
  ];

  // Spenden
  const d = m.donations || {};
  const spenden = [['streamelements', 'StreamElements'], ['streamlabs', 'Streamlabs'], ['kofi', 'Ko-fi'], ['paypal', 'PayPal']].map(([id, name]) => {
    const x = d[id] || {}, ok = id === 'kofi' ? x.hasToken : x.connected;
    const einst = () => spendeEinrichten(id, d);
    // Ko-fi meldet sich von selbst: zeigen, ob und was zuletzt ankam
    const kz = id === 'kofi' && x.enabled && x.hasToken ? x.zuletzt : null;
    const kofiStand = kz ? `${dnZeit(kz.zeit)} Uhr ${kz.ok ? 'angekommen' : 'abgelehnt'}: ${kz.info}` : 'bereit, seit dem Serverstart kam noch nichts an';
    const seite = id === 'paypal' && x.enabled && x.hasToken && x.seite;
    return karte(id, {
      inhalt: id !== 'paypal' || !x.enabled || !x.hasToken ? '' : `${x.sandbox ? '<p class="hinweis"><b>Testmodus</b>, es wird kein echtes Geld bezahlt.</p>' : ''}
        ${x.zuletzt ? `<p class="hinweis">Zuletzt am ${dnZeit(x.zuletzt.zeit)} Uhr: <span>${esc(x.zuletzt.info)}</span></p>` : ''}
        ${seite ? netz.adresse ? `<p><button class="klein" data-dn-kopie="${esc(netz.adresse + x.pfad)}">Adresse der Spendenseite kopieren</button></p>` : '<p class="hinweis">Die Spendenseite ist noch nicht erreichbar, der Server hat keine Adresse im Internet.</p>' : ''}`,
      name, web: DN_WEB[id], schalter: !!x.enabled, knopf: x.hasToken ? 'Einstellen' : 'Einrichten',
      zustand: !x.enabled ? 'aus' : ok && !(kz && !kz.ok) ? 'an' : 'fehler',
      stand: !x.enabled ? 'ausgeschaltet' : !x.hasToken ? (id === 'paypal' ? 'Zugangsdaten fehlen' : 'Token fehlt') : id === 'kofi' ? kofiStand : x.connected ? 'verbunden' : x.info || 'getrennt',
    }, { einst, an: an => an && !x.hasToken ? einst() : op('donations.configure', { [id]: { enabled: an } }) });
  });

  // Spiele
  const spiele = [karte('eve', dnEveKarte(m.eve, m.tools), { einst: dnEve })];
  const st = m.steam || {};
  spiele.push(karte('steam', {
    name: 'Steam', web: DN_WEB.steam, knopf: st.verbunden ? 'Einstellen' : 'Einrichten',
    zustand: !st.verbunden ? 'aus' : st.fehler ? 'fehler' : 'an',
    stand: !st.verbunden ? 'nicht eingerichtet' : st.fehler || (st.spiel ? `${st.name} spielt ${st.spiel.name}` : `verbunden: ${st.name}`),
    inhalt: '<p class="hinweis">Aktuelles Spiel, Spielzeit und neue Erfolge für das Overlay <i>Steam</i> und eigene Actions.</p>',
  }, { einst: dnSteam }));

  // Suche nach Sounds und GIFs
  const z = m.medien || {};
  const medien = [['freesound', 'Freesound', 'freien Sounds'], ['klipy', 'KLIPY', 'GIFs']].map(([id, name, was]) => karte(id, {
    name, web: DN_WEB[id], zustand: z[id] ? 'an' : 'aus', stand: z[id] ? 'Schlüssel eingetragen' : 'nicht eingerichtet',
    inhalt: `<p class="hinweis">Suche nach ${was} im Soundboard</p>`, knopf: z[id] ? 'Einstellen' : 'Einrichten',
  }, { einst: () => zugangEintragen(id, !!z[id]) }));

  // Eigene Programme
  const tools = DN_TOOLS.map(t => karte('tool-' + t.id, dnToolKarte(t, m.tools, offline, versionen), { einst: t.einst }));

  // Fremde Dienste
  const fremd = await Promise.all(eigene.map(async x => {
    const id = 'fremd-' + x.id;
    let an = null, zustand = 'aus', stand = 'nur Link, kein Overlay eingetragen';
    if (x.overlay && x.ort === 'obs') {
      an = o.connected ? await dnObsAn(x).catch(() => null) : null;
      stand = !o.connected ? 'OBS ist nicht verbunden' : an === null ? 'Quelle in OBS nicht gefunden' : an ? 'an, eigene Browserquelle in OBS' : 'ausgeblendet';
      if (an === null && o.connected) zustand = 'fehler';
    } else if (x.overlay) {
      const e = (ebenen || []).find(e => e.pfad === dnSeite(x.id));
      an = !!(e && e.an);
      stand = an ? 'an, in „Alle Overlays zusammen“' : 'ausgeblendet';
    }
    if (an) zustand = 'an';
    return karte(id, { name: x.name, web: x.website, schalter: an, zustand, stand, knopf: 'Einstellen',
      extra: `<button class="gefahr" data-dn-weg="${esc(x.id)}">Entfernen</button>` },
    { einst: () => dnBearbeiten(x), an: ein => dnSchalten(x, ein) });
  }));

  const gruppe = (titel, karten) => `<h2 class="dn-titel">${titel}</h2><div class="dn-raster">${karten.join('')}</div>`;
  const html = gruppe('Plattformen', plattformen) + gruppe('OBS und Internet', [...stream, ...zugang]) + gruppe('Discord und Spenden', [...community, ...spenden])
    + gruppe('Spiele, Sounds und GIFs', [...spiele, ...medien])
    + gruppe('Meine Tools', tools)
    + `<div class="dn-fremdkopf"><h2 class="dn-titel">Weitere Dienste</h2><button class="primaer" id="dn-neu">+ Dienst hinzufügen</button></div>
      <p class="hinweis">Dienste mit eigenem Overlay, z. B. Tangia oder Sound Alerts. Hier blendest du sie ein und aus. Preise, Sounds und Ähnliches stellst du auf ihrer Webseite ein.</p>`
    + (fremd.length ? `<div class="dn-raster">${fremd.join('')}</div>` : '<p class="dn-leer">Noch kein weiterer Dienst eingetragen.</p>');
  dnAktionen = akt;
  const box = $('#dn-inhalt');
  if (box.dataset.stand === html) return;   // nichts Neues: Fokus und Mausziel behalten
  box.dataset.stand = html;
  box.innerHTML = html;
  // Sprungleiste zu den Gruppen
  const sprung = document.createElement('div');
  sprung.className = 'dn-sprung';
  box.querySelectorAll('.dn-titel').forEach(t => {
    const b = document.createElement('button');
    b.className = 'klein';
    b.textContent = t.textContent;
    b.onclick = () => t.scrollIntoView({ behavior: 'smooth' });
    sprung.append(b);
  });
  box.prepend(sprung);
  const alle = document.createElement('button');
  alle.id = 'dn-alle';
  alle.className = 'klein';
  sprung.append(alle);
  const ids = [...box.querySelectorAll('[data-dn-karte]')].map(k => k.dataset.dnKarte);
  alle.onclick = () => dnKlappeUm(ids, !ids.every(id => dnZu.has(id)));
  box.querySelectorAll('.dn-klapp').forEach(b => b.onclick = () => {
    const id = b.closest('[data-dn-karte]').dataset.dnKarte;
    dnKlappeUm([id], !dnZu.has(id));
  });
  dnKlappen();
  const danach = fn => versuch(async () => {
    try { await fn(); } finally {
      box.dataset.stand = '';               // Schalter immer auf den echten Stand zurücksetzen
      if ($('#dienste').classList.contains('aktiv')) await ladeDienste();
    }
  });
  box.querySelectorAll('[data-dn-einst]').forEach(b => b.onclick = danach(() => dnAktionen[b.dataset.dnEinst].einst()));
  box.querySelectorAll('[data-dn-tool]').forEach(b => b.onclick = danach(() => dnToolVerbinden(DN_TOOLS.find(t => t.id === b.dataset.dnTool))));
  box.querySelectorAll('[data-dn-an]').forEach(c => c.onchange = () => { c.disabled = true; danach(() => dnAktionen[c.dataset.dnAn].an(c.checked))(); });
  box.querySelectorAll('[data-dn-login]').forEach(b => b.onclick = danach(() => op('twitch.startLogin', { role: b.dataset.dnLogin })));
  box.querySelectorAll('[data-dn-logout]').forEach(b => b.onclick = danach(async () => {
    if (confirm('Konto wirklich trennen?')) await op('twitch.logout', { role: b.dataset.dnLogout });
  }));
  box.querySelectorAll('[data-dn-weg]').forEach(b => b.onclick = danach(() => dnEntfernen(eigene.find(x => x.id === b.dataset.dnWeg))));
  if ($('#dn-ts-ab')) $('#dn-ts-ab').onclick = danach(async () => {
    if (confirm('Server aus deinem Tailscale-Konto abmelden? Beim nächsten Einschalten musst du dich neu anmelden, und die Adresse kann sich ändern.')) await api('POST', 'internet', { abmelden: true });
  });
  box.querySelectorAll('[data-dn-kopie]').forEach(b => b.onclick = versuch(async () => { await kopieren(b.dataset.dnKopie); toast('Adresse kopiert'); }));
  $('#dn-neu').onclick = danach(() => dnBearbeiten(null));
}
// offene Ansicht auffrischen, aber nicht hinter einem offenen Dialog
setInterval(() => {
  if (document.querySelector('#dienste.aktiv') && !document.querySelector('dialog[open]')) ladeDienste().catch(() => {});
}, 5000);

// Karte „Tailscale“: was gerade zu tun ist, Schritt für Schritt
function dnTailscale(t) {
  const daheim = netz.standort !== 'internet';
  const link = (u, text) => `<p><a class="knopf primaer" href="${esc(u)}" target="_blank" rel="noopener">${text} ↗</a></p>`;
  const hilfe = '<p class="hinweis"><a href="#hilfe/internet">So geht’s</a></p>';
  const wozu = daheim ? 'Gibt dem Server eine kostenlose https-Adresse. Von außen erreichbar sind nur die Webhooks von Kick und Ko-fi und die Seiten, die du einschaltest (Chatbefehle, Spenden), die Weboberfläche bleibt im Heimnetz.'
    : 'Damit der Server dein OBS zu Hause steuern kann, ohne Portfreigabe am Router.';
  switch (t.zustand) {
    case 'aus': return { zustand: 'aus', stand: 'ausgeschaltet', inhalt: `<p class="hinweis">${wozu}</p>${hilfe}` };
    case 'keinContainer': return { zustand: 'fehler', stand: 'Der Tailscale-Container läuft nicht', inhalt: '<p class="hinweis">Auf dem Server <code>update --immer</code> ausführen.</p>' };
    case 'nichtInstalliert': return { zustand: 'fehler', stand: 'Tailscale ist auf diesem PC nicht installiert', inhalt: `<p class="hinweis">Installieren und starten, der Rest geht von hier aus.</p>${link('https://tailscale.com/download', 'Tailscale herunterladen')}` };
    case 'rechte': return { zustand: 'fehler', stand: 'Tailscale braucht einmal deine Erlaubnis', inhalt: '<p class="hinweis">Diesen Befehl im Terminal ausführen, der Rest geht von hier aus: <code>sudo tailscale set --operator=$USER</code></p>' };
    case 'anmelden': return { zustand: 'fehler', stand: 'Schritt 1: mit Tailscale verbinden', inhalt: `<p class="hinweis">Anmelden oder kostenloses Konto anlegen und auf „Connect“ klicken. Diese Seite merkt es von selbst.</p>${link(t.anmelden, 'Bei Tailscale anmelden')}` };
    case 'bestaetigen': return { zustand: 'fehler', stand: 'Bitte das Gerät im Tailscale-Konto bestätigen', inhalt: '' };
    case 'freigeben': return { zustand: 'fehler', stand: 'Schritt 2: Funnel erlauben', inhalt: `<p class="hinweis">Tailscale fragt einmalig, ob dieser Server aus dem Internet erreichbar sein darf.</p>${link(t.freigeben, 'Funnel erlauben')}` };
    case 'fehler': return { zustand: 'fehler', stand: 'Tailscale meldet einen Fehler', inhalt: `<p class="hinweis">${esc(t.fehler)}</p>${hilfe}` };
    case 'getrennt': return { zustand: 'fehler', stand: 'keine Verbindung zu Tailscale', inhalt: '' };
    case 'startet': return { zustand: 'aus', stand: 'wird eingerichtet …', inhalt: '' };
  }
  return daheim ? { zustand: 'an', stand: netz.adresse || 'verbunden', inhalt: `<p class="hinweis">Die fertigen Adressen stehen bei <b>Kick</b> und <b>Ko-fi</b> unter „Einstellen“. Eine ganz neue Adresse braucht bis zu 10 Minuten, bis sie überall funktioniert.</p>${netz.adresse ? `<p><button class="klein" data-dn-kopie="${esc(netz.adresse)}">Adresse kopieren</button></p>` : ''}` }
    : { zustand: 'an', stand: 'verbunden als ' + t.name, inhalt: `<p class="hinweis">Installiere Tailscale auch auf dem Streaming-PC und trage bei OBS dessen Tailscale-Adresse ein (beginnt mit 100.).</p>${hilfe}` };
}

// ---------- Vorhandene Einstellungen im Dialog zeigen ----------
// Leiht sich den Bereich aus seinem Tab und gibt ihn beim Schließen zurück (gleiche Felder, eine Stelle im Code).
function dnImDialog(titel, el) {
  return new Promise(fertig => {
    const platz = document.createComment('im Dialog');
    const dlg = document.createElement('dialog');
    dlg.className = 'dn-dialog';
    dlg.innerHTML = `<div class="dn-dialogkopf"><h2>${esc(titel)}</h2><button data-zu>Schließen</button></div>`;
    el.replaceWith(platz);
    dlg.appendChild(el);
    document.body.appendChild(dlg);
    dlg.querySelector('[data-zu]').onclick = () => dlg.close();
    // Links in die Hilfe: Dialog schließen, sonst verdeckt er die Seite
    dlg.addEventListener('click', ev => { if (ev.target.closest('a[href^="#"]')) dlg.close(); });
    dlg.addEventListener('close', ev => {
      if (ev.target !== dlg) return;
      platz.replaceWith(el);
      dlg.remove();
      fertig();
    });
    dlg.showModal();
  });
}
async function dnKonten() {
  await siLaden();
  await dnImDialog('YouTube und Kick verbinden', $('#si-konten-inhalt'));
}
async function dnDiscord() {
  community = await op('community.config');
  ladeDiscord();
  const el = $('#community-discord'), war = el.classList.contains('aktiv');
  el.classList.add('aktiv');
  await dnImDialog('Discord', el);
  el.classList.toggle('aktiv', war);
}

// ---------- Fremde Dienste ----------
function dnBearbeiten(alt) {
  return new Promise(fertig => {
    const dlg = document.createElement('dialog');
    dlg.className = 'dn-dialog';
    dlg.innerHTML = `<h2>${alt ? esc(alt.name) : 'Dienst hinzufügen'}</h2>
      <div class="formular">
        ${alt ? '' : `<label>Dienst<select data-f="vorlage">${Object.entries(DN_VORLAGEN).map(([k, v]) => `<option value="${k}">${esc(v.name || 'Anderer Dienst')}</option>`).join('')}</select></label>`}
        <label>Name<input data-f="name" maxlength="60"></label>
        <label>Overlay-Link (die Adresse, die der Dienst für die Browserquelle in OBS anzeigt)<input data-f="overlay" placeholder="https://…" autocomplete="off"></label>
        <label>Webseite für die Einstellungen<input data-f="website" placeholder="https://…"></label>
        <label>Anzeigen über<select data-f="ort">
          <option value="szene">„Alle Overlays zusammen“ (Position im Tab Overlays)</option>
          <option value="obs">Eigene Browserquelle in OBS (legt der Server an)</option></select></label>
      </div>
      <p class="dn-warn" data-meldung hidden></p>
      <p class="hinweis">Der Overlay-Link ist geheim, zeig ihn nicht im Stream. Nimm die alte Browserquelle des Dienstes danach aus OBS, sonst kommt alles doppelt.</p>
      <div class="knoepfe" style="margin-top:12px"><button class="primaer" data-ok>Speichern</button><button data-zu>Abbrechen</button></div>`;
    document.body.appendChild(dlg);
    const f = n => dlg.querySelector(`[data-f="${n}"]`);
    const melde = t => { const p = dlg.querySelector('[data-meldung]'); p.textContent = t; p.hidden = !t; };
    for (const n of ['name', 'overlay', 'website']) f(n).value = (alt || DN_VORLAGEN.tangia)[n] || '';
    f('ort').value = (alt && alt.ort) || 'szene';
    if (f('vorlage')) f('vorlage').onchange = () => { const v = DN_VORLAGEN[f('vorlage').value]; f('name').value = v.name; f('website').value = v.website; };
    dlg.addEventListener('close', () => { dlg.remove(); fertig(); });
    dlg.querySelector('[data-zu]').onclick = () => dlg.close();
    dlg.querySelector('[data-ok]').onclick = async () => {
      const ok = dlg.querySelector('[data-ok]');
      ok.disabled = true; melde('');
      try {
        const neu = { id: alt ? alt.id : uuid().slice(0, 8), name: f('name').value.trim(), overlay: f('overlay').value.trim(), website: f('website').value.trim(), ort: f('ort').value };
        if (alt && alt.quelle) neu.quelle = alt.quelle;
        if (!neu.name) throw new Error('Bitte einen Namen eintragen');
        for (const [n, t] of [['overlay', 'Overlay-Link'], ['website', 'Webseite']])
          if (neu[n] && !dnUrlOk(neu[n])) throw new Error(`${t}: bitte eine vollständige Adresse mit https:// eintragen`);
        if (!neu.overlay && !neu.website) throw new Error('Bitte mindestens den Overlay-Link oder die Webseite eintragen');
        if (neu.overlay && neu.ort === 'szene' && (!alt || alt.overlay !== neu.overlay || alt.ort !== 'szene')) {
          const r = await op('dienste.pruefen', { url: neu.overlay });
          if (r.einbettbar === false) {
            f('ort').value = 'obs';
            throw new Error('Dieser Dienst lässt sich nicht in „Alle Overlays zusammen“ einbetten. Ich habe auf „Eigene Browserquelle in OBS“ umgestellt, bitte noch einmal speichern.');
          }
          if (r.hinweis) toast(r.hinweis, true);
        }
        await dnUebernehmen(alt, neu);
        toast('Gespeichert');
        dlg.close();
      } catch (e) { melde(e.message); ok.disabled = false; }
    };
    dlg.showModal();
  });
}
function dnUrlOk(s) {
  try { return ['https:', 'http:'].includes(new URL(s).protocol); } catch { return false; }
}

async function dnUebernehmen(alt, neu) {
  const war = alt && alt.overlay ? alt.ort : null, wird = neu.overlay ? neu.ort : null;
  if (wird === 'obs') await dnObsAnlegen(neu);      // zuerst: ohne OBS bleibt alles beim Alten
  else delete neu.quelle;
  if (wird === 'szene') {
    await dateiSchreiben(dnSeite(neu.id), dnHtml(neu));
    await dnSzene(l => {
      const e = l.find(e => e.pfad === dnSeite(neu.id));
      if (e) e.name = neu.name; else l.push({ pfad: dnSeite(neu.id), name: neu.name, an: true, x: 0, y: 0, groesse: 100 });
    });
  }
  const liste = await dnListe();
  const i = liste.findIndex(x => x.id === neu.id);
  if (i < 0) liste.push(neu); else liste[i] = neu;
  await dnListeSpeichern(liste);
  if (war && war !== wird) await dnAufraeumen(alt);
}
async function dnEntfernen(x) {
  if (!confirm(`„${x.name}“ entfernen?` + (x.overlay && x.ort === 'obs' ? `\n\nDie Browserquelle „${x.quelle}“ wird auch in OBS gelöscht.` : ''))) return;
  await dnListeSpeichern((await dnListe()).filter(y => y.id !== x.id));
  if (x.overlay) await dnAufraeumen(x);
  toast(`„${x.name}“ entfernt`);
}
// alten Platz des Overlays freigeben
async function dnAufraeumen(x) {
  if (x.ort === 'obs') {
    try { await dnObs('RemoveInput', { inputName: x.quelle }); } catch { throw new Error(`Die Browserquelle „${x.quelle}“ konnte in OBS nicht gelöscht werden, bitte dort selbst entfernen.`); }
    return;
  }
  await dnSzene(l => { const i = l.findIndex(e => e.pfad === dnSeite(x.id)); if (i >= 0) l.splice(i, 1); });
  await api('DELETE', 'files?path=' + encodeURIComponent(dnSeite(x.id)));
}
async function dnSzene(aendern) {
  const s = await dnLesen('overlay-szene.json', {});
  s.ebenen = s.ebenen || [];
  aendern(s.ebenen);
  await jsonSchreiben('overlay-szene.json', s);
}
const dnSchalten = (x, an) => x.ort === 'obs' ? dnObsSchalten(x, an) : op('overlays.schalten', { pfad: dnSeite(x.id), an });

// Seite, die das fremde Overlay lädt. Mit ?test=1 (Vorschau) nur ein Platzhalter, damit nichts doppelt abspielt.
function dnHtml(x) {
  return `<!DOCTYPE html>
<html lang="de"><head><meta charset="utf-8"><title>${esc(x.name)}</title>
<style>
  html, body { margin: 0; width: 1920px; height: 1080px; overflow: hidden; background: transparent; }
  iframe { width: 1920px; height: 1080px; border: 0; display: block; }
  #platz { box-sizing: border-box; width: 1920px; height: 1080px; border: 6px dashed #00e5ff; display: grid; place-items: center; font: 700 64px system-ui, sans-serif; color: #00e5ff; }
</style></head><body>
<template id="dienst"><iframe src="${esc(x.overlay)}" title="${esc(x.name)}" allow="autoplay *; encrypted-media *"></iframe></template>
<template id="vorschau"><div id="platz">${esc(x.name)}</div></template>
<script>
  const test = new URLSearchParams(location.search).get('test') === '1';
  document.body.appendChild(document.getElementById(test ? 'vorschau' : 'dienst').content.cloneNode(true));
</script>
</body></html>
`;
}

// ---------- Eigene Browserquelle in OBS ----------
const dnObs = (requestType, requestData) => op('obs.request', { requestType, requestData: requestData || {} });
async function dnObsAnlegen(x) {
  if (!((status.modules || {}).obs || {}).connected) throw new Error('OBS ist nicht verbunden. Bitte OBS starten und dann noch einmal speichern.');
  x.quelle = x.quelle || `${x.name} (Streambot)`;
  const inputSettings = { url: x.overlay, width: 1920, height: 1080, shutdown: true };
  const da = (await dnObs('GetInputList')).inputs.some(i => i.inputName === x.quelle);
  if (da) return dnObs('SetInputSettings', { inputName: x.quelle, inputSettings });
  const s = await dnObs('GetCurrentProgramScene');
  await dnObs('CreateInput', { sceneName: s.currentProgramSceneName || s.sceneName, inputName: x.quelle, inputKind: 'browser_source', inputSettings, sceneItemEnabled: true });
}
// alle Szenen, in denen die Quelle liegt: [{sceneName, sceneItemId}]
async function dnObsStellen(x) {
  const { scenes } = await dnObs('GetSceneList');
  const l = await Promise.all(scenes.map(async ({ sceneName }) => {
    try { return { sceneName, sceneItemId: (await dnObs('GetSceneItemId', { sceneName, sourceName: x.quelle })).sceneItemId }; } catch { return null; }
  }));
  return l.filter(Boolean);
}
async function dnObsAn(x) {
  const l = await dnObsStellen(x);
  if (!l.length) return null;
  const an = await Promise.all(l.map(s => dnObs('GetSceneItemEnabled', s)));
  return an.some(a => a.sceneItemEnabled);
}
async function dnObsSchalten(x, an) {
  const l = await dnObsStellen(x);
  if (!l.length) throw new Error(`„${x.quelle}“ gibt es in OBS nicht mehr`);
  for (const s of l) await dnObs('SetSceneItemEnabled', { ...s, sceneItemEnabled: an });
}
