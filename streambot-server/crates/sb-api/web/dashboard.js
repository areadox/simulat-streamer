// Tab „Dashboard“: Seiten mit frei angeordneten Kacheln (Chat, Stream-Infos, OBS, Umfragen …).
// Die Anordnung speichert der Server (sb-core/src/dashboard.rs).
// Das Creator Dashboard von Twitch lässt sich nicht einbetten, das verbietet Twitch. Darum kommen seine
// Funktionen als eigene Kacheln über die Twitch-Schnittstelle, die Originale öffnen als Fenster.
'use strict';

const ladeDashboard = (() => {
  const SPALTEN = 12, ZEILE = 40, LUECKE = 10;
  const SCHMAL = matchMedia('(max-width: 900px)');

  let stand = 0, seiten = null, seite = null;   // seite = Kennung der gezeigten Seite
  let bearbeiten = false, vorher = null;        // vorher = Stand beim Klick auf „Anpassen“
  const lebend = new Map();                     // Kachel-Kennung → { el, k, schluessel, neu, takt, ereignis, zuletzt }

  const kurz = () => uuid().slice(0, 8);
  const zahl = n => Number(n || 0).toLocaleString('de-DE', { maximumFractionDigits: 0 });
  const uhr = t => new Date(t).toLocaleTimeString('de-DE', { hour: '2-digit', minute: '2-digit' });
  const minuten = s => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}`;
  const kanal = () => ((status.modules || {}).twitch || {}).broadcaster || null;
  const aktuelle = () => seiten.find(s => s.id === seite) || seiten[0];
  const imTab = () => $('#dashboard').classList.contains('aktiv');
  const sichtbar = () => imTab() && !document.hidden;

  function mitKanal() {
    const k = kanal();
    if (!k) throw new Error('Twitch ist nicht verbunden. Das geht in der Übersicht.');
    return k;
  }

  // ---------- Kacheln: Stream und Chat ----------
  function streamInfo(box) {
    box.innerHTML = `<form class="db-form">
      <label>Titel <input name="titel" maxlength="140" autocomplete="off"></label>
      <label>Spiel / Kategorie <input name="spiel" list="db-spiele" autocomplete="off"></label>
      <label>Tags <input name="tags" autocomplete="off" placeholder="Deutsch, Chill, Community"></label>
      <datalist id="db-spiele"></datalist>
      <button class="primaer">Jetzt setzen</button><div class="db-ergebnis" role="status"></div></form>`;
    const f = box.firstElementChild;
    let angefasst = false, suche;
    f.oninput = e => {
      angefasst = true;
      if (e.target.name !== 'spiel') return;
      clearTimeout(suche);
      const q = f.spiel.value.trim();
      if (q.length > 1) suche = setTimeout(async () => {
        const namen = await op('twitch.searchCategories', { query: q }).catch(() => []);
        f.querySelector('datalist').innerHTML = namen.map(n => `<option value="${esc(n)}">`).join('');
      }, 350);
    };
    f.onsubmit = versuch(async e => {
      e.preventDefault();
      const aus = f.querySelector('.db-ergebnis');
      aus.innerHTML = '<p class="hinweis">Wird übernommen …</p>';
      try {
        aus.innerHTML = siErgebnis(await op('streaminfo.setzen', { titel: f.titel.value.trim(), spiel: f.spiel.value.trim(), tags: f.tags.value }));
        angefasst = false;
      } catch (x) { aus.innerHTML = ''; throw x; }
    });
    return {
      takt: 120, ereignis: /^Twitch\.(StreamUpdate|ChannelUpdate|StreamOnline)$/,
      // was gerade eingetippt wird, bleibt stehen
      async neu() {
        if (angefasst) return;
        const t = kanal() && await op('twitch.getChannel').catch(() => null);
        const d = t ? { titel: t.title, spiel: t.game, tags: t.tags } : await op('streaminfo.get');
        if (angefasst) return;
        f.titel.value = d.titel || ''; f.spiel.value = d.spiel || ''; f.tags.value = (d.tags || []).join(', ');
      },
    };
  }

  const NAMEN = { twitch: 'Twitch', youtube: 'YouTube', kick: 'Kick' };
  const FARBEN = ['#ff7f50', '#5cd6ff', '#9dff6b', '#ffd34d', '#ff8ad8', '#b79bff', '#5dffc3', '#ff9d9d'];
  function namenFarbe(farbe, name) {
    if (!/^#[0-9a-f]{6}$/i.test(farbe || '')) return FARBEN[[...String(name)].reduce((h, z) => (h * 31 + z.codePointAt(0)) >>> 0, 0) % FARBEN.length];
    // dunkle Farben aufhellen, sonst sind sie hier nicht lesbar
    let rgb = [1, 3, 5].map(i => parseInt(farbe.slice(i, i + 2), 16));
    while (rgb[0] * .299 + rgb[1] * .587 + rgb[2] * .114 < 120) rgb = rgb.map(c => c + (255 - c) * .2);
    return `rgb(${rgb.map(Math.round).join(',')})`;
  }
  const emoteUrl = (p, id) => p === 'kick' ? `https://files.kick.com/emotes/${encodeURIComponent(id)}/fullsize` : `https://static-cdn.jtvnw.net/emoticons/v2/${encodeURIComponent(id)}/default/dark/2.0`;
  function nachricht(e) {
    const teile = Array.isArray(e.fragmente) && e.fragmente.length ? e.fragmente : [{ text: e.text }];
    const text = teile.map(t => t.type === 'emote' && t.emote && t.emote.id ? `<img class="db-emote" src="${esc(emoteUrl(e.p, t.emote.id))}" alt="${esc(t.text)}" title="${esc(t.text)}">` : esc(t.text)).join('');
    const rolle = { 4: '📺', 3: '🛡️', 2: '💎' }[e.rolle] || '';
    const mod = e.p === 'twitch' && e.rolle < 3 ? `<span class="db-mod">${e.id ? '<button data-mod="weg" title="Diese Nachricht löschen" aria-label="Diese Nachricht löschen">🗑</button>' : ''}${e.login ? '<button data-mod="pause" title="10 Minuten Timeout" aria-label="10 Minuten Timeout">⏱</button><button data-mod="bann" title="Bannen" aria-label="Bannen">⛔</button>' : ''}</span>` : '';
    return `<li data-p="${esc(e.p)}" data-id="${esc(e.id)}" data-nutzer="${esc(e.nutzer)}" data-login="${esc(e.login || '')}" data-name="${esc(e.name)}"><small>${esc(uhr(e.zeit * 1000))}</small> <i class="db-p ${esc(e.p)}" title="${esc(NAMEN[e.p] || e.p)}"></i>${rolle} <b style="color:${namenFarbe(e.farbe, e.name)}">${esc(e.name)}</b>${e.betrag ? ` <span class="db-betrag">${esc(e.betrag)}</span>` : ''}: ${text}${mod}</li>`;
  }
  function chat(box) {
    box.classList.add('db-spalte');
    box.innerHTML = `<ul class="db-chat"></ul><p class="hinweis db-chat-leer">Noch keine Nachrichten.</p>
      <form class="db-senden"><select name="ziel" aria-label="Plattform"></select><input name="text" maxlength="500" autocomplete="off" placeholder="Nachricht schreiben …" aria-label="Nachricht"><button class="primaer">Senden</button></form>`;
    const liste = box.querySelector('ul'), f = box.querySelector('form');
    let ab = 0, kanaele = [];
    liste.onclick = versuch(async e => {
      const b = e.target.closest('[data-mod]');
      if (!b) return;
      const { id, login, name } = b.closest('li').dataset;
      if (b.dataset.mod === 'weg') await op('twitch.deleteMessage', { msgId: id });
      if (b.dataset.mod === 'pause') { await op('twitch.timeout', { user: login, duration: 600 }); toast(`${name} hat 10 Minuten Pause`); }
      if (b.dataset.mod === 'bann' && confirm(`${name} wirklich bannen?`)) { await op('twitch.ban', { user: login }); toast(`${name} ist gebannt`); }
    });
    f.onsubmit = versuch(async e => {
      e.preventDefault();
      const text = f.text.value.trim();
      if (!text) return;
      const ziele = kanaele.filter(k => k.schreibt && (f.ziel.value === 'alle' || f.ziel.value === k.id));
      if (!ziele.length) throw new Error('Kein Chat verbunden');
      const r = await Promise.allSettled(ziele.map(k => op(k.id + '.sendMessage', { message: text, bot: false })));
      if (r.some(x => x.status === 'fulfilled')) f.text.value = '';
      const schlecht = r.map((x, i) => x.status === 'rejected' ? `${NAMEN[ziele[i].id]}: ${x.reason.message}` : '').filter(Boolean);
      if (schlecht.length) throw new Error(schlecht.join(' '));
    });
    return {
      takt: 30, ereignis: /\.(ChatMessage|Message|SuperChat|SuperSticker|ChatMessageDeleted|MessageDeleted|ChatUserCleared|UserBanned|UserTimedOut|ChatCleared)$/,
      async neu() {
        const r = await op('chat.verlauf', { ab });
        // Server neu gestartet: Zählung beginnt von vorn
        if (r.nummer < ab) liste.innerHTML = '';
        ab = r.nummer;
        const unten = liste.scrollHeight - liste.scrollTop - liste.clientHeight < 60;
        const weg = (p, wahl) => liste.querySelectorAll(`li[data-p="${CSS.escape(p)}"]`).forEach(li => { if (wahl(li.dataset)) li.remove(); });
        for (const e of r.liste) {
          if (e.art === 'text') liste.insertAdjacentHTML('beforeend', nachricht(e));
          else if (e.art === 'weg') weg(e.p, d => e.alle || (e.id !== undefined ? d.id === String(e.id) : d.nutzer === String(e.nutzer)));
        }
        while (liste.children.length > 200) liste.firstChild.remove();
        // nur mitrollen, wenn man nicht gerade weiter oben liest
        if (unten) liste.scrollTop = liste.scrollHeight;
        box.querySelector('.db-chat-leer').hidden = !!liste.children.length;
        if (JSON.stringify(r.kanaele) !== JSON.stringify(kanaele)) {
          kanaele = r.kanaele;
          const wahl = f.ziel.value, geht = kanaele.filter(k => k.schreibt);
          f.ziel.innerHTML = (geht.length > 1 ? '<option value="alle">alle</option>' : '') + geht.map(k => `<option value="${esc(k.id)}">${esc(NAMEN[k.id] || k.id)}</option>`).join('');
          if (wahl) f.ziel.value = wahl;
          if (!f.ziel.value && f.ziel.options.length) f.ziel.selectedIndex = 0;
          f.ziel.hidden = geht.length < 2;
        }
      },
    };
  }

  function aktivitaeten(box, k) {
    box.innerHTML = '<ul class="akt-liste db-akt"></ul>';
    let oben = Infinity;
    return {
      takt: 60, ereignis: /^(Twitch|YouTube|Kick|Kofi|PayPal|StreamElements|Streamlabs)\.(?!.*Message$)/,
      async neu() {
        const arten = ladeAktivitaeten.ARTEN.filter(a => (k.opt.arten || []).includes(a.id)).flatMap(a => a.arten);
        const { liste } = await op('aktivitaeten.liste', { anzahl: 50, ...(arten.length ? { arten } : {}) });
        box.firstElementChild.innerHTML = liste.map(e => ladeAktivitaeten.zeile(e, e.nr > oben)).join('') || '<li class="hinweis">Noch nichts passiert.</li>';
        oben = liste.length ? liste[0].nr : 0;
      },
    };
  }

  const ZAHLEN = [['zuschauer', 'Zuschauer'], ['laufzeit', 'Laufzeit'], ['spitze', 'Spitze'], ['neueFollower', 'Neue Follower'], ['neueSubs', 'Neue Subs'], ['nachrichten', 'Chatnachrichten'],
    ['chatter', 'Leute im Chat'], ['bits', 'Bits'], ['spenden', 'Spenden'], ['raids', 'Raids'], ['follower', 'Follower gesamt'], ['subs', 'Subs gesamt'],
    ['zuschauerTwitch', 'Zuschauer bei Twitch'], ['zuschauerYoutube', 'Zuschauer bei YouTube'], ['zuschauerKick', 'Zuschauer bei Kick'], ['aboYoutube', 'YouTube-Abonnenten']];
  const ZAHLEN_VORGABE = ['zuschauer', 'laufzeit', 'neueFollower', 'neueSubs', 'nachrichten', 'follower'];
  function zahlen(box, k) {
    box.innerHTML = '<div class="db-zahlen"></div>';
    const gewaehlt = (k.opt.werte || []).length ? k.opt.werte : ZAHLEN_VORGABE;
    return {
      takt: 30,
      async neu() {
        const w = await op('zaehler.get'), werte = w.werte || w;
        const zeige = (id, v) => v === null || v === undefined ? '–' : id === 'laufzeit' ? (v ? `${Math.floor(v / 3600)}:${String(Math.floor(v / 60) % 60).padStart(2, '0')} h` : '–') : Number(v).toLocaleString('de-DE', { maximumFractionDigits: id === 'spenden' ? 2 : 0 });
        box.firstElementChild.innerHTML = ZAHLEN.filter(([id]) => gewaehlt.includes(id)).map(([id, name]) => `<div><span>${name}</span><b>${esc(zeige(id, werte[id]))}</b></div>`).join('');
      },
    };
  }

  // ---------- Kacheln: Twitch steuern ----------
  const fragen = (titel, label) => formDialog(titel, [{ name: 'x', label }], {}).then(r => r && r.x.trim());
  // modus = Feld in den Chat-Einstellungen von Twitch, der Knopf zeigt dann an oder aus
  const SCHNELL = [
    { id: 'clip', name: '🎬 Clip erstellen', tun: async () => { const c = await op('twitch.createClip'); toast('Clip erstellt'); if (/^https:/.test(c.editUrl || '')) window.open(c.editUrl, '_blank', 'noopener'); } },
    { id: 'marker', name: '📍 Marker setzen', tun: async () => { await op('twitch.createMarker'); toast('Marker gesetzt'); } },
    { id: 'raid', name: '🚀 Raid starten', tun: async () => { const n = await fragen('Raid starten', 'Kanalname'); if (n) { await op('twitch.raid', { user: n }); toast(`Raid zu ${n} vorbereitet`); } } },
    { id: 'raidStopp', name: 'Raid abbrechen', tun: async () => { await op('twitch.cancelRaid'); toast('Raid abgebrochen'); } },
    { id: 'shoutout', name: '📣 Shoutout', tun: async () => { const n = await fragen('Shoutout', 'Kanalname'); if (n) { await op('twitch.shoutout', { login: n }); toast(`Shoutout für ${n}`); } } },
    { id: 'ansage', name: '📢 Ankündigung', tun: async () => { const t = await fragen('Ankündigung im Chat', 'Text'); if (t) { await op('twitch.announce', { message: t }); toast('Gesendet'); } } },
    { id: 'emote', name: 'Nur Emotes', modus: 'emote_mode', param: 'emoteOnly' },
    { id: 'abo', name: 'Nur Abonnenten', modus: 'subscriber_mode', param: 'subscriberOnly' },
    { id: 'follower', name: 'Nur Follower', modus: 'follower_mode', param: 'followerMode' },
    { id: 'langsam', name: 'Langsamer Chat', modus: 'slow_mode', param: 'slowMode' },
    { id: 'leeren', name: '🧹 Chat leeren', tun: async () => { if (confirm('Den ganzen Twitch-Chat leeren?')) { await op('twitch.clearChat'); toast('Chat geleert'); } } },
  ];
  const SCHNELL_VORGABE = ['clip', 'marker', 'raid', 'shoutout', 'emote', 'langsam'];
  function schnell(box, k) {
    const gewaehlt = SCHNELL.filter(s => ((k.opt.knoepfe || []).length ? k.opt.knoepfe : SCHNELL_VORGABE).includes(s.id));
    box.innerHTML = `<div class="db-tasten">${gewaehlt.map(s => `<button data-id="${s.id}" ${s.modus ? 'aria-pressed="false"' : ''}>${s.name}</button>`).join('')}</div>`;
    let modi = {};
    const zeige = () => box.querySelectorAll('[aria-pressed]').forEach(b => b.setAttribute('aria-pressed', String(!!modi[SCHNELL.find(s => s.id === b.dataset.id).modus])));
    box.querySelectorAll('button').forEach(b => b.onclick = versuch(async () => {
      const s = SCHNELL.find(x => x.id === b.dataset.id);
      mitKanal();
      b.disabled = true;
      try {
        if (s.modus) { modi = await op('twitch.chatSettings', { [s.param]: !modi[s.modus] }); zeige(); } else await s.tun();
      } finally { b.disabled = false; }
    }));
    return { takt: 60, async neu() { mitKanal(); if (gewaehlt.some(s => s.modus)) { modi = await op('twitch.getChatSettings'); zeige(); } } };
  }

  function werbung(box) {
    box.innerHTML = `<p class="db-werbung"></p><div class="db-tasten">${[30, 60, 90, 120, 150, 180].map(s => `<button data-s="${s}">${s} s</button>`).join('')}</div>`;
    let plan = null, laeuftBis = 0;
    const zeige = () => {
      const jetzt = Date.now(), rest = laeuftBis - jetzt;
      const naechste = plan && plan.next_ad_at ? new Date(Number(plan.next_ad_at) ? plan.next_ad_at * 1000 : plan.next_ad_at) : null;
      const text = rest > 0 ? `<b>Werbung läuft</b>, noch ${minuten(rest / 1000)}`
        : naechste && naechste > jetzt ? `Nächste geplante Werbung um <b>${esc(uhr(naechste))}</b>, in ${minuten((naechste - jetzt) / 1000)}` : 'Keine Werbung geplant.';
      box.querySelector('p').innerHTML = text;
    };
    box.querySelectorAll('button').forEach(b => b.onclick = versuch(async () => {
      const sek = Number(b.dataset.s);
      if (!confirm(`Jetzt ${sek} Sekunden Werbung zeigen?`)) return;
      const r = await op('twitch.runAd', { length: sek });
      laeuftBis = Date.now() + ((r && r.length) || sek) * 1000;
      zeige();
    }));
    return { takt: 120, ereignis: /^Twitch\.AdRun$/, sekunde: zeige, async neu() { mitKanal(); plan = await op('twitch.adSchedule'); zeige(); } };
  }

  const balken = (name, wert, summe, dazu, knopf = '') => {
    const p = summe ? Math.round(wert / summe * 100) : 0;
    return `<div class="db-balken"><i style="width:${p}%"></i><span>${esc(name)}</span><b>${p} %</b><small>${dazu}</small>${knopf}</div>`;
  };
  // Umfrage und Vorhersage: laufende zeigen, sonst das Formular zum Starten
  function abstimmung(art) {
    const umfrage = art === 'umfrage';
    return box => {
      box.innerHTML = `<div class="db-lauf"></div><form class="db-form">
        <label>Frage <input name="titel" maxlength="${umfrage ? 60 : 45}" required autocomplete="off"></label>
        <label>${umfrage ? 'Antworten, eine pro Zeile (2 bis 5)' : 'Mögliche Ausgänge, einer pro Zeile (2 bis 10)'} <textarea name="wahl" rows="3" required></textarea></label>
        <label>Dauer <select name="dauer"><option value="60">1 Minute</option><option value="120" selected>2 Minuten</option><option value="300">5 Minuten</option><option value="600">10 Minuten</option></select></label>
        <button class="primaer">${umfrage ? 'Umfrage starten' : 'Vorhersage starten'}</button></form>`;
      const lauf = box.querySelector('.db-lauf'), f = box.querySelector('form');
      let d = null;
      const zeige = () => {
        const st = d && d.status, aktiv = st === 'ACTIVE' || st === 'LOCKED';
        f.hidden = aktiv;
        const zuletzt = d && Date.now() - new Date(d.ended_at || 0) < 600000;
        if (!d || !aktiv && !zuletzt) { lauf.innerHTML = ''; return; }
        const wahl = umfrage ? d.choices : d.outcomes, wert = x => umfrage ? x.votes : x.channel_points;
        const summe = wahl.reduce((s, x) => s + (wert(x) || 0), 0);
        lauf.innerHTML = `<h3>${esc(d.title)}</h3><p class="hinweis">${st === 'ACTIVE' ? '<span class="db-rest"></span>' : st === 'LOCKED' ? 'Geschlossen. Was ist es geworden?' : st === 'CANCELED' ? 'Abgebrochen' : 'Beendet'}</p>`
          + wahl.map(x => balken(x.title + (x.id === d.winning_outcome_id ? ' ✓' : ''), wert(x) || 0, summe, umfrage ? `${zahl(x.votes)} Stimmen` : `${zahl(x.channel_points)} Punkte`,
            !umfrage && aktiv ? `<button class="klein" data-gewinner="${esc(x.id)}">Gewinnt</button>` : '')).join('')
          + (!aktiv ? '' : umfrage ? '<button data-tun="ende">Umfrage beenden</button>'
            : `<div class="knoepfe">${st === 'ACTIVE' ? '<button data-tun="sperren">Einsätze schließen</button>' : ''}<button data-tun="abbruch" class="gefahr">Abbrechen, Punkte zurück</button></div>`);
        lauf.querySelectorAll('[data-tun], [data-gewinner]').forEach(b => b.onclick = versuch(async () => {
          const g = wahl.find(x => x.id === b.dataset.gewinner), t = b.dataset.tun;
          if (g && !confirm(`„${g.title}“ gewinnt? Die Punkte werden sofort verteilt.`)) return;
          if (t === 'abbruch' && !confirm('Vorhersage abbrechen? Alle bekommen ihre Punkte zurück.')) return;
          d = g ? await op('twitch.resolvePrediction', { outcome: g.id })
            : await op(t === 'ende' ? 'twitch.endPoll' : t === 'sperren' ? 'twitch.lockPrediction' : 'twitch.cancelPrediction', {});
          zeige();
        }));
        sekunde();
      };
      const sekunde = () => {
        const r = lauf.querySelector('.db-rest');
        if (!r) return;
        const ende = new Date(d.started_at || d.created_at).getTime() + (d.duration || d.prediction_window || 0) * 1000;
        r.textContent = `Noch ${minuten(Math.max(0, ende - Date.now()) / 1000)}`;
      };
      f.onsubmit = versuch(async e => {
        e.preventDefault();
        const wahl = f.wahl.value.split('\n').map(x => x.trim()).filter(Boolean);
        d = umfrage ? await op('twitch.createPoll', { title: f.titel.value.trim(), choices: wahl, duration: Number(f.dauer.value) })
          : await op('twitch.createPrediction', { title: f.titel.value.trim(), outcomes: wahl, duration: Number(f.dauer.value) });
        f.reset();
        zeige();
      });
      return {
        takt: 60, ereignis: umfrage ? /^Twitch\.Poll/ : /^Twitch\.Prediction/, sekunde,
        async neu() { mitKanal(); d = await op(umfrage ? 'twitch.getPoll' : 'twitch.getPrediction'); zeige(); },
      };
    };
  }

  // ---------- Kacheln: Twitch-Seiten ----------
  // Twitch erlaubt Player und Chat nur auf https-Seiten oder unter „localhost“
  const einbettbar = () => location.protocol === 'https:' || location.hostname === 'localhost';
  const fenster = (name, url, b, h) => window.open(url, name, `popup,width=${b},height=${h}`);
  function twitchRahmen(was) {
    return box => {
      const k = kanal();
      if (!k) { box.innerHTML = '<p class="hinweis">Twitch ist nicht verbunden. Das geht in der Übersicht.</p>'; return {}; }
      const login = encodeURIComponent(k.login), hier = encodeURIComponent(location.hostname);
      if (einbettbar()) {
        rahmen(box, was === 'player' ? `https://player.twitch.tv/?channel=${login}&parent=${hier}&muted=true` : `https://www.twitch.tv/embed/${login}/chat?parent=${hier}&darkpopout`, was === 'player' ? 'Stream-Vorschau' : 'Twitch-Chat');
        return {};
      }
      const lokal = location.hostname === '127.0.0.1';
      box.innerHTML = `<p>${lokal ? 'Twitch zeigt das nur, wenn du diese Seite über „localhost“ öffnest.' : 'Twitch erlaubt das nur auf Seiten mit https. Im Heimnetz läuft diese Seite ohne, darum geht es hier nur als eigenes Fenster.'}</p>
        <div class="knoepfe">${lokal ? `<a class="knopf primaer" href="http://localhost:${esc(location.port)}/${esc(location.hash)}">Über localhost öffnen</a>` : ''}<button>Als Fenster öffnen</button></div>`;
      box.querySelector('button').onclick = () => was === 'player' ? fenster('tw-player', `https://player.twitch.tv/?channel=${login}&parent=twitch.tv&player=popout&muted=true`, 800, 480) : fenster('tw-chat', `https://www.twitch.tv/popout/${login}/chat`, 380, 700);
      return {};
    };
  }
  function rahmen(box, url, titel, sandbox) {
    const r = document.createElement('iframe');
    if (sandbox) r.sandbox = sandbox;
    r.title = titel;
    r.allow = 'autoplay; fullscreen';
    r.referrerPolicy = 'strict-origin-when-cross-origin';
    r.src = url;
    box.classList.add('db-randlos');
    box.replaceChildren(r);
  }

  const TWITCH_SEITEN = [
    { id: 'manager', name: 'Stream-Manager', text: 'Das ganze Creator Dashboard', url: n => `https://dashboard.twitch.tv/u/${n}/stream-manager`, b: 1400, h: 900 },
    { id: 'feed', name: 'Aktivitäts-Feed', url: n => `https://dashboard.twitch.tv/popout/u/${n}/stream-manager/activity-feed`, b: 400, h: 700 },
    { id: 'info', name: 'Stream-Infos', url: n => `https://dashboard.twitch.tv/popout/u/${n}/stream-manager/edit-stream-info`, b: 420, h: 750 },
    { id: 'chat', name: 'Chat', url: n => `https://www.twitch.tv/popout/${n}/chat`, b: 380, h: 700 },
    { id: 'mod', name: 'Mod-Ansicht', url: n => `https://www.twitch.tv/moderator/${n}`, b: 1400, h: 900 },
    { id: 'videos', name: 'Videos', url: n => `https://dashboard.twitch.tv/u/${n}/content/video-producer`, b: 1200, h: 850 },
    { id: 'einstellungen', name: 'Stream-Einstellungen', url: n => `https://dashboard.twitch.tv/u/${n}/settings/stream`, b: 1100, h: 850 },
  ];
  function twitchFenster(box, k) {
    const gewaehlt = TWITCH_SEITEN.filter(s => !(k.opt.seiten || []).length || k.opt.seiten.includes(s.id));
    box.innerHTML = `<div class="db-tasten">${gewaehlt.map(s => `<button data-id="${s.id}" ${s.text ? `title="${s.text}"` : ''}>${s.name} ↗</button>`).join('')}</div>
      <p class="hinweis">Twitch verbietet es, das Creator Dashboard in andere Seiten einzubauen. Hier öffnet es sich als eigenes Fenster, angemeldet bist du dort wie sonst auch im Browser.</p>`;
    box.querySelectorAll('button').forEach(b => b.onclick = versuch(async () => {
      const s = TWITCH_SEITEN.find(x => x.id === b.dataset.id);
      fenster('tw-' + s.id, s.url(encodeURIComponent(mitKanal().login)), s.b, s.h);
    }));
    return {};
  }

  // ---------- Kacheln: OBS, Actions, Soundboard ----------
  function obs(box) {
    box.innerHTML = '<div class="db-obs"></div>';
    const ziel = box.firstElementChild;
    const frage = (requestType, requestData) => op('obs.request', { requestType, ...(requestData ? { requestData } : {}) });
    let gezeigt = '';
    return {
      takt: 15, ereignis: /^Obs\.(Connected|Disconnected|SceneChanged|Streaming|Recording)|^Obs\.Event$/,
      // von den Rohereignissen interessieren nur Stummschalten und geänderte Szenen
      passt: e => e.event !== 'Obs.Event' || /^(InputMuteStateChanged|SceneListChanged|InputCreated|InputRemoved|InputNameChanged)$/.test(e.args.eventType),
      async neu() {
        let s, stream, rec, quellen;
        try {
          [s, stream, rec, quellen] = await Promise.all([frage('GetSceneList'), frage('GetStreamStatus'), frage('GetRecordStatus'), frage('GetInputList')]);
        } catch (e) { ziel.innerHTML = gezeigt = ''; throw e; }
        const ton = (quellen.inputs || []).filter(i => /wasapi|coreaudio|pulse|pipewire|alsa|jack|asio|sck_audio/.test(i.unversionedInputKind || i.inputKind || '')).map(i => i.inputName);
        const stumm = await Promise.all(ton.map(inputName => frage('GetInputMute', { inputName }).then(r => r.inputMuted).catch(() => null)));
        const html = `<div class="db-tasten"><button data-los="stream" class="${stream.outputActive ? 'db-an' : ''}">${stream.outputActive ? '■ Stream beenden' : '● Stream starten'}</button><button data-los="rec" class="${rec.outputActive ? 'db-an' : ''}">${rec.outputActive ? '■ Aufnahme beenden' : '● Aufnahme starten'}</button></div>
          <h3>Szenen</h3><div class="db-tasten">${(s.scenes || []).map(x => x.sceneName).reverse().map(n => `<button data-szene="${esc(n)}" aria-pressed="${n === s.currentProgramSceneName}">${esc(n)}</button>`).join('')}</div>
          ${ton.length ? `<h3>Ton</h3><div class="db-tasten">${ton.map((n, i) => stumm[i] === null ? '' : `<button data-ton="${esc(n)}" data-stumm="${stumm[i]}" class="${stumm[i] ? 'db-stumm' : ''}" title="${stumm[i] ? 'Ton einschalten' : 'Stumm schalten'}">${stumm[i] ? '🔇' : '🔊'} ${esc(n)}</button>`).join('')}</div>` : ''}`;
        if (html === gezeigt) return;
        ziel.innerHTML = gezeigt = html;
        const nochmal = () => { const l = lebend.get(box.dataset.kachel); if (l) setTimeout(() => aktualisieren(l), 400); };
        ziel.querySelectorAll('[data-szene]').forEach(b => b.onclick = versuch(async () => { await op('obs.setScene', { scene: b.dataset.szene }); nochmal(); }));
        ziel.querySelectorAll('[data-ton]').forEach(b => b.onclick = versuch(async () => { await op('obs.setInputMute', { input: b.dataset.ton, muted: b.dataset.stumm !== 'true' }); nochmal(); }));
        ziel.querySelectorAll('[data-los]').forEach(b => b.onclick = versuch(async () => {
          const st = b.dataset.los === 'stream', an = st ? stream.outputActive : rec.outputActive;
          if (st && !confirm(an ? 'Stream wirklich beenden?' : 'Stream jetzt starten?')) return;
          await op(st ? (an ? 'obs.stopStream' : 'obs.startStream') : an ? 'obs.stopRecording' : 'obs.startRecording');
          nochmal();
        }));
      },
    };
  }

  function actionTasten(box, k) {
    return {
      async neu() {
        const alle = await api('GET', 'actions'), l = (k.opt.actions || []).map(id => alle.find(a => a.id === id)).filter(Boolean);
        box.innerHTML = l.length ? `<div class="db-tasten">${l.map(a => `<button data-id="${esc(a.id)}">▶ ${esc(a.name)}</button>`).join('')}</div>`
          : '<p class="hinweis">Welche Actions sollen hier als Knopf stehen? Klick auf „Anpassen“ und dann bei dieser Kachel auf ⚙.</p>';
        box.querySelectorAll('button').forEach(b => b.onclick = versuch(async () => {
          await api('POST', `actions/${b.dataset.id}/run`, {});
          toast(`„${l.find(a => a.id === b.dataset.id).name}“ gestartet`);
        }));
      },
    };
  }

  function soundboard(box, k) {
    return {
      async neu() {
        const alle = (await sbdLaden()).eintraege.filter(e => e.an !== false), wahl = k.opt.eintraege || [];
        const l = wahl.length ? alle.filter(e => wahl.includes(e.id)) : alle;
        box.innerHTML = l.length ? `<div class="db-tasten">${l.map((e, i) => `<button data-i="${i}">${e.bild && !sbdIstVideo(e.bild) ? `<img src="${esc(sbdUrl(e.bild))}" alt="">` : '🔊'} ${esc(e.name)}</button>`).join('')}<button data-stopp class="gefahr">■ Stopp</button></div>`
          : '<p class="hinweis">Im Soundboard ist noch nichts angelegt.</p>';
        box.querySelectorAll('button').forEach(b => b.onclick = versuch(async () => {
          await op('core.broadcastJson', { json: 'stopp' in b.dataset ? JSON.stringify({ areadox: 'soundboard', aktion: 'stop' }) : sbdNachricht(l[b.dataset.i]) });
        }));
      },
    };
  }

  // ---------- Kacheln: eigene Webseite und Notizen ----------
  function webseite(box, k) {
    const url = String(k.opt.url || '').trim();
    const alsFenster = text => {
      box.innerHTML = `<p>${text}</p><button>Als Fenster öffnen</button>`;
      box.querySelector('button').onclick = () => fenster('db-' + k.id, url, 1100, 800);
    };
    return {
      async neu() {
        if (box.firstElementChild) return;
        if (!/^https?:\/\/[^/]/i.test(url)) { box.innerHTML = '<p class="hinweis">Welche Seite soll hier stehen? Klick auf „Anpassen“ und dann bei dieser Kachel auf ⚙.</p>'; return; }
        if (/^http:/i.test(url) && location.protocol === 'https:') return alsFenster('Diese Adresse beginnt mit http. Der Browser zeigt sie hier nicht an, weil dein Dashboard über https läuft.');
        // Twitch erlaubt nur Player und eingebetteten Chat; das gilt auch, wenn der Server Twitch gerade nicht erreicht
        if (/^https?:\/\/((www|dashboard|m)\.)?twitch\.tv(\/(?!embed\/)|$)/i.test(url)) return alsFenster('Diese Seite erlaubt es nicht, in andere Seiten eingebaut zu werden.');
        // kann der Server es nicht prüfen, wird es einfach versucht
        const r = await op('dienste.pruefen', { url }).catch(() => ({}));
        if (r.einbettbar === false) return alsFenster('Diese Seite erlaubt es nicht, in andere Seiten eingebaut zu werden.');
        rahmen(box, url, k.opt.titel || 'Eigene Webseite', 'allow-scripts allow-same-origin allow-forms allow-popups allow-popups-to-escape-sandbox');
      },
    };
  }
  function notizen(box, k) {
    box.classList.add('db-randlos');
    box.innerHTML = '<textarea class="db-notizen" placeholder="Ablauf, Ideen, Namen …" aria-label="Notizen"></textarea>';
    const t = box.firstElementChild;
    t.value = k.opt.text || '';
    t.oninput = () => {
      k.opt.text = t.value;
      const l = lebend.get(k.id);
      if (l) l.schluessel = schluessel(k);
      speichern(1000);
    };
    return {};
  }

  // b, h = Größe beim Hinzufügen in Spalten und Zeilen, felder = Einstellungen im Dialog
  const listeAus = l => async () => l.map(x => Array.isArray(x) ? x : [x.id, x.name]);
  const KACHELN = {
    info: { symbol: '✏️', name: 'Stream-Infos', text: 'Titel, Kategorie und Tags ändern', b: 4, h: 7, bau: streamInfo },
    chat: { symbol: '💬', name: 'Chat', text: 'Twitch, YouTube und Kick zusammen, mit Löschen und Timeout', b: 4, h: 12, bau: chat },
    aktivitaeten: { symbol: '🔔', name: 'Aktivitäten', text: 'Follows, Subs, Bits, Spenden, Raids', b: 4, h: 8, bau: aktivitaeten,
      felder: [{ name: 'arten', typ: 'wahl', label: 'Zeige (nichts angehakt = alles)', liste: () => listeAus(ladeAktivitaeten.ARTEN)() }] },
    zahlen: { symbol: '📊', name: 'Zahlen', text: 'Zuschauer, Laufzeit, neue Follower …', b: 4, h: 4, bau: zahlen,
      felder: [{ name: 'werte', typ: 'wahl', label: 'Welche Zahlen?', liste: listeAus(ZAHLEN), vorgabe: ZAHLEN_VORGABE }] },
    schnell: { symbol: '⚡', name: 'Schnellaktionen', text: 'Clip, Marker, Raid, Shoutout, Chat-Modi', b: 4, h: 4, bau: schnell,
      felder: [{ name: 'knoepfe', typ: 'wahl', label: 'Welche Knöpfe?', liste: listeAus(SCHNELL), vorgabe: SCHNELL_VORGABE }] },
    werbung: { symbol: '📺', name: 'Werbung', text: 'Nächste geplante Werbung sehen und selbst welche starten', b: 4, h: 4, bau: werbung },
    umfrage: { symbol: '🗳️', name: 'Umfrage', text: 'Starten, Stimmen sehen, beenden', b: 4, h: 7, bau: abstimmung('umfrage') },
    vorhersage: { symbol: '🔮', name: 'Vorhersage', text: 'Starten, Einsätze sehen, auflösen', b: 4, h: 7, bau: abstimmung('vorhersage') },
    obs: { symbol: '🎥', name: 'OBS', text: 'Szenen, Ton, Stream und Aufnahme', b: 4, h: 7, bau: obs },
    actions: { symbol: '▶️', name: 'Actions', text: 'Deine Actions als Knöpfe', b: 4, h: 4, bau: actionTasten,
      felder: [{ name: 'actions', typ: 'wahl', label: 'Welche Actions?', liste: async () => (await api('GET', 'actions')).map(a => [a.id, a.group ? `${a.name} (${a.group})` : a.name]) }] },
    soundboard: { symbol: '🔊', name: 'Soundboard', text: 'Sounds und GIFs abspielen', b: 4, h: 5, bau: soundboard,
      felder: [{ name: 'eintraege', typ: 'wahl', label: 'Zeige (nichts angehakt = alles)', liste: async () => (await sbdLaden()).eintraege.map(e => [e.id, e.name]) }] },
    giveaway: { symbol: '🎁', name: 'Giveaway', text: 'Giveaway-Tool starten, auslosen, Gewinner sehen', b: 4, h: 8, bau: fsGiveaway },
    musik: { symbol: '🎵', name: 'Musik', text: 'Jellyfin Stream Music: Lied, Pause, weiter, Lautstärke, Wünsche', b: 4, h: 6, bau: fsMusik },
    sammlung: { symbol: '🃏', name: 'Chat-Collection', text: 'Items ziehen lassen, letzte Ziehungen sehen', b: 4, h: 7, bau: fsSammlung },
    subathon: { symbol: '⏱️', name: 'Subathon-Timer', text: 'Start, Pause, Zeit dazu, Happy Hour', b: 4, h: 8, bau: fsSubathon },
    player: { symbol: '👀', name: 'Stream-Vorschau', text: 'Dein Stream im Twitch-Player', b: 6, h: 8, bau: twitchRahmen('player'), rahmen: true },
    twitchchat: { symbol: '🟣', name: 'Twitch-Chat (Original)', text: 'Der Chat von Twitch mit allen Emotes', b: 4, h: 12, bau: twitchRahmen('chat'), rahmen: true },
    twitch: { symbol: '🪟', name: 'Twitch Creator Dashboard', text: 'Die Original-Seiten von Twitch als Fenster öffnen', b: 4, h: 5, bau: twitchFenster,
      felder: [{ name: 'seiten', typ: 'wahl', label: 'Zeige (nichts angehakt = alles)', liste: listeAus(TWITCH_SEITEN) }] },
    webseite: { symbol: '🌐', name: 'Eigene Webseite', text: 'Eine beliebige Seite einbauen', b: 6, h: 8, bau: webseite, rahmen: true,
      felder: [{ name: 'url', typ: 'url', label: 'Adresse der Seite' }] },
    notizen: { symbol: '📝', name: 'Notizen', text: 'Merkzettel für den Stream', b: 4, h: 5, bau: notizen },
  };

  const vorgabe = () => [{ id: kurz(), name: 'Live', kacheln: [
    ['chat', 0, 0, 4, 15], ['info', 4, 0, 4, 7], ['obs', 4, 7, 4, 8], ['zahlen', 8, 0, 4, 4], ['schnell', 8, 4, 4, 4], ['aktivitaeten', 8, 8, 4, 7], ['twitch', 0, 15, 12, 4],
  ].map(([typ, x, y, b, h]) => ({ id: kurz(), typ, x, y, b, h, opt: {} })) }];

  // ---------- Anordnung ----------
  const ueberlappt = (a, b) => a.x < b.x + b.b && b.x < a.x + a.b && a.y < b.y + b.h && b.y < a.y + a.h;
  // Alles rückt nach oben auf. `fest` (gerade gezogen) hat bei gleicher Höhe Vorrang.
  function ordnen(kacheln, fest) {
    const fertig = [];
    for (const k of [...kacheln].sort((a, b) => a.y - b.y || (b === fest) - (a === fest) || a.x - b.x)) {
      const frei = y => !fertig.some(f => ueberlappt({ ...k, y }, f));
      while (k.y > 0 && frei(k.y - 1)) k.y--;
      while (!frei(k.y)) k.y++;
      fertig.push(k);
    }
  }
  const begrenzen = k => {
    k.b = Math.min(SPALTEN, Math.max(2, k.b)); k.h = Math.max(2, Math.min(60, k.h));
    k.x = Math.min(SPALTEN - k.b, Math.max(0, k.x)); k.y = Math.max(0, k.y);
  };
  function platzieren() {
    [...aktuelle().kacheln].sort((a, b) => a.y - b.y || a.x - b.x).forEach((k, i) => {
      const s = lebend.get(k.id).el.style;
      s.gridColumn = `${k.x + 1} / span ${k.b}`;
      s.gridRow = `${k.y + 1} / span ${k.h}`;
      s.height = SCHMAL.matches ? k.h * (ZEILE + LUECKE) - LUECKE + 'px' : '';
      s.order = i;
    });
  }
  SCHMAL.addEventListener('change', () => { if (seiten && lebend.size) platzieren(); });

  function ziehen(ev, l, groesse) {
    if (!bearbeiten || SCHMAL.matches || ev.button || ev.target.closest('button')) return;
    ev.preventDefault();
    const raster = $('#db-raster'), k = l.k, alle = aktuelle().kacheln;
    const anfang = new Map(alle.map(x => [x.id, { x: x.x, y: x.y, b: x.b, h: x.h }])), a = anfang.get(k.id);
    const sb = (raster.clientWidth + LUECKE) / SPALTEN, sh = ZEILE + LUECKE;
    const x0 = ev.clientX, y0 = ev.clientY + scrollY, griff = ev.currentTarget;
    griff.setPointerCapture(ev.pointerId);
    l.el.classList.add('zieht');
    griff.onpointermove = e => {
      if (e.clientY > innerHeight - 40) scrollBy(0, 12); else if (e.clientY < 40) scrollBy(0, -12);
      const dx = Math.round((e.clientX - x0) / sb), dy = Math.round((e.clientY + scrollY - y0) / sh);
      alle.forEach(x => Object.assign(x, anfang.get(x.id)));
      if (groesse) { k.b = Math.min(a.b + dx, SPALTEN - k.x); k.h = a.h + dy; } else { k.x = a.x + dx; k.y = a.y + dy; }
      begrenzen(k); ordnen(alle, k); platzieren();
    };
    griff.onpointerup = griff.onpointercancel = () => {
      griff.onpointermove = griff.onpointerup = griff.onpointercancel = null;
      l.el.classList.remove('zieht');
      speichern();
    };
  }
  function tasten(e, l) {
    const r = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key];
    if (!bearbeiten || !r || e.target !== e.currentTarget) return;
    e.preventDefault();
    const k = l.k, alle = aktuelle().kacheln;
    if (e.shiftKey) { k.b = Math.min(k.b + r[0], SPALTEN - k.x); k.h += r[1]; }
    else if (r[1] > 0) {
      // nach unten: hinter die nächste Kachel, die im Weg ist
      const unter = alle.filter(x => x !== k && x.y >= k.y + k.h && x.x < k.x + k.b && k.x < x.x + x.b).sort((a, b) => a.y - b.y)[0];
      if (unter) k.y = unter.y + 1;
    } else if (r[1] < 0) {
      const ueber = alle.filter(x => x !== k && x.y < k.y && x.x < k.x + k.b && k.x < x.x + x.b).sort((a, b) => b.y - a.y)[0];
      if (ueber) k.y = ueber.y;
    } else k.x += r[0];
    begrenzen(k); ordnen(alle, k); platzieren(); speichern();
  }

  // ---------- Kacheln auf die Seite bringen ----------
  const schluessel = k => k.typ + JSON.stringify(k.opt);
  async function aktualisieren(l) {
    if (!l.neu || l.laeuft) { l.nochmal = !!l.laeuft; return; }
    l.laeuft = true;
    l.zuletzt = Date.now();
    const f = l.el.querySelector('.db-fehler');
    try { await l.neu(); f.textContent = ''; } catch (e) { f.textContent = e.message; }
    l.laeuft = false;
    if (l.nochmal) { l.nochmal = false; aktualisieren(l); }
  }
  function kachelBauen(k) {
    const def = KACHELN[k.typ], el = document.createElement('section');
    el.className = 'db-kachel';
    el.innerHTML = `<div class="db-kopf"><h2>${esc(k.opt.titel || def.name)}</h2><span class="db-werkzeug"><button class="klein" data-k="einst" title="Kachel einstellen" aria-label="Kachel einstellen">⚙</button><button class="klein gefahr" data-k="weg" title="Kachel entfernen" aria-label="Kachel entfernen">✕</button></span></div>
      <p class="db-fehler" role="status"></p><div class="db-inhalt" data-kachel="${esc(k.id)}"></div><div class="db-griff" aria-hidden="true"></div>`;
    const l = { el, k, schluessel: schluessel(k), zuletzt: 0 };
    const kopf = el.querySelector('.db-kopf'), griff = el.querySelector('.db-griff');
    kopf.onpointerdown = e => ziehen(e, l, false);
    kopf.onkeydown = e => tasten(e, l);
    griff.onpointerdown = e => ziehen(e, l, true);
    el.querySelector('[data-k=einst]').onclick = versuch(() => einstellen(k));
    el.querySelector('[data-k=weg]').onclick = () => {
      aktuelle().kacheln = aktuelle().kacheln.filter(x => x !== k);
      ordnen(aktuelle().kacheln); zeichnen(); speichern();
    };
    lebend.set(k.id, l);
    $('#db-raster').append(el);
    Object.assign(l, def.bau(el.querySelector('.db-inhalt'), k));
    aktualisieren(l);
  }
  function kachelWeg(id) { lebend.get(id).el.remove(); lebend.delete(id); }

  // Gleicht die Seite mit den Daten ab. Unveränderte Kacheln bleiben stehen, damit Videos nicht neu laden.
  function zeichnen() {
    const s = aktuelle();
    seite = s.id;
    // Kacheln, die diese Fassung nicht kennt, fallen weg
    s.kacheln = s.kacheln.filter(k => KACHELN[k.typ]);
    for (const [id, l] of [...lebend]) {
      const k = s.kacheln.find(x => x.id === id);
      if (!k || schluessel(k) !== l.schluessel) kachelWeg(id); else l.k = k;
    }
    for (const k of s.kacheln) if (!lebend.has(k.id)) kachelBauen(k);
    platzieren();
    const raster = $('#db-raster');
    raster.classList.toggle('bearbeiten', bearbeiten);
    raster.querySelectorAll('.db-kopf').forEach(x => { if (bearbeiten) x.tabIndex = 0; else x.removeAttribute('tabindex'); });
    raster.classList.toggle('leer', !s.kacheln.length);
    $('#db-tipp').hidden = !bearbeiten || SCHMAL.matches;
    leiste();
  }

  function leiste() {
    const voll = document.body.classList.contains('db-voll');
    $('#db-seiten').innerHTML = seiten.length > 1 || bearbeiten
      ? seiten.map(s => `<button data-seite="${esc(s.id)}" aria-pressed="${s.id === seite}">${esc(s.name)}</button>`).join('')
        + (bearbeiten ? '<button data-tun="seiteNeu">+ Seite</button><button data-tun="seiteName">Seite umbenennen</button>' + (seiten.length > 1 ? '<button data-tun="seiteWeg" class="gefahr">Seite löschen</button>' : '') : '') : '';
    $('#db-knoepfe').innerHTML = bearbeiten
      ? '<button data-tun="kachelNeu" class="primaer">+ Kachel</button><button data-tun="zurueck">Änderungen zurücknehmen</button><button data-tun="fertig">Fertig</button>'
      : `<button data-tun="anpassen">Anpassen</button><button data-tun="fenster" title="Zum Beispiel für den zweiten Bildschirm">Eigenes Fenster</button><button data-tun="voll">${voll ? 'Menü zeigen' : 'Menü ausblenden'}</button>`;
    document.querySelectorAll('.db-leiste [data-seite]').forEach(b => b.onclick = () => { location.hash = adresseFuer(b.dataset.seite); });
    document.querySelectorAll('.db-leiste [data-tun]').forEach(b => b.onclick = versuch(TUN[b.dataset.tun]));
  }

  const adresseFuer = (id, voll = document.body.classList.contains('db-voll')) => `dashboard/${id}${voll ? '/voll' : ''}`;
  const TUN = {
    anpassen() { bearbeiten = true; vorher = JSON.stringify(seiten); zeichnen(); },
    fertig() { bearbeiten = false; vorher = null; zeichnen(); },
    zurueck() { seiten = JSON.parse(vorher); zeichnen(); speichern(); },
    kachelNeu,
    voll() { location.hash = adresseFuer(seite, !document.body.classList.contains('db-voll')); },
    fenster() { window.open(location.pathname + '#' + adresseFuer(seite, true), 'dashboard-' + seite, 'popup,width=1280,height=800'); },
    async seiteNeu() {
      const n = await fragen('Neue Seite', 'Name');
      if (!n) return;
      const s = { id: kurz(), name: n, kacheln: [] };
      seiten.push(s); speichern();
      location.hash = adresseFuer(s.id);
    },
    async seiteName() {
      const r = await formDialog('Seite umbenennen', [{ name: 'name', label: 'Name' }], { name: aktuelle().name });
      if (r && r.name.trim()) { aktuelle().name = r.name.trim(); leiste(); speichern(); }
    },
    seiteWeg() {
      if (!confirm(`Seite „${aktuelle().name}“ mit allen Kacheln löschen?`)) return;
      seiten = seiten.filter(s => s.id !== seite); speichern();
      location.hash = adresseFuer(seiten[0].id);
    },
  };

  // ---------- Dialoge ----------
  function kachelNeu() {
    const d = $('#dialog'), f = $('#dialog-form');
    f.innerHTML = `<h2>Kachel hinzufügen</h2><div class="db-auswahl">${Object.entries(KACHELN).map(([typ, x]) => `<button value="${typ}"><span aria-hidden="true">${x.symbol}</span><b>${x.name}</b><small>${x.text}</small></button>`).join('')}</div>
      <div class="knoepfe" style="margin-top:12px"><button value="">Abbrechen</button></div>`;
    d.returnValue = '';
    d.onclose = versuch(async () => {
      const def = KACHELN[d.returnValue];
      if (!def) return;
      const alle = aktuelle().kacheln;
      const k = { id: kurz(), typ: d.returnValue, x: 0, y: 0, b: def.b, h: def.h, opt: {} };
      // erster freier Platz von oben, zur Not ganz unten
      suche: for (k.y = 0; ; k.y++) for (k.x = 0; k.x <= SPALTEN - k.b; k.x++) if (!alle.some(x => ueberlappt(k, x))) break suche;
      alle.push(k);
      ordnen(alle); zeichnen(); speichern();
      lebend.get(k.id).el.scrollIntoView({ block: 'nearest' });
      if (['actions', 'webseite'].includes(k.typ)) await einstellen(k);
    });
    d.showModal();
  }

  async function einstellen(k) {
    const def = KACHELN[k.typ], felder = def.felder || [];
    const listen = await Promise.all(felder.map(x => x.liste ? x.liste() : null));
    const d = $('#dialog'), f = $('#dialog-form');
    f.innerHTML = `<h2>${def.name}</h2><div class="formular"><label>Eigener Titel <input name="titel" value="${esc(k.opt.titel || '')}" placeholder="${esc(def.name)}" autocomplete="off"></label>${felder.map((x, i) => {
      if (x.typ !== 'wahl') return `<label>${x.label} <input name="${x.name}" type="url" value="${esc(k.opt[x.name] || '')}" placeholder="https://…"></label>`;
      const an = (k.opt[x.name] || []).length ? k.opt[x.name] : x.vorgabe || [];
      return `<fieldset class="db-wahl" data-feld="${x.name}"><legend>${x.label}</legend>${listen[i].map(([id, name]) => `<label><input type="checkbox" value="${esc(id)}" ${an.includes(id) ? 'checked' : ''}> ${esc(name)}</label>`).join('') || '<p class="hinweis">Noch nichts angelegt.</p>'}</fieldset>`;
    }).join('')}</div><div class="knoepfe" style="margin-top:12px"><button value="ok" class="primaer">Speichern</button><button value="" formnovalidate>Abbrechen</button></div>`;
    d.returnValue = '';
    d.onclose = () => {
      if (d.returnValue !== 'ok') return;
      k.opt.titel = f.elements.titel.value.trim();
      for (const x of felder) k.opt[x.name] = x.typ === 'wahl' ? [...f.querySelectorAll(`[data-feld="${x.name}"] :checked`)].map(c => c.value) : f.elements[x.name].value.trim();
      zeichnen(); speichern();
    };
    d.showModal();
  }

  // ---------- Speichern und Nachladen ----------
  let offen = null, sendet = false;
  function speichern(warten = 400) { clearTimeout(offen); offen = setTimeout(senden, warten); }
  async function senden() {
    // eins nach dem anderen, sonst passt der Stand nicht
    if (sendet) return speichern();
    clearTimeout(offen);
    offen = null; sendet = true;
    try { stand = (await op('dashboard.setzen', { seiten, stand })).stand; }
    catch (e) { toast(e.message, true); if (!offen) await holen().catch(() => {}); }
    sendet = false;
  }
  window.addEventListener('pagehide', () => {
    if (offen) fetch('api/ops/dashboard.setzen', { method: 'POST', keepalive: true, headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ seiten, stand }) });
  });
  // Änderungen aus anderen Fenstern übernehmen, aber nicht beim Umbauen oder Schreiben
  async function holen() {
    const d = await op('dashboard.get');
    if (seiten && d.stand === stand) return;
    if (offen) return;
    stand = d.stand;
    seiten = d.seiten || vorgabe();
    if (imTab()) zeichnen();
  }
  const beschaeftigt = () => bearbeiten || offen || sendet || $('#db-raster').contains(document.activeElement) && /^(INPUT|TEXTAREA|SELECT)$/.test(document.activeElement.tagName);

  let sekunden = 0;
  setInterval(() => {
    if (!seiten || !sichtbar()) return;
    for (const l of lebend.values()) {
      if (l.sekunde) l.sekunde();
      if (l.takt && Date.now() - l.zuletzt >= l.takt * 1000) aktualisieren(l);
    }
    if (++sekunden % 20 === 0 && !beschaeftigt()) holen().catch(() => {});
  }, 1000);
  document.addEventListener('ereignis', ev => {
    if (!sichtbar()) return;
    for (const l of lebend.values()) {
      if (!l.ereignis || l.warten || !l.ereignis.test(ev.detail.event) || l.passt && !l.passt(ev.detail)) continue;
      // kurz sammeln, damit ein schneller Chat nicht für jede Nachricht anfragt
      l.warten = setTimeout(() => { l.warten = null; aktualisieren(l); }, 250);
    }
  });
  document.addEventListener('visibilitychange', () => { if (seiten && sichtbar()) lebend.forEach(l => { if (l.takt) aktualisieren(l); }); });

  // Adresse: #dashboard/<Seite>/voll (voll = ohne Menü)
  function ausAdresse() {
    const [tab, id, voll] = adresse();
    document.body.classList.toggle('db-voll', tab === 'dashboard' && voll === 'voll');
    if (tab === 'dashboard' && seiten && seiten.some(s => s.id === id)) seite = id;
  }
  window.addEventListener('hashchange', () => { const vor = seite; ausAdresse(); if (seiten && imTab()) { if (vor !== seite) zeichnen(); else leiste(); } });
  document.addEventListener('keydown', e => { if (e.key === 'Escape' && document.body.classList.contains('db-voll') && !$('#dialog').open) TUN.voll(); });

  // Beim Verlassen des Tabs Videos und fremde Seiten anhalten ($ gibt es hier noch nicht, app.js kommt später)
  new MutationObserver(() => {
    if (imTab()) return;
    for (const [id, l] of [...lebend]) if (KACHELN[l.k.typ].rahmen) kachelWeg(id);
  }).observe(document.getElementById('dashboard'), { attributes: true, attributeFilter: ['class'] });

  return async () => {
    if (!beschaeftigt()) await holen();
    ausAdresse();
    zeichnen();
    lebend.forEach(aktualisieren);
  };
})();
