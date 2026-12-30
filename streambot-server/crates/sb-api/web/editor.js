// Grafischer Action-Editor: Trigger und Sub-Actions als Karten mit Formularen.
// Nutzt Hilfsfunktionen aus app.js ($, esc, api, versuch, toast, status, actions).
'use strict';

// Schritt „Overlay-Aktion“ (Funktion module.aktion): Overlay, Aktion und Wert aus Listen wählen.
// Der Action-Editor und der Tab Kanalpunkte nutzen dieselben Felder. `p` sind die Parameter
// {modul, aktion, wert?, user?}.
const OverlayAktion = (() => {
  const OP = 'module.aktion';
  let module = [];
  const laden = async () => { module = await op('module.liste', { werte: true }); };
  const finde = p => {
    const m = module.find(x => x.id === p.modul);
    return [m, m && m.aktionen.find(x => x.id === p.aktion)];
  };
  const setze = (p, k, v) => { if (v) p[k] = v; else delete p[k]; };
  // Vorgaben der gewählten Aktion eintragen
  function vorgaben(p) {
    const a = finde(p)[1];
    if (!a) return p;
    setze(p, 'wert', a.werte ? (a.werte[0] || [''])[0] : a.vorgabe);
    setze(p, 'user', a.nutzer);
    return p;
  }
  const neu = () => vorgaben({ modul: 'alerts', aktion: 'follow', user: '%user%' });

  // z. B. „Soundboard: Eintrag abspielen (Tröte)“
  function text(p) {
    const [m, a] = finde(p);
    if (!a) return `${p.modul || ''}: ${p.aktion || ''}`;
    const w = p.wert === undefined ? '' : String(p.wert);
    const name = ((a.werte || []).find(x => x[0] === w) || [w, w])[1];
    return `${m.anzeige}: ${a.anzeige}${name ? ` (${name})` : ''}`;
  }

  function felder(p) {
    const [m, a] = finde(p);
    const opt = (wert, name, jetzt) => `<option value="${esc(wert)}" ${wert === jetzt ? 'selected' : ''}>${esc(name)}</option>`;
    const w = p.wert === undefined ? '' : String(p.wert);
    let feld = '';
    if (a && a.werte) {
      const da = a.werte.some(x => x[0] === w);
      feld = `<label>Auswahl<select data-oa="wert">${da ? '' : opt(w, w || '– bitte wählen –', w)}${a.werte.map(x => opt(x[0], x[1], w)).join('')}</select></label>
        ${a.werte.length ? '' : '<p class="hinweis ae-breit">Hier gibt es noch nichts zur Auswahl. Lege zuerst im passenden Overlay etwas an.</p>'}`;
    } else if (a && a.wert) feld = `<label>${esc(a.hinweis)}<input data-oa="wert" value="${esc(w)}"></label>`;
    return `<label>Overlay<select data-oa="modul">${m ? '' : opt(p.modul || '', p.modul || '– bitte wählen –', p.modul || '')}
        ${module.map(x => opt(x.id, x.anzeige + (x.installiert ? '' : ' (nicht installiert)'), p.modul)).join('')}</select></label>
      <label>Aktion<select data-oa="aktion">${a ? '' : opt(p.aktion || '', p.aktion || '– bitte wählen –', p.aktion || '')}
        ${(m ? m.aktionen : []).map(x => opt(x.id, x.anzeige, p.aktion)).join('')}</select></label>
      ${feld}
      ${a && a.nutzer ? `<label>Name im Overlay (leer = Beispiel)<input data-oa="user" value="${esc(p.user ?? '')}"></label>` : ''}
      ${m && !m.installiert ? '<p class="hinweis ae-breit">Dieses Overlay ist noch nicht installiert. Das geht im Tab <b>Overlays</b>.</p>' : ''}`;
  }

  // `zeichnen` baut die Felder neu auf, wenn ein anderes Overlay oder eine andere Aktion gewählt ist
  function binde(el, p, zeichnen) {
    el.querySelectorAll('[data-oa]').forEach(f => f.oninput = () => {
      const k = f.dataset.oa;
      setze(p, k, f.value);
      if (k !== 'modul' && k !== 'aktion') return;
      const m = finde(p)[0];
      if (k === 'modul' && m) p.aktion = m.aktionen[0].id;
      vorgaben(p);
      zeichnen();
    });
  }

  return { OP, laden, neu, text, felder, binde };
})();

