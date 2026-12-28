// Tab „Befehle“ → „Für das Twitch-Panel“: holt alle Chatbefehle, die gerade etwas auslösen
// (src/befehlsliste.rs), und baut daraus einen Text zum Einfügen und ein Bild für den Link
// zur öffentlichen Seite. Twitch hat keine Schnittstelle, um Panels von außen zu ändern.
'use strict';

const ladeBefehlePanel = (() => {
  // Auswahl und eigene Beschreibungen, gespeichert als Variable auf dem Server: {an: {id: bool}, text: {id: '…'}, kurz}
  const SPEICHER = '__befehlePanel';
  const GRUPPEN = [['everyone', 'Für alle'], ['subscriber', 'Für Abonnenten'], ['vip', 'Für VIPs'], ['moderator', 'Für Moderatoren'], ['broadcaster', 'Nur für den Kanal']];
  const FUER_ZUSCHAUER = ['everyone', 'subscriber', 'vip'];

  let liste = [], merk = { an: {}, text: {}, kurz: false };
  let zeit = null;

  const gewaehlt = b => merk.an[b.id] ?? FUER_ZUSCHAUER.includes(b.recht);
  // Zeichen, die in Markdown etwas bedeuten; eigene Beschreibungen bleiben, damit dort Links gehen
  const roh = s => String(s).replace(/([\\`*_[\]<>~])/g, '\\$1');

  function text() {
    const zeilen = [], gruppen = GRUPPEN.map(([recht, name]) => [name, liste.filter(b => b.recht === recht && gewaehlt(b))]).filter(([, l]) => l.length);
    for (const [name, l] of gruppen) {
      if (zeilen.length) zeilen.push('');
      if (gruppen.length > 1) zeilen.push(`**${name}**`, '');
      if (merk.kurz) { zeilen.push(l.map(b => roh(b.namen[0])).join(' · ')); continue; }
      for (const b of l) {
        const t = merk.text[b.id] || roh(b.text);
        zeilen.push(`- **${b.namen.map(roh).join(', ')}**${t ? ': ' + t : ''}`);
      }
    }
    return zeilen.join('\n');
  }
  // Panel-Bild ohne einzelne Befehle, damit es nie neu hochgeladen werden muss. Twitch zeigt Panels
  // 320 Pixel breit; breitere Bilder rechnet es herunter, dann wird die Schrift unscharf.
  function bild() {
    const familie = getComputedStyle(document.body).fontFamily;
    const c = document.createElement('canvas');
    c.width = 320; c.height = 100;
    const g = c.getContext('2d');
    g.fillStyle = '#0d0f17'; g.fillRect(0, 0, 320, 100);
    g.fillStyle = '#00e5ff'; g.fillRect(0, 0, 320, 3); g.fillRect(0, 97, 320, 3);
    // Sprechblase mit Ausrufezeichen
    g.beginPath(); g.roundRect(20, 22, 54, 44, 10); g.fill();
    g.beginPath(); g.moveTo(32, 64); g.lineTo(32, 80); g.lineTo(50, 64); g.fill();
    g.textBaseline = 'middle'; g.textAlign = 'center';
    g.fillStyle = '#0d0f17'; g.font = `800 34px ${familie}`; g.fillText('!', 47, 45);
    g.textAlign = 'left';
    g.fillStyle = '#e6e8ef'; g.font = `700 27px ${familie}`; g.fillText('Chatbefehle', 90, 39, 214);
    g.fillStyle = '#ff6be3'; g.font = `600 15px ${familie}`; g.fillText('Hier klicken für alle Befehle', 90, 67, 214);
    return c.toDataURL('image/png');
  }

  function vorschau() {
    const t = text();
    $('#bp-text').value = t;
    $('#bp-laenge').textContent = `${[...t].length} Zeichen`;
    $('#bp-kopieren').disabled = !t;
  }
  async function speichern() {
    clearTimeout(zeit); zeit = null;
    await api('PUT', 'globals/' + SPEICHER, { value: merk, persisted: true });
  }
  function merken() {
    vorschau();
    clearTimeout(zeit);
    zeit = setTimeout(versuch(speichern), 500);
  }

  // Öffentliche Seite mit derselben Liste, erreichbar über die Adresse aus dem Tab Dienste
  function seiteZeigen(s) {
    const url = s.an && netz.adresse ? netz.adresse + s.pfad : '';
    $('#bp-seite-an').checked = s.an;
    $('#bp-seite-an').onchange = versuch(async e => {
      const an = e.target.checked;
      try { s = await api('PUT', 'befehlsseite', { an }); } finally { seiteZeigen(s); }
      toast(an ? 'Befehlsseite eingeschaltet' : 'Befehlsseite ausgeschaltet');
    });
    $('#bp-seite-stand').innerHTML = !s.an ? 'Ausgeschaltet, niemand außer dir kann die Seite sehen.'
      : url ? `Öffentlich unter <a href="${esc(url)}" target="_blank" rel="noopener">${esc(url)}</a>`
        : 'Eingeschaltet, aber noch nicht erreichbar: Schalte unter <a href="#dienste">Dienste</a> die „Adresse für Kick und Ko-fi“ ein (Tailscale).';
    $('#bp-seite-kopieren').hidden = !url;
    $('#bp-seite-kopieren').onclick = versuch(async () => { await kopieren(url); toast('Adresse kopiert, bei Twitch im Panel als Link eintragen'); });
  }

  function zeichnen() {
    // dieselben Bereiche wie auf der öffentlichen Seite
    $('#bp-liste').innerHTML = [...new Set(liste.map(b => b.bereich))].map(name => {
      const l = liste.filter(b => b.bereich === name);
      return `<tr class="bp-gruppe"><th colspan="3">${esc(name)}</th></tr>` + l.map(b => `<tr>
        <td><input type="checkbox" id="bp-an-${esc(b.id)}" data-bp-an="${esc(b.id)}" ${gewaehlt(b) ? 'checked' : ''}></td>
        <td><label for="bp-an-${esc(b.id)}"><b>${esc(b.namen.join(', '))}</b><br><small class="hinweis">${esc([b.quelle, b.recht === 'everyone' ? '' : GRUPPEN.find(([r]) => r === b.recht)[1]].filter(Boolean).join(' · '))}</small></label></td>
        <td><input data-bp-text="${esc(b.id)}" value="${esc(merk.text[b.id] || '')}" placeholder="${esc(b.text || 'Beschreibung')}" aria-label="Beschreibung für ${esc(b.namen[0])}"></td></tr>`).join('');
    }).join('') || '<tr><td colspan="3" class="hinweis">Gerade ist kein Chatbefehl eingeschaltet.</td></tr>';
    $('#bp-liste').querySelectorAll('[data-bp-an]').forEach(c => c.onchange = () => { merk.an[c.dataset.bpAn] = c.checked; merken(); });
    $('#bp-liste').querySelectorAll('[data-bp-text]').forEach(i => i.oninput = () => {
      const t = i.value.trim();
      if (t) merk.text[i.dataset.bpText] = t; else delete merk.text[i.dataset.bpText];
      merken();
    });
    $('#bp-kurz').checked = merk.kurz;
    $('#bp-kurz').onchange = e => { merk.kurz = e.target.checked; merken(); };
    $('#bp-bild').src = $('#bp-bild-laden').href = bild();
    $('#bp-kopieren').onclick = versuch(async () => { await kopieren(text()); toast('Kopiert, jetzt bei Twitch einfügen'); });
    const kanal = ((status.modules.twitch || {}).broadcaster || {}).login;
    $('#bp-twitch').href = 'https://www.twitch.tv/' + (kanal ? encodeURIComponent(kanal) + '/about' : '');
    vorschau();
  }

  return async () => {
    if (zeit) await speichern();   // letzte Änderung nicht mit dem alten Stand überschreiben
    const [l, g] = await Promise.all([api('GET', 'befehlsliste'), api('GET', 'globals?persisted=true'), ladeNetz()]);
    const m = g[SPEICHER] || {};
    liste = l;
    merk = { an: { ...m.an }, text: { ...m.text }, kurz: m.kurz === true };
    await document.fonts.ready;
    zeichnen();
    seiteZeigen(await api('GET', 'befehlsseite'));
  };
})();