const ActionEditor = (() => {
  // ---------- Beschreibung der Sub-Action-Typen ----------
  const VERGLEICHE = [
    ['equals', 'ist gleich'], ['notEquals', 'ist nicht gleich'], ['contains', 'enthält'], ['notContains', 'enthält nicht'],
    ['startsWith', 'beginnt mit'], ['endsWith', 'endet mit'], ['greaterThan', 'größer als'], ['greaterOrEqual', 'größer oder gleich'],
    ['lessThan', 'kleiner als'], ['lessOrEqual', 'kleiner oder gleich'], ['isEmpty', 'ist leer'], ['isNotEmpty', 'ist nicht leer'], ['regex', 'passt auf Regex'],
    ['exists', 'Argument gibt es (Name ohne %)'], ['notExists', 'Argument gibt es nicht (Name ohne %)'],
  ];
  // Feld: [name, Beschriftung, Art, Standard]; Art: text | zahl | bool | lang | code | vergleich | action | sound
  const TYPEN = {
    delay: { titel: 'Warten', gruppe: 'Allgemein', felder: [['ms', 'Millisekunden', 'zahl', 1000]] },
    comment: { titel: 'Kommentar', gruppe: 'Allgemein', felder: [['text', 'Notiz', 'text', '']] },
    log: { titel: 'Ins Log schreiben', gruppe: 'Allgemein', felder: [['message', 'Text', 'text', '%user% hat etwas gemacht']] },
    runAction: { titel: 'Andere Action starten', gruppe: 'Allgemein', felder: [['action', 'Action', 'action', ''], ['wait', 'warten, bis sie fertig ist', 'bool', false]] },
    playSound: { titel: 'Sound abspielen', gruppe: 'Allgemein', felder: [['file', 'Sound (Datei aus sound-overlay/sounds, Pfad oder URL)', 'sound', ''], ['volume', 'Lautstärke 0–1', 'zahl', 1], ['wait', 'warten, bis der Sound fertig ist', 'bool', false]] },
    broadcastJson: { titel: 'JSON an Overlays senden', gruppe: 'Allgemein', felder: [['json', 'JSON (General.Custom)', 'code', '{"typ":"test","user":"%user%"}']] },
    if: { titel: 'Wenn … dann … sonst', gruppe: 'Logik', felder: [['left', 'Wert', 'text', '%user%'], ['op', 'Vergleich', 'vergleich', 'equals'], ['right', 'mit', 'text', '']], listen: [['then', 'Dann'], ['else', 'Sonst']] },
    while: { titel: 'Schleife (solange …)', gruppe: 'Logik', felder: [['left', 'Wert', 'text', '%zaehler%'], ['op', 'Vergleich', 'vergleich', 'lessThan'], ['right', 'mit', 'text', '5'], ['maxIterations', 'höchstens Durchläufe', 'zahl', 1000]], listen: [['body', 'Wiederholen']] },
    random: { titel: 'Zufällig einer davon', gruppe: 'Logik', felder: [], listen: [['body', 'Einer dieser Schritte wird zufällig ausgeführt']] },
    loopBreak: { titel: 'Schleife verlassen', gruppe: 'Logik', felder: [] },
    break: { titel: 'Action beenden', gruppe: 'Logik', felder: [] },
    setArgument: { titel: 'Argument setzen', gruppe: 'Variablen', felder: [['name', 'Name', 'text', 'text'], ['value', 'Wert', 'text', 'Hallo %user%']] },
    setGlobal: { titel: 'Globale Variable setzen', gruppe: 'Variablen', felder: [['name', 'Name', 'text', 'zaehler'], ['value', 'Wert', 'text', '1'], ['persisted', 'dauerhaft speichern', 'bool', true]] },
    getGlobal: { titel: 'Globale Variable lesen', gruppe: 'Variablen', felder: [['name', 'Name', 'text', 'zaehler'], ['into', 'in Argument', 'text', 'zaehler'], ['default', 'Standard, falls leer', 'text', ''], ['persisted', 'dauerhafte Variable', 'bool', true]] },
    randomNumber: { titel: 'Zufallszahl', gruppe: 'Variablen', felder: [['min', 'von', 'zahl', 1], ['max', 'bis', 'zahl', 6], ['into', 'in Argument', 'text', 'randomNumber']] },
    fetchUrl: { titel: 'URL abrufen', gruppe: 'Daten', felder: [['url', 'Adresse', 'text', 'https://'], ['into', 'in Argument', 'text', 'fetchResult'], ['parseJson', 'Antwort als JSON lesen', 'bool', false]] },
    readFile: { titel: 'Datei lesen', gruppe: 'Daten', felder: [['path', 'Datei (im Dateiordner)', 'text', 'zitate.txt'], ['into', 'in Argument', 'text', 'fileContent'], ['randomLine', 'zufällige Zeile', 'bool', false]] },
    writeFile: { titel: 'Datei schreiben', gruppe: 'Daten', felder: [['path', 'Datei (im Dateiordner)', 'text', 'log.txt'], ['text', 'Text', 'lang', '%user%'], ['append', 'anhängen statt ersetzen', 'bool', true]] },
    script: { titel: 'Skript (JavaScript)', gruppe: 'Skript', felder: [['name', 'Name', 'text', ''], ['code', 'Code', 'code', 'function execute() {\n  CPH.LogInfo("Hallo " + args.user);\n  return true;\n}']] },
    call: { titel: 'Funktion aufrufen', gruppe: 'Funktionen', felder: [] },
  };
  const OP_GRUPPEN = { twitch: 'Twitch', obs: 'OBS', multistream: 'Multistream', sound: 'Sound', points: 'Punkte', quotes: 'Zitate', discord: 'Discord', meldungen: 'Meldungen', groups: 'Nutzergruppen', donations: 'Spenden', files: 'Dateien', overlays: 'Overlays', module: 'Overlays', soundboard: 'Soundboard', roulette: 'Roulette', core: 'Allgemein' };
  const BOOL_PARAMS = new Set(['wait', 'bot', 'visible', 'enabled', 'archive', 'persisted', 'append', 'muted', 'emoteOnly', 'subscriberOnly', 'uniqueChat', 'overwrite']);

  let a = null;          // Action, die bearbeitet wird (Kopie)
  let jsonModus = false;
  let befehle = [], timer = [], sounds = [];

  const neueId = () => uuid();
  const ops = () => (status.ops || []).filter(o => !o.nurOberflaeche && !/^(twitch\.(status|startLogin|logout|testEvent|eventArgs)|obs\.(status|configure)|community\..*|points\.reset|aktivitaeten\..*|dashboard\..*|discord\.testLive(Ende)?|discordBot\..*|chat\.(status|verlauf|einstellen|kickWebhook)|meldungen\.(get|ziele|planen|geplantLoeschen|vorlage.*|verlaufLeeren)|donations\..*|medien\..*|multistream\.(config|setConfig|obsProfil|status)|core\.(history|historyClear|backups|backupNow|backupZiel(Setzen)?|nextcloud(Start|Warten|Trennen)|queues|codeTriggers)|module\.liste|tools\..*)$/.test(o.name));

  // Verständliche Namen: aus der Beschreibung, ein paar von Hand
  const OP_NAMEN = {
    'module.aktion': 'Overlay-Aktion',
    'twitch.timeout': 'Nutzer in Timeout schicken', 'twitch.helix': 'Beliebiger Twitch-Aufruf (für Profis)', 'twitch.chatSettings': 'Chat-Modi ändern',
    'twitch.getUserInfoByLogin': 'Nutzer- und Kanalinfo holen', 'twitch.rewards': 'Kanalpunkte-Belohnungen auflisten',
    'obs.request': 'Beliebige OBS-Anfrage (für Profis)', 'obs.setInputMute': 'Audioquelle stumm schalten', 'obs.setFilterState': 'Filter ein-/ausschalten',
    'obs.getCurrentScene': 'Aktuelle Szene holen', 'core.broadcastJson': 'JSON an Overlays senden', 'core.emit': 'Eigenes Ereignis auslösen',
    'multistream.stop': 'Multistream beenden', 'multistream.restart': 'Multistream neu verbinden', 'sound.play': 'Sound abspielen', 'sound.list': 'Sounds auflisten',
    'points.get': 'Punkte eines Zuschauers holen', 'quotes.format': 'Zitat als Chattext', 'discord.send': 'Discord-Nachricht senden (Webhook)',
    'chat.sendMessage': 'Chatnachricht an alle Plattformen', 'youtube.sendMessage': 'YouTube-Chatnachricht senden', 'kick.sendMessage': 'Kick-Chatnachricht senden',
    'discord.botSend': 'Discord: als Bot schreiben', 'meldungen.senden': 'Meldung an mehrere Ziele senden', 'discord.botEdit': 'Discord: Bot-Nachricht ändern', 'discord.botDelete': 'Discord: Nachricht löschen',
    'discord.addRole': 'Discord: Rolle vergeben', 'discord.removeRole': 'Discord: Rolle wegnehmen', 'discord.react': 'Discord: Reaktion anhängen',
  };
  const opName = name => {
    if (OP_NAMEN[name]) return OP_NAMEN[name];
    const o = (status.ops || []).find(x => x.name === name);
    return o ? o.description.split(/[.{:(]/)[0].trim() || name : name;
  };
  const opGruppe = name => OP_GRUPPEN[name.split('.')[0]] || name.split('.')[0];
  // Deutsche Beschriftung der Parameter
  const PARAM_NAMEN = {
    user: 'Nutzer (Login)', login: 'Kanal (Login)', username: 'Nutzername', message: 'Nachricht', text: 'Text', title: 'Titel', game: 'Spiel',
    duration: 'Dauer (Sek.)', reason: 'Grund', scene: 'Szene', source: 'Quelle', visible: 'sichtbar', enabled: 'eingeschaltet', filter: 'Filter',
    muted: 'stumm', volume: 'Lautstärke (0–1)', file: 'Datei', path: 'Pfad', name: 'Name', value: 'Wert', amount: 'Anzahl', points: 'Punkte',
    color: 'Farbe', bot: 'als Bot-Konto', wait: 'warten bis fertig', ms: 'Millisekunden', action: 'Action', args: 'Argumente', queue: 'Warteschlange',
    cost: 'Kosten', prompt: 'Beschreibung', id: 'ID', rewardId: 'Belohnungs-ID', redemptionId: 'Einlösungs-ID', length: 'Länge (Sek.)',
    choices: 'Antworten', outcomes: 'Ausgänge', outcome: 'Ausgang', description: 'Beschreibung', url: 'Adresse', method: 'Methode', body: 'Inhalt',
    headers: 'Kopfzeilen', group: 'Gruppe', author: 'Von', count: 'Anzahl', limit: 'Höchstens', sort: 'Sortierung', search: 'Suche', content: 'Inhalt',
    webhook: 'Webhook', persisted: 'dauerhaft speichern', append: 'anhängen', json: 'JSON', type: 'Art', data: 'Daten', recipient: 'Empfänger',
    tier: 'Stufe', command: 'Befehl', timer: 'Timer', dir: 'Ordner', from: 'von', to: 'nach', newTitle: 'Neuer Titel', archive: 'archivieren',
    paused: 'pausiert', inputRequired: 'Eingabe nötig', cooldown: 'Abklingzeit (Sek.)', maxPerStream: 'max. pro Stream', maxPerUser: 'max. pro Nutzer',
    skipQueue: 'Warteschlange überspringen', emoteOnly: 'nur Emotes', subscriberOnly: 'nur Abonnenten', uniqueChat: 'keine Wiederholungen',
    slowMode: 'Langsamer Modus (Sek.)', followerMode: 'nur Follower (Min.)', msgId: 'Nachrichten-ID', clear: 'leeren', role: 'Rolle',
    channel: 'Kanal', messageId: 'Nachrichten-ID', replyTo: 'Antwort auf Nachricht (ID)', emoji: 'Emoji',
    ziele: 'Ziele (Liste)', link: 'Link', titel: 'Titel', beschreibung: 'Beschreibung', bild: 'Bild', farbe: 'Farbe',
    requestType: 'Anfrage', requestData: 'Anfragedaten', pointsPerVote: 'Kanalpunkte pro Stimme', image: 'Bild', thumbnail: 'Vorschaubild',
  };
  const paramName = n => PARAM_NAMEN[n] || n;

  // Parameter aus der Beschreibung „… {title, choices?: …, duration? (Sek.)}“
  function opParams(name) {
    const o = (status.ops || []).find(x => x.name === name);
    const m = o && /\{([^{}]*)\}\s*$/.exec(o.description.replace(/(Ergebnis|Result):.*$/, '').trim());
    if (!m) return [];
    const out = [];
    let tiefe = 0, teil = '';
    for (const c of m[1] + ',') {   // Kommas in Klammern nicht trennen
      if ('([{'.includes(c)) tiefe++;
      if (')]}'.includes(c)) tiefe--;
      if (c === ',' && tiefe <= 0) { out.push(teil.trim()); teil = ''; } else teil += c;
    }
    return out.filter(Boolean).map(t => {
      const n = /^([A-Za-z_][A-Za-z0-9_]*)(\?)?(.*)$/.exec(t);
      if (!n) return null;
      const hinweis = n[3].replace(/^[:\s]+/, '').trim();
      const auswahl = /^[A-Za-z0-9|-]+$/.test(hinweis) && hinweis.includes('|') ? hinweis.split('|') : null;
      return { name: n[1], optional: !!n[2], hinweis, auswahl };
    }).filter(Boolean);
  }
  const opBeschreibung = name => ((status.ops || []).find(x => x.name === name) || {}).description || '';

  // ---------- Ereignisse ----------
  function ereignisse() {
    const l = [];
    for (const [quelle, arten] of Object.entries(status.events || {})) for (const k of arten) l.push(quelle + '.' + k);
    for (const x of ['Command.Triggered', 'Timer.Elapsed', 'Custom.CodeTrigger', 'Twitch.*', 'Obs.*']) if (!l.includes(x)) l.push(x);
    return l;
  }
  // Ereignisse mit deutschen Namen, in Bereichen für den Auswahldialog
  const BEREICHE = [
    ['Befehle & Timer', { 'Command.Triggered': 'Chatbefehl (!befehl)', 'Timer.Elapsed': 'Timer abgelaufen' }],
    ['Twitch: Chat', { 'Twitch.ChatMessage': 'Chatnachricht', 'Twitch.FirstWord': 'Erste Nachricht im Stream', 'Twitch.Announcement': 'Ankündigung',
      'Twitch.ChatMessageDeleted': 'Nachricht gelöscht', 'Twitch.ChatCleared': 'Chat geleert', 'Twitch.ChatUserCleared': 'Nachrichten eines Nutzers gelöscht',
      'Twitch.SharedChatSessionBegin': 'Stream Together: Chat verbunden', 'Twitch.SharedChatSessionUpdate': 'Stream Together: Teilnehmer geändert', 'Twitch.SharedChatSessionEnd': 'Stream Together: Chat getrennt' }],
    ['Twitch: Unterstützung', { 'Twitch.Follow': 'Follow', 'Twitch.Sub': 'Sub', 'Twitch.ReSub': 'Resub', 'Twitch.GiftSub': 'Gift-Sub', 'Twitch.GiftBomb': 'Gift-Bomb (mehrere Gift-Subs)',
      'Twitch.Cheer': 'Bits (Cheer)', 'Twitch.Raid': 'Raid', 'Twitch.RewardRedemption': 'Kanalpunkte-Belohnung', 'Twitch.PrimePaidUpgrade': 'Prime → bezahltes Abo',
      'Twitch.GiftPaidUpgrade': 'Geschenktes → bezahltes Abo', 'Twitch.PayItForward': 'Pay it forward', 'Twitch.SubscriptionEnded': 'Abo beendet' }],
    ['Twitch: Stream & Kanal', { 'Twitch.StreamOnline': 'Stream startet', 'Twitch.StreamOffline': 'Stream endet', 'Twitch.StreamUpdate': 'Titel/Kategorie geändert',
      'Twitch.AdRun': 'Werbepause', 'Twitch.ShoutoutCreated': 'Shoutout gegeben', 'Twitch.ShoutoutReceived': 'Shoutout bekommen' }],
    ['Twitch: Umfragen & Vorhersagen', { 'Twitch.PollCreated': 'Umfrage gestartet', 'Twitch.PollUpdated': 'Umfrage: neue Stimmen', 'Twitch.PollCompleted': 'Umfrage beendet',
      'Twitch.PollTerminated': 'Umfrage abgebrochen', 'Twitch.PollArchived': 'Umfrage archiviert', 'Twitch.PredictionCreated': 'Vorhersage gestartet',
      'Twitch.PredictionUpdated': 'Vorhersage: neue Tipps', 'Twitch.PredictionLocked': 'Vorhersage gesperrt', 'Twitch.PredictionCompleted': 'Vorhersage aufgelöst',
      'Twitch.PredictionCanceled': 'Vorhersage abgebrochen' }],
    ['Twitch: Hype Train & Ziele', { 'Twitch.HypeTrainStart': 'Hype Train startet', 'Twitch.HypeTrainUpdate': 'Hype Train: Fortschritt', 'Twitch.HypeTrainLevelUp': 'Hype Train: neue Stufe',
      'Twitch.HypeTrainEnd': 'Hype Train endet', 'Twitch.GoalBegin': 'Ziel gestartet', 'Twitch.GoalProgress': 'Ziel: Fortschritt', 'Twitch.GoalEnd': 'Ziel beendet' }],
    ['Twitch: Moderation', { 'Twitch.UserBanned': 'Nutzer gebannt', 'Twitch.UserTimedOut': 'Nutzer im Timeout', 'Twitch.UserUnbanned': 'Bann aufgehoben',
      'Twitch.ModeratorAdded': 'Moderator ernannt', 'Twitch.ModeratorRemoved': 'Moderator entfernt', 'Twitch.VipAdded': 'VIP vergeben', 'Twitch.VipRemoved': 'VIP entzogen' }],
    ['YouTube', { 'YouTube.Message': 'YouTube: Chatnachricht', 'YouTube.SuperChat': 'YouTube: Super Chat', 'YouTube.SuperSticker': 'YouTube: Super Sticker',
      'YouTube.NewSponsor': 'YouTube: neues Kanalmitglied', 'YouTube.MemberMileStone': 'YouTube: Mitglied seit … Monaten', 'YouTube.MembershipGift': 'YouTube: Mitgliedschaften verschenkt',
      'YouTube.GiftMembershipReceived': 'YouTube: Mitgliedschaft geschenkt bekommen', 'YouTube.JewelsGifted': 'YouTube: Geschenk (Jewels)', 'YouTube.BroadcastStarted': 'YouTube: Stream-Chat verbunden', 'YouTube.BroadcastEnded': 'YouTube: Stream beendet',
      'YouTube.MessageDeleted': 'YouTube: Nachricht gelöscht', 'YouTube.UserBanned': 'YouTube: Nutzer gesperrt', 'YouTube.UserTimedOut': 'YouTube: Nutzer im Timeout' }],
    ['Chat-Schutz', { 'ChatSchutz.Blockiert': 'Chat-Schutz: Nachricht entfernt' }],
    ['Kick', { 'Kick.ChatMessage': 'Kick: Chatnachricht', 'Kick.Follow': 'Kick: Follow', 'Kick.Subscription': 'Kick: Sub', 'Kick.Resubscription': 'Kick: Resub',
      'Kick.GiftSubscription': 'Kick: Gift-Sub', 'Kick.MassGiftSubscription': 'Kick: mehrere Gift-Subs', 'Kick.KicksGifted': 'Kick: Kicks bekommen', 'Kick.RewardRedemption': 'Kick: Belohnung eingelöst',
      'Kick.StreamOnline': 'Kick: Stream startet', 'Kick.StreamOffline': 'Kick: Stream endet', 'Kick.ChannelUpdate': 'Kick: Titel/Kategorie geändert',
      'Kick.UserBanned': 'Kick: Nutzer gebannt', 'Kick.UserTimedOut': 'Kick: Nutzer im Timeout' }],
    ['Spenden', { 'StreamElements.Tip': 'StreamElements: Tip', 'Streamlabs.Donation': 'Streamlabs: Spende', 'Kofi.Donation': 'Ko-fi: Spende',
      'Kofi.Subscription': 'Ko-fi: neue Mitgliedschaft', 'Kofi.Resubscription': 'Ko-fi: Mitgliedschaft verlängert', 'Kofi.ShopOrder': 'Ko-fi: Shop-Bestellung', 'Kofi.Commission': 'Ko-fi: Auftrag', 'PayPal.Donation': 'PayPal: Spende' }],
    ['Steam', { 'Steam.GameStarted': 'Steam: Spiel gestartet', 'Steam.GameStopped': 'Steam: Spiel beendet', 'Steam.Achievement': 'Steam: Erfolg erreicht' }],
    ['Musik', { 'Musik.TitelGestartet': 'Musik: neues Lied läuft' }],
    ['Kanalwache', { 'Kanalwache.KanalLive': 'Kanalwache: Lieblingskanal ist live' }],
    ['OBS', { 'Obs.Connected': 'OBS verbunden', 'Obs.Disconnected': 'OBS getrennt', 'Obs.SceneChanged': 'Szene gewechselt', 'Obs.StreamingStarted': 'Stream gestartet (OBS)',
      'Obs.StreamingStopped': 'Stream gestoppt (OBS)', 'Obs.RecordingStarted': 'Aufnahme gestartet', 'Obs.RecordingStopped': 'Aufnahme gestoppt', 'Obs.Event': 'beliebiges OBS-Ereignis' }],
    ['Discord', { 'Discord.Message': 'Discord: Nachricht', 'Discord.MemberJoin': 'Discord: neues Mitglied', 'Discord.MemberLeave': 'Discord: Mitglied gegangen',
      'Discord.SlashCommand': 'Discord: Slash-Befehl' }],
    ['Multistream', { 'Multistream.Started': 'Multistream gestartet (OBS sendet)', 'Multistream.Stopped': 'Multistream beendet' }],
    ['Sonstiges', { 'Custom.CodeTrigger': 'Code-Trigger (aus Skript, Overlay oder Tool wie CyberGiveaway)', 'General.Custom': 'JSON an Overlays gesendet', 'Twitch.*': 'alle Twitch-Ereignisse', 'Obs.*': 'alle OBS-Ereignisse' }],
  ];
  const NAMEN = Object.assign({}, ...BEREICHE.map(([, l]) => l));
  const triggerName = typ => NAMEN[typ] ? `${['Command', 'Timer'].includes(typ.split('.')[0]) || NAMEN[typ].includes(':') ? '' : typ.split('.')[0].replace('Obs', 'OBS').replace('Custom', 'Eigen').replace('General', 'Allgemein') + ': '}${NAMEN[typ]}` : typ;

  // Auswahldialog für Trigger; ruft fertig(typ) auf
  function triggerWahl(aktuell, fertig) {
    const d = $('#dialog'), f = $('#dialog-form');
    // Ereignisse, die der Server kennt, aber hier (noch) keinen Namen haben
    const rest = ereignisse().filter(e => !NAMEN[e]);
    const bereiche = rest.length ? [...BEREICHE, ['Weitere', Object.fromEntries(rest.map(e => [e, e]))]] : BEREICHE;
    f.innerHTML = `<h2>Trigger wählen</h2>
      <input id="ae-tsuche" placeholder="Suchen … (z. B. Follow, Umfrage, Szene)" style="width:100%">
      <div id="ae-tliste">${bereiche.map(([b, l]) => `<div class="ae-wahl" data-bereich><div class="hinweis">${esc(b)}</div>${Object.entries(l).map(([typ, name]) =>
        `<button value="${esc(typ)}" class="${typ === aktuell ? 'primaer' : ''}" title="${esc(typ)}" data-such="${esc((typ + ' ' + name + ' ' + b).toLowerCase())}">${esc(name)}</button>`).join('')}</div>`).join('')}</div>
      <div class="ae-wahl"><div class="hinweis">Eigenes Ereignis (Quelle.Art)</div><input id="ae-teigen" placeholder="z. B. Twitch.Follow" value="${esc(NAMEN[aktuell] ? '' : aktuell || '')}"><button value="__eigen">Übernehmen</button></div>
      <div class="knoepfe" style="margin-top:12px"><button value="">Abbrechen</button></div>`;
    const suche = $('#ae-tsuche');
    suche.oninput = () => {
      const q = suche.value.trim().toLowerCase();
      f.querySelectorAll('#ae-tliste [data-such]').forEach(b => { b.hidden = q && !b.dataset.such.includes(q); });
      f.querySelectorAll('#ae-tliste [data-bereich]').forEach(g => { g.hidden = ![...g.querySelectorAll('button')].some(b => !b.hidden); });
    };
    suche.onkeydown = e => { if (e.key === 'Enter') { e.preventDefault(); const b = f.querySelector('#ae-tliste button:not([hidden])'); if (b) { d.close(b.value); } } };
    $('#ae-teigen').onkeydown = e => { if (e.key === 'Enter') { e.preventDefault(); d.close('__eigen'); } };
    d.onclose = () => {
      let v = d.returnValue || '';
      if (v === '__eigen') v = ($('#ae-teigen').value || '').trim();
      if (v) fertig(v);
    };
    d.showModal();
    setTimeout(() => suche.focus(), 0);
  }

  // Filter: welche Argumente es pro Trigger gibt, mit deutschen Namen und Auswahllisten
  // Wertlisten: 'befehle', 'timer', 'belohnungen', 'belohnungIds', 'szenen', 'janein', 'rolle'
  const NUTZER = [['user', 'Nutzer (Anzeigename)'], ['userName', 'Nutzer (Login)']];
  const CHAT = [['message', 'Nachricht'], ...NUTZER, ['role', 'Rolle', 'rolle'], ['isVip', 'ist VIP', 'janein'], ['isModerator', 'ist Moderator', 'janein'],
    ['isSubscribed', 'ist Abonnent', 'janein'], ['isBroadcaster', 'bist du selbst', 'janein']];
  const GAST = [['isFromSharedChatGuest', 'aus dem Chat eines Mitstreamers', 'janein'], ['sharedChatSource', 'Kanal des Mitstreamers']];
  const ARGUMENTE = {
    'Command.Triggered': [['commandName', 'Befehl', 'befehle'], ['rawInput', 'Text nach dem Befehl'], ['commandSource', 'Plattform (Twitch, YouTube, Kick)'], ...NUTZER, ['role', 'Rolle', 'rolle']],
    'Timer.Elapsed': [['timerName', 'Timer', 'timer']],
    'Twitch.ChatMessage': [...CHAT, ['bits', 'Bits in der Nachricht'], ...GAST],
    'Twitch.FirstWord': [...CHAT, ...GAST],
    'Twitch.SharedChatSessionBegin': [['participants', 'Mitstreamer (mit Komma getrennt)'], ['hostUser', 'Gastgeber']],
    'YouTube.Message': CHAT,
    'Kick.ChatMessage': CHAT,
    'YouTube.SuperChat': [['amount', 'Betrag'], ['message', 'Nachricht'], ...NUTZER],
    'Kick.KicksGifted': [['kicks', 'Anzahl Kicks'], ['message', 'Nachricht'], ...NUTZER],
    'Kick.RewardRedemption': [['rewardName', 'Belohnung'], ['rawInput', 'Eingabe des Zuschauers'], ['rewardCost', 'Kosten'], ...NUTZER],
    'Kick.MassGiftSubscription': [['gifts', 'Anzahl Geschenke'], ...NUTZER],
    'Twitch.RewardRedemption': [['rewardName', 'Belohnung', 'belohnungen'], ['rewardId', 'Belohnung (genau, über die ID)', 'belohnungIds'],
      ['rawInput', 'Eingabe des Zuschauers'], ['rewardCost', 'Kosten'], ...NUTZER],
    'Twitch.Raid': [['viewers', 'Zuschauerzahl'], ...NUTZER],
    'Twitch.Cheer': [['bits', 'Bits'], ['message', 'Nachricht'], ...NUTZER, ['anonymous', 'anonym', 'janein']],
    'Twitch.Sub': [['tier', 'Stufe', 'stufe'], ['isPrime', 'Prime', 'janein'], ...NUTZER],
    'Twitch.ReSub': [['cumulative', 'Monate insgesamt'], ['monthStreak', 'Monate am Stück'], ['tier', 'Stufe', 'stufe'], ['message', 'Nachricht'], ...NUTZER],
    'Twitch.GiftSub': [['recipientUser', 'Beschenkter'], ['tier', 'Stufe', 'stufe'], ['anonymous', 'anonym', 'janein'], ...NUTZER],
    'Twitch.GiftBomb': [['gifts', 'Anzahl Geschenke'], ['tier', 'Stufe', 'stufe'], ['anonymous', 'anonym', 'janein'], ...NUTZER],
    'Obs.SceneChanged': [['sceneName', 'Szene', 'szenen']],
    'Custom.CodeTrigger': [['triggerName', 'Name des Code-Triggers', 'codetrigger'], ['user', 'Nutzer (Giveaway-Tool, Chat-Collection)'], ['prize', 'Preis (Giveaway-Tool)'],
      ['item', 'Gezogenes Item (Chat-Collection)'], ['rarity', 'Seltenheit (Chat-Collection)'], ['unique', 'Verschiedene Items des Zuschauers (Chat-Collection)'], ['total', 'Alle Items im Spiel (Chat-Collection)']],
    'StreamElements.Tip': [['tipAmount', 'Betrag'], ['message', 'Nachricht'], ...NUTZER],
    'Streamlabs.Donation': [['donationAmount', 'Betrag'], ['message', 'Nachricht'], ...NUTZER],
    'PayPal.Donation': [['donationAmount', 'Betrag'], ['message', 'Nachricht'], ...NUTZER],
    'Kofi.Donation': [['donationAmount', 'Betrag'], ['message', 'Nachricht'], ...NUTZER],
    'Kanalwache.KanalLive': [['userName', 'Kanal (Login)'], ['user', 'Kanal (Anzeigename)'], ['game', 'Spiel'], ['title', 'Titel'], ['platform', 'Plattform (twitch, kick)']],
    'Steam.GameStarted': [['game', 'Spiel']],
    'Steam.GameStopped': [['game', 'Spiel']],
    'Steam.Achievement': [['achievement', 'Erfolg'], ['achievementPercent', 'Prozent der Spieler mit diesem Erfolg'], ['game', 'Spiel']],
    'Musik.TitelGestartet': [['title', 'Titel'], ['artist', 'Interpret'], ['requestedBy', 'gewünscht von']],
    'Discord.Message': [['message', 'Nachricht'], ['channelName', 'Kanal'], ['user', 'Discord-Name'], ['isBot', 'ist ein Bot', 'janein']],
    'Discord.SlashCommand': [['command', 'Befehl'], ['input', 'Eingabe'], ['channelName', 'Kanal'], ['user', 'Discord-Name']],
    'Discord.MemberJoin': [['user', 'Discord-Name'], ['isBot', 'ist ein Bot', 'janein']],
    'Discord.MemberLeave': [['user', 'Discord-Name']],
  };
  const argumente = typ => ARGUMENTE[typ] || NUTZER;
  const VERGLEICHE_F = [['gleich', 'ist genau'], ['enthaelt', 'enthält'], ['beginnt', 'beginnt mit'], ['zwischen', 'Zahl von … bis'], ['muster', 'Muster (Regex)']];
  const reEsc = t => t.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const reUnesc = t => /(^|[^\\])[.*+?^${}()|[\]]/.test(t) ? null : t.replace(/\\(.)/g, '$1');
  // gespeicherten Filterwert in Vergleich + Wert zerlegen und zurück
  function filterLesen(v) {
    v = typeof v === 'string' ? v : JSON.stringify(v);
    const z = /^zahl:([^-]*)-(.*)$/.exec(v);
    if (z) return { art: 'zwischen', von: z[1], bis: z[2] };
    if (v.startsWith('re:')) {
      const m = v.slice(3);
      if (m.startsWith('^') && reUnesc(m.slice(1)) !== null) return { art: 'beginnt', wert: reUnesc(m.slice(1)) };
      if (reUnesc(m) !== null) return { art: 'enthaelt', wert: reUnesc(m) };
      return { art: 'muster', wert: m };
    }
    return { art: 'gleich', wert: v };
  }
  function filterSchreiben(f) {
    if (f.art === 'zwischen') return 'zahl:' + (f.von || '') + '-' + (f.bis || '');
    if (f.art === 'enthaelt') return 're:' + reEsc(f.wert || '');
    if (f.art === 'beginnt') return 're:^' + reEsc(f.wert || '');
    if (f.art === 'muster') return 're:' + (f.wert || '');
    return f.wert || '';
  }
  let belohnungen = null, szenen = null, codeTrigger = null;   // werden beim ersten Bedarf geladen
  function wertListe(liste) {
    switch (liste) {
      case 'befehle': return befehle.map(c => [c.name, c.name]);
      case 'timer': return timer.map(c => [c.name, c.name]);
      case 'belohnungen': return (belohnungen || []).map(r => [r.title, r.title]);
      case 'belohnungIds': return (belohnungen || []).map(r => [r.id, r.title]);
      case 'szenen': return (szenen || []).map(n => [n, n]);
      case 'codetrigger': return (codeTrigger || []).map(n => [n, n]);
      case 'janein': return [['true', 'Ja'], ['false', 'Nein']];
      case 'rolle': return [['4', 'Du selbst'], ['3', 'Moderator'], ['2', 'VIP'], ['1', 'Zuschauer']];
      case 'stufe': return [['tier 1', 'Tier 1'], ['tier 2', 'Tier 2'], ['tier 3', 'Tier 3'], ['prime', 'Prime']];
      default: return null;
    }
  }
  function listenLaden() {
    if (belohnungen === null) { belohnungen = []; op('twitch.rewards').then(r => { belohnungen = Array.isArray(r) ? r : []; if (!jsonModus && a) { sammleOhneFehler(); zeichne(); } }).catch(() => {}); }
    if (codeTrigger === null) { codeTrigger = []; op('core.codeTriggers').then(r => { codeTrigger = Array.isArray(r) ? r : []; if (!jsonModus && a) { sammleOhneFehler(); zeichne(); } }).catch(() => {}); }
    if (szenen === null) {
      szenen = [];
      op('obs.request', { requestType: 'GetSceneList' }).then(r => {
        szenen = ((r && (r.scenes || (r.responseData || {}).scenes)) || []).map(x => x.sceneName).filter(Boolean).reverse();
        if (!jsonModus && a) { sammleOhneFehler(); zeichne(); }
      }).catch(() => {});
    }
  }

  // ---------- Darstellung ----------
  function html() {
    return `
      <div class="zeile">
        <label>Name <input data-k="name" value="${esc(a.name)}"></label>
        <label>Gruppe <input data-k="group" value="${esc(a.group || '')}" list="ae-gruppen"></label>
        <label>Warteschlange <input data-k="queue" value="${esc(a.queue || '')}" placeholder="leer = parallel"></label>
        <label style="display:flex;gap:6px;align-items:center"><input type="checkbox" data-k="enabled" ${a.enabled ? 'checked' : ''}> eingeschaltet</label>
        <span style="flex:1"></span>
        <div class="umschalter"><button data-modus="grafisch" class="${jsonModus ? '' : 'aktiv'}">Grafisch</button><button data-modus="json" class="${jsonModus ? 'aktiv' : ''}">JSON</button></div>
      </div>
      <datalist id="ae-gruppen">${[...new Set(actions.map(x => x.group).filter(Boolean))].map(g => `<option value="${esc(g)}">`).join('')}</datalist>
      <datalist id="ae-sounds">${sounds.map(s => `<option value="${esc(s)}">`).join('')}</datalist>
      ${jsonModus ? jsonHtml() : grafischHtml()}
      <div class="knoepfe">
        <button class="primaer" id="a-speichern">Speichern</button>
        <button id="a-test">Ausführen</button>
        <span style="flex:1"></span>
        <button class="gefahr" id="a-loeschen">Löschen</button>
      </div>
      <p class="hinweis">Platzhalter in allen Feldern: <code>%argument%</code> (z. B. <code>%user%</code>, <code>%message%</code>, <code>%input0%</code>) und <code>~globaleVariable~</code>.</p>`;
  }

  function jsonHtml() {
    return `<label>Trigger (JSON) <textarea id="a-trigger" spellcheck="false">${esc(JSON.stringify(a.triggers || [], null, 2))}</textarea></label>
      <label>Sub-Actions (JSON) <textarea id="a-sub" spellcheck="false" style="min-height:420px">${esc(JSON.stringify(a.subActions || [], null, 2))}</textarea></label>`;
  }

  function grafischHtml() {
    return `<h3 class="ae-titel">Wann? <span class="hinweis">Trigger</span></h3>
      <div class="ae-trigger">${(a.triggers || []).map((t, i) => triggerHtml(t, i)).join('') || '<p class="hinweis">Noch kein Trigger – die Action läuft dann nur über „Ausführen“, andere Actions oder Overlays.</p>'}</div>
      <button data-ae="trigger-neu" class="ae-neu">+ Trigger</button>
      <h3 class="ae-titel">Was passiert? <span class="hinweis">Sub-Actions, von oben nach unten</span></h3>
      ${listeHtml(a.subActions, 'subActions')}`;
  }

  function triggerHtml(t, i) {
    const filter = Object.entries(t.filter || {});
    const args = argumente(t.type);
    const opt = (liste, wert) => liste.map(([v, n]) => `<option value="${esc(v)}" ${String(v).toLowerCase() === String(wert ?? '').toLowerCase() ? 'selected' : ''}>${esc(n)}</option>`).join('');
    const zeile = ([k, v], j) => {
      const def = args.find(x => x[0] === k);
      const f = filterLesen(v);
      const liste = def && def[2] ? wertListe(def[2]) : null;
      let wert;
      if (f.art === 'zwischen') wert = `<input data-f="von" type="number" value="${esc(f.von)}" placeholder="von" class="ae-zahl"> <span class="hinweis">bis</span> <input data-f="bis" type="number" value="${esc(f.bis)}" placeholder="bis (leer = egal)" class="ae-zahl">`;
      else if (liste && f.art === 'gleich') {
        const drin = liste.some(([x]) => String(x).toLowerCase() === String(f.wert).toLowerCase());
        wert = `<select data-f="wert">${!drin ? `<option value="${esc(f.wert)}" selected>${esc(f.wert || '– bitte wählen –')}</option>` : ''}${opt(liste, f.wert)}</select>`;
      } else wert = `<input data-f="wert" value="${esc(f.wert)}" placeholder="Wert">`;
      const ja = def && ['janein', 'rolle', 'stufe'].includes(def[2]);
      return `<div class="ae-filter" data-filter="${j}">
        <span class="hinweis">nur wenn</span>
        <select data-f="k">${opt(args, k)}${def ? '' : `<option value="${esc(k)}" selected>${esc(k)}</option>`}<option value="__anders">Anderes Argument …</option></select>
        ${ja ? '<input type="hidden" data-f="art" value="gleich"><span class="hinweis">ist</span>' : `<select data-f="art">${opt(VERGLEICHE_F, f.art)}</select>`}
        ${wert}
        <button data-ae="filter-weg" class="gefahr" title="Bedingung entfernen">✕</button></div>`;
    };
    return `<div class="ae-karte ${t.enabled === false ? 'aus' : ''}" data-trigger="${i}">
      <div class="ae-kopf">
        <input type="checkbox" data-t="enabled" ${t.enabled === false ? '' : 'checked'} title="an/aus">
        <button data-ae="trigger-wahl" class="ae-ereignis" title="Trigger ändern">${esc(triggerName(t.type) || 'Trigger wählen …')}</button>
        <code class="hinweis">${esc(t.type)}</code>
        <span style="flex:1"></span>
        <button data-ae="filter-neu" title="Nur auslösen, wenn eine Bedingung passt">+ Bedingung</button>
        <button data-ae="trigger-weg" class="gefahr" title="Trigger entfernen">✕</button>
      </div>
      ${filter.map(zeile).join('')}
    </div>`;
  }

  function listeHtml(liste, pfad) {
    return `<div class="ae-liste" data-liste="${pfad}">
      ${(liste || []).map((s, i) => subHtml(s, pfad + '.' + i)).join('')}
      <button data-ae="sub-neu" class="ae-neu">+ Schritt</button>
    </div>`;
  }

  function feldHtml(s, [k, label, art], pfad) {
    const v = s[k];
    const attr = `data-p="${pfad}" data-k="${k}" data-art="${art}"`;
    switch (art) {
      case 'bool': return `<label class="ae-bool"><input type="checkbox" ${attr} ${v ? 'checked' : ''}> ${esc(label)}</label>`;
      case 'zahl': return `<label>${esc(label)}<input type="number" step="any" ${attr} value="${esc(v ?? '')}"></label>`;
      case 'lang': return `<label class="ae-breit">${esc(label)}<textarea ${attr} rows="3">${esc(v ?? '')}</textarea></label>`;
      case 'code': return `<label class="ae-breit">${esc(label)}<textarea class="ae-code" spellcheck="false" ${attr} rows="${k === 'code' ? 14 : 4}">${esc(v ?? '')}</textarea></label>`;
      case 'vergleich': return `<label>${esc(label)}<select ${attr}>${VERGLEICHE.map(([w, t]) => `<option value="${w}" ${w === v ? 'selected' : ''}>${t}</option>`).join('')}</select></label>`;
      case 'action': return `<label>${esc(label)}<select ${attr}><option value=""></option>${actions.filter(x => x.id !== a.id).map(x => `<option ${x.name === v ? 'selected' : ''}>${esc(x.name)}</option>`).join('')}</select></label>`;
      case 'sound': return `<label class="ae-breit">${esc(label)}<input ${attr} value="${esc(v ?? '')}" list="ae-sounds"></label>`;
      default: return `<label>${esc(label)}<input ${attr} value="${esc(v ?? '')}"></label>`;
    }
  }

  function callHtml(s, pfad) {
    if (s.op === OverlayAktion.OP) return `<div class="ae-felder ae-breit" data-oa-pfad="${pfad}">${OverlayAktion.felder(s.params ||= {})}</div>`;
    const liste = ops();
    const gruppen = Object.fromEntries(Object.values(OP_GRUPPEN).map(g => [g, []]));   // Reihenfolge: Twitch, OBS, …
    for (const o of [...liste].sort((a, b) => opName(a.name).localeCompare(opName(b.name), 'de'))) (gruppen[opGruppe(o.name)] ||= []).push(o);
    const params = s.params && typeof s.params === 'object' && !Array.isArray(s.params) ? s.params : {};
    const bekannt = opParams(s.op);
    const rest = Object.fromEntries(Object.entries(params).filter(([k]) => !bekannt.some(b => b.name === k)));
    return `<label class="ae-breit">Funktion <select data-p="${pfad}" data-k="op" data-art="op">
        ${liste.some(o => o.name === s.op) ? '' : `<option selected>${esc(s.op || '')}</option>`}
        ${Object.entries(gruppen).filter(([, l]) => l.length).map(([g, l]) => `<optgroup label="${esc(g)}">${l.map(o => `<option value="${esc(o.name)}" title="${esc(o.name)}" ${o.name === s.op ? 'selected' : ''}>${esc(opName(o.name))}</option>`).join('')}</optgroup>`).join('')}
      </select></label>
      <p class="hinweis ae-breit">${esc(opBeschreibung(s.op).replace(/\s*\{[^{}]*\}\s*$/, ''))} <span class="ae-opname" title="Technischer Name, z. B. für Skripte: CPH.Call('${esc(s.op || '')}', …)">${esc(s.op || '')}</span></p>
      ${bekannt.map(b => {
        const v = params[b.name];
        const attr = `data-p="${pfad}" data-param="${esc(b.name)}"`;
        const label = `${paramName(b.name)}${b.optional ? ' (optional)' : ''}${b.hinweis && !b.auswahl ? ' – ' + b.hinweis : ''}`;
        if (BOOL_PARAMS.has(b.name)) return `<label class="ae-bool"><input type="checkbox" ${attr} data-art="bool" ${v === true || v === 'true' ? 'checked' : ''}> ${esc(label)}</label>`;
        const text = v === undefined ? '' : Array.isArray(v) ? v.join('|') : typeof v === 'object' ? JSON.stringify(v) : String(v);
        return `<label>${esc(label)}<input ${attr} value="${esc(text)}" ${b.auswahl ? `list="ae-aw-${esc(b.name)}"` : ''}>${b.auswahl ? `<datalist id="ae-aw-${esc(b.name)}">${b.auswahl.map(x => `<option value="${esc(x)}">`).join('')}</datalist>` : ''}</label>`;
      }).join('')}
      <label class="ae-breit">weitere Parameter (JSON, optional)<textarea class="ae-code" rows="2" data-p="${pfad}" data-k="__rest" spellcheck="false">${Object.keys(rest).length ? esc(JSON.stringify(rest)) : ''}</textarea></label>
      <label>Ergebnis in Argument (optional)<input data-p="${pfad}" data-k="into" data-art="text" value="${esc(s.into || '')}"></label>`;
  }

  function subHtml(s, pfad) {
    const typ = TYPEN[s.type];
    const titel = s.type === 'call' && s.op === OverlayAktion.OP ? 'Overlay-Aktion' : s.type === 'call' ? (s.op ? opGruppe(s.op) + ': ' + opName(s.op) : 'Funktion') : typ ? typ.titel : s.type;
    let inhalt;
    if (!typ) inhalt = `<p class="hinweis">Unbekannter Typ – bitte in der JSON-Ansicht bearbeiten.</p>`;
    else if (s.type === 'call') inhalt = callHtml(s, pfad);
    else inhalt = typ.felder.map(f => feldHtml(s, f, pfad)).join('');
    if (s.type === 'script') inhalt += `<div class="ae-breit"><button data-ae="csharp" title="C#-Code aus Streamer.bot nach JavaScript übersetzen">C# aus Streamer.bot einfügen …</button></div>`;
    const listen = typ && typ.listen ? typ.listen.map(([k, t]) => `<div class="ae-unter"><div class="ae-unter-titel">${t}</div>${listeHtml(s[k] || [], pfad + '.' + k)}</div>`).join('') : '';
    return `<div class="ae-karte ${s.enabled === false ? 'aus' : ''} ae-typ-${esc(s.type)}" data-sub="${pfad}">
      <div class="ae-kopf">
        <input type="checkbox" data-p="${pfad}" data-k="enabled" data-art="bool" ${s.enabled === false ? '' : 'checked'} title="an/aus">
        <b>${esc(titel)}</b>
        <span style="flex:1"></span>
        <button data-ae="hoch" title="nach oben">▲</button><button data-ae="runter" title="nach unten">▼</button>
        <button data-ae="kopie" title="duplizieren">⧉</button><button data-ae="sub-weg" class="gefahr" title="entfernen">✕</button>
      </div>
      ${inhalt ? `<div class="ae-felder">${inhalt}</div>` : ''}
      ${listen}
    </div>`;
  }

  // ---------- Pfade „subActions.2.then.0“ ----------
  function hole(pfad) {
    let o = a;
    for (const teil of pfad.split('.')) o = o[teil];
    return o;
  }
  function listeUndIndex(pfad) {
    const teile = pfad.split('.');
    const i = Number(teile.pop());
    let liste = a;
    for (const t of teile) liste = liste[t] ??= [];
    return [liste, i];
  }

  // ---------- Bedienung ----------
  function zeichne() {
    const ed = $('#action-editor');
    const scroll = window.scrollY;
    ed.classList.remove('leer');
    ed.innerHTML = html();
    binde(ed);
    window.scrollTo(0, scroll);
  }

  function wert(el) {
    if (el.type === 'checkbox') return el.checked;
    if (el.dataset.art === 'zahl') return el.value === '' ? undefined : Number(el.value);
    return el.value;
  }

  function binde(ed) {
    ed.querySelectorAll('[data-modus]').forEach(b => b.onclick = versuch(() => {
      const json = b.dataset.modus === 'json';
      if (json === jsonModus) return;
      if (jsonModus) ausJson();
      jsonModus = json;
      zeichne();
    }));
    ed.querySelectorAll('input[data-k]:not([data-p]), select[data-k]:not([data-p])').forEach(el => el.oninput = el.onchange = () => {
      a[el.dataset.k] = el.type === 'checkbox' ? el.checked : el.value;
    });
    // Felder von Sub-Actions
    ed.querySelectorAll('[data-p][data-k]').forEach(el => {
      el.oninput = el.onchange = ev => {
        const s = hole(el.dataset.p);
        const k = el.dataset.k;
        if (k === '__rest') return;
        const v = wert(el);
        if (v === undefined || (v === '' && ['into', 'default'].includes(k))) delete s[k]; else s[k] = v;
        if (k === 'enabled') el.closest('.ae-karte').classList.toggle('aus', !v);
        if (k === 'op' && ev.type === 'change') { s.params = v === OverlayAktion.OP ? OverlayAktion.neu() : {}; zeichne(); }
      };
    });
    ed.querySelectorAll('[data-param]').forEach(el => el.oninput = el.onchange = () => {
      const s = hole(el.dataset.p);
      if (!s.params || typeof s.params !== 'object' || Array.isArray(s.params)) s.params = {};
      const v = el.type === 'checkbox' ? el.checked : el.value;
      if (v === '' || v === false) delete s.params[el.dataset.param];
      else s.params[el.dataset.param] = v;
    });
    ed.querySelectorAll('[data-oa-pfad]').forEach(el => OverlayAktion.binde(el, hole(el.dataset.oaPfad).params, zeichne));
    // Trigger
    ed.querySelectorAll('[data-trigger]').forEach(karte => {
      const t = a.triggers[Number(karte.dataset.trigger)];
      karte.querySelector('[data-t="enabled"]').onchange = e => { t.enabled = e.target.checked; karte.classList.toggle('aus', !t.enabled); };
      karte.querySelectorAll('[data-filter]').forEach(zeile => {
        const el = n => zeile.querySelector(`[data-f="${n}"]`);
        const j = Number(zeile.dataset.filter);
        const setze = neuZeichnen => {
          const eintraege = Object.entries(t.filter || {});
          let k = el('k').value;
          if (k === '__anders') {
            k = (prompt('Name des Arguments (z. B. userName):', eintraege[j][0]) || '').trim();
            if (!k) return zeichne();
          }
          const art = el('art').value;
          const vorher = filterLesen(eintraege[j][1]);
          const f = { art, wert: el('wert') ? el('wert').value : vorher.wert || '', von: el('von') ? el('von').value : '', bis: el('bis') ? el('bis').value : '' };
          if (art !== vorher.art && (art === 'zwischen' || vorher.art === 'zwischen')) { f.wert = ''; f.von = ''; f.bis = ''; }
          eintraege[j] = [k, filterSchreiben(f)];
          t.filter = Object.fromEntries(eintraege);
          if (neuZeichnen) zeichne();
        };
        el('k').onchange = () => { const e = Object.entries(t.filter || {}); e[j] = [e[j][0], '']; t.filter = Object.fromEntries(e); setze(true); };
        if (el('art').tagName === 'SELECT') el('art').onchange = () => setze(true);
        for (const n of ['wert', 'von', 'bis']) if (el(n)) { el(n).oninput = () => setze(false); el(n).onchange = () => setze(el(n).tagName === 'SELECT'); }
      });
    });
    ed.querySelectorAll('[data-ae]').forEach(b => b.onclick = versuch(() => knopf(b)));
    $('#a-speichern').onclick = versuch(speichere);
    $('#a-test').onclick = versuch(async () => {
      await speichere();
      testDialog();
    });
    $('#a-loeschen').onclick = versuch(loesche);
  }

  // „Ausführen“: wie ein echter Auslöser, mit wählbarem Zuschauer und Eingabe.
  // Ohne Zuschauer wären %user%, %userName% … leer und z. B. „VIP vergeben“ schlägt fehl.
  let letzterTest = { user: '', eingabe: '' };
  function testDialog() {
    const d = $('#dialog'), f = $('#dialog-form');
    f.innerHTML = `<h2>Action testen</h2>
      <p class="hinweis">So tun, als hätte dieser Zuschauer die Action ausgelöst (z. B. die Belohnung eingelöst oder den Befehl geschrieben).</p>
      <label class="at-feld">Zuschauer (für %user%, %userName%)<div class="zs-feld"><input id="at-user" autocomplete="off" placeholder="Zuschauer suchen oder Login eintippen" value="${esc(letzterTest.user)}"><ul class="zs-liste" hidden></ul></div></label>
      <label class="at-feld">Eingabe (für %input0%, %rawInput%, %message%)<input id="at-eingabe" autocomplete="off" placeholder="z. B. Text nach dem Befehl" value="${esc(letzterTest.eingabe)}"></label>
      <div class="knoepfe" style="margin-top:12px"><button value="los" class="primaer" autofocus>▶ Ausführen</button><button value="">Abbrechen</button></div>`;
    const inp = $('#at-user');
    if (typeof zuschauerSuche === 'function') zuschauerSuche(inp, [], login => { inp.value = login; });
    d.onclose = versuch(async () => {
      if (d.returnValue !== 'los') return;
      const user = $('#at-user').value.trim().replace(/^@/, ''), eingabe = $('#at-eingabe').value;
      letzterTest = { user, eingabe };
      const args = {};
      if (user) Object.assign(args, { user, userName: user.toLowerCase(), userLogin: user.toLowerCase(), displayName: user });
      if (eingabe) {
        const w = eingabe.trim().split(/\s+/);
        Object.assign(args, { rawInput: eingabe, message: eingabe, input: eingabe });
        w.forEach((x, i) => { args['input' + i] = x; });
      }
      const r = await api('POST', `actions/${a.id}/run`, { wait: true, args });
      const fehler = r.args && (r.args.__error || r.args.error);
      toast(fehler ? 'Fehler: ' + fehler : 'Fertig ✔' + (user ? ` (als ${user})` : ''), !!fehler);
    });
    d.showModal();
  }

  function knopf(b) {
    const was = b.dataset.ae;
    const karte = b.closest('[data-sub]');
    const tk = b.closest('[data-trigger]');
    if (was === 'trigger-neu') return triggerWahl('', typ => { (a.triggers ||= []).push({ id: neueId(), enabled: true, type: typ }); zeichne(); });
    if (was === 'trigger-wahl') {
      const t = a.triggers[Number(tk.dataset.trigger)];
      return triggerWahl(t.type, typ => { if (typ !== t.type) { t.type = typ; t.filter = {}; } zeichne(); });
    }
    if (was === 'trigger-weg') { a.triggers.splice(Number(tk.dataset.trigger), 1); return zeichne(); }
    if (was === 'filter-neu') {
      listenLaden();
      const t = a.triggers[Number(tk.dataset.trigger)];
      const frei = argumente(t.type).map(x => x[0]).find(k => !(k in (t.filter || {})));
      if (!frei) return toast('Alle Bedingungen für diesen Trigger sind schon da', true);
      t.filter = { ...(t.filter || {}), [frei]: '' };
      return zeichne();
    }
    if (was === 'filter-weg') {
      const t = a.triggers[Number(tk.dataset.trigger)];
      const e = Object.entries(t.filter || {});
      e.splice(Number(b.closest('[data-filter]').dataset.filter), 1);
      t.filter = Object.fromEntries(e);
      return zeichne();
    }
    if (was === 'sub-neu') return neuerSchritt(b.closest('[data-liste]').dataset.liste);
    if (was === 'csharp') return csharpDialog(hole(karte.dataset.sub));
    const [liste, i] = listeUndIndex(karte.dataset.sub);
    if (was === 'sub-weg') liste.splice(i, 1);
    if (was === 'kopie') liste.splice(i + 1, 0, neueIds(structuredClone(liste[i])));
    if (was === 'hoch' && i > 0) [liste[i - 1], liste[i]] = [liste[i], liste[i - 1]];
    if (was === 'runter' && i < liste.length - 1) [liste[i + 1], liste[i]] = [liste[i], liste[i + 1]];
    zeichne();
  }

  // C#-Code aus Streamer.bot einfügen und nach JavaScript übersetzen
  function csharpDialog(s) {
    const dlg = document.createElement('dialog');
    dlg.className = 'dialog cs-dialog';
    dlg.innerHTML = `<h2>C#-Code aus Streamer.bot übersetzen</h2>
      <p class="hinweis">In Streamer.bot den Schritt „Execute C# Code“ öffnen, den ganzen Code kopieren und hier einfügen. Der Server übersetzt ihn nach JavaScript.</p>
      <textarea id="cs-ein" class="ae-code" rows="12" spellcheck="false" placeholder="using System;&#10;&#10;public class CPHInline&#10;{&#10;    public bool Execute()&#10;    { … }&#10;}"></textarea>
      <div id="cs-ergebnis" hidden></div>
      <div class="knoepfe" style="margin-top:10px">
        <button id="cs-los" class="primaer">Übersetzen</button>
        <button id="cs-ok" class="primaer" hidden>Übernehmen</button>
        <button id="cs-zu">Abbrechen</button>
      </div>`;
    document.body.appendChild(dlg);
    dlg.showModal();
    dlg.addEventListener('close', () => dlg.remove());
    const q = x => dlg.querySelector(x);
    let ergebnis = null;
    q('#cs-zu').onclick = () => dlg.close();
    q('#cs-los').onclick = versuch(async () => {
      const code = q('#cs-ein').value;
      if (!code.trim()) throw new Error('Bitte zuerst den C#-Code einfügen');
      ergebnis = await api('POST', 'script/csharp', { code });
      ergebnis.original = code;
      const e = q('#cs-ergebnis');
      e.hidden = false;
      e.innerHTML = (ergebnis.ok
        ? '<p class="ok">Vollständig übersetzt – der Schritt kann so laufen.</p>'
        : `<p class="marke-warn">Nur teilweise übersetzt. Bitte diese Stellen von Hand anpassen; der Schritt wird beim Übernehmen ausgeschaltet:</p><ul class="hinweis">${ergebnis.warnings.map(w => `<li>${esc(w)}</li>`).join('')}</ul>`)
        + `<textarea class="ae-code" rows="12" readonly spellcheck="false">${esc(ergebnis.code)}</textarea>`;
      q('#cs-ok').hidden = false;
      q('#cs-los').classList.remove('primaer');
    });
    q('#cs-ok').onclick = () => {
      if (!ergebnis) return;
      s.code = ergebnis.code + '\n/* ---- Original (C#) ----\n' + ergebnis.original.replaceAll('*/', '* /') + '\n*/\n';
      if (!ergebnis.ok) s.enabled = false;
      dlg.close();
      zeichne();
      toast(ergebnis.ok ? 'Übersetzt und übernommen. Speichern nicht vergessen.' : 'Übernommen, Schritt ist ausgeschaltet – bitte erst prüfen.');
    };
  }

  function neueIds(s) {
    s.id = neueId();
    for (const k of ['then', 'else', 'body']) if (Array.isArray(s[k])) s[k].forEach(neueIds);
    return s;
  }

  function neuerSchritt(pfad) {
    const d = $('#dialog'), f = $('#dialog-form');
    const gruppen = {};
    for (const [typ, t] of Object.entries(TYPEN)) if (typ !== 'call') (gruppen[t.gruppe] ||= []).push([typ, t.titel]);
    const vorlagen = Object.keys(VORLAGEN);
    f.innerHTML = `<h2>Schritt hinzufügen</h2>
      ${Object.entries(gruppen).map(([g, l]) => `<div class="ae-wahl"><div class="hinweis">${esc(g)}</div>${l.map(([typ, t]) => `<button value="typ:${typ}">${esc(t)}</button>`).join('')}</div>`).join('')}
      <div class="ae-wahl"><div class="hinweis">Overlays (Alerts, Subathon-Timer, Soundboard, Roulette, Maskottchen …)</div><button value="overlay">Overlay-Aktion …</button></div>
      <div class="ae-wahl"><div class="hinweis">Funktionen (Twitch, OBS, …)</div><button value="typ:call">Funktion aufrufen …</button></div>
      <div class="ae-wahl"><div class="hinweis">Vorlagen</div>${vorlagen.map(k => `<button value="vorlage:${esc(k)}">${esc(k)}</button>`).join('')}</div>
      <div class="knoepfe" style="margin-top:12px"><button value="">Abbrechen</button></div>`;
    d.onclose = () => {
      const v = d.returnValue || '';
      let s = null;
      if (v.startsWith('typ:')) {
        const typ = v.slice(4);
        s = { type: typ };
        for (const [k, , , std] of TYPEN[typ].felder) if (std !== '' && std !== undefined) s[k] = std;
        for (const [k] of TYPEN[typ].listen || []) s[k] = [];
        if (typ === 'call') { s.op = 'twitch.sendMessage'; s.params = { message: 'Danke %user%!' }; }
      } else if (v === 'overlay') s = { type: 'call', op: OverlayAktion.OP, params: OverlayAktion.neu() };
      else if (v.startsWith('vorlage:')) s = structuredClone(VORLAGEN[v.slice(8)]);
      if (!s) return;
      s.id = neueId();
      s.enabled = true;
      const teile = pfad.split('.');
      let liste = a;
      for (const t of teile) liste = liste[t] ??= [];
      liste.push(s);
      zeichne();
    };
    d.showModal();
  }

  // „weitere Parameter“ übernehmen und Zahlen erkennen
  function sammle() {
    document.querySelectorAll('#action-editor [data-k="__rest"]').forEach(el => {
      const s = hole(el.dataset.p);
      const bekannt = opParams(s.op).map(b => b.name);
      const params = Object.fromEntries(Object.entries(s.params || {}).filter(([k]) => bekannt.includes(k)));
      if (el.value.trim()) {
        let rest;
        try { rest = JSON.parse(el.value); } catch (e) { throw new Error(`${s.op}: weitere Parameter sind kein gültiges JSON`); }
        Object.assign(params, rest);
      }
      for (const [k, v] of Object.entries(params)) if (typeof v === 'string' && /^-?\d+(\.\d+)?$/.test(v.trim())) params[k] = Number(v);
      s.params = params;
    });
  }

  function ausJson() {
    try { a.triggers = JSON.parse($('#a-trigger').value || '[]'); } catch (e) { throw new Error('Trigger: ungültiges JSON – ' + e.message); }
    try { a.subActions = JSON.parse($('#a-sub').value || '[]'); } catch (e) { throw new Error('Sub-Actions: ungültiges JSON – ' + e.message); }
  }

  async function speichere() {
    if (jsonModus) ausJson(); else sammle();
    if (!a.name.trim()) throw new Error('Name fehlt');
    const body = { ...a, name: a.name.trim(), group: (a.group || '').trim(), queue: (a.queue || '').trim() || undefined };
    for (const t of body.triggers || []) if (!t.type) throw new Error('Ein Trigger hat kein Ereignis');
    const saved = actions.some(x => x.id === a.id) ? await api('PUT', 'actions/' + a.id, body) : await api('POST', 'actions', body);
    aktuelleAction = saved;
    a = structuredClone(saved);
    toast('Gespeichert');
    await ladeActions();
  }

  async function loesche() {
    if (!actions.some(x => x.id === a.id)) { aktuelleAction = null; $('#action-editor').innerHTML = ''; return; }
    if (!confirm(`Action „${a.name}“ löschen?`)) return;
    await api('DELETE', 'actions/' + a.id);
    aktuelleAction = null;
    $('#action-editor').className = 'editor leer';
    $('#action-editor').innerHTML = '<p>Gelöscht.</p>';
    ladeActions();
  }

  async function zeige(action) {
    a = structuredClone(action);
    a.triggers ||= [];
    a.subActions ||= [];
    zeichne();
    OverlayAktion.laden().then(() => {
      if (!jsonModus && a && a.id === action.id && document.querySelector('#action-editor [data-oa-pfad]')) { sammleOhneFehler(); zeichne(); }
    }).catch(() => {});
    // Auswahllisten nachladen (Befehle, Timer, Sounds), ohne das Öffnen aufzuhalten
    const [c, t, s] = await Promise.all([api('GET', 'commands').catch(() => []), api('GET', 'timers').catch(() => []), op('sound.list').catch(() => [])]);
    const neu = JSON.stringify([c.length, t.length, s.length]) !== JSON.stringify([befehle.length, timer.length, sounds.length]);
    befehle = c; timer = t; sounds = s;
    if ((a.triggers || []).some(x => ['Twitch.RewardRedemption', 'Obs.SceneChanged'].includes(x.type))) listenLaden();
    if (neu && !jsonModus && a && a.id === action.id) { sammleOhneFehler(); zeichne(); }
  }
  function sammleOhneFehler() { try { sammle(); } catch { /* bleibt im Feld */ } }

  return { zeige, speichere, triggerName, BEREICHE, TYPEN, OP_GRUPPEN, VERGLEICHE, opParams, opName };
})();
