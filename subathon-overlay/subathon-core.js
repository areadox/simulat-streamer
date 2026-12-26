// Copyright (C) 2026 areadox – AGPL-3.0-or-later, https://github.com/areadox/simulat-streamer
/*
 * Areadox Subathon – gemeinsamer Kern für Overlay und Dock
 * - Streamer.bot-WebSocket-Client (mit optionaler Passwort-Authentifizierung)
 * - "Bus": Nachrichten zwischen Overlay und Dock über die Streamer.bot-Action "Subathon Bus"
 * - Hilfsfunktionen für Zeitangaben
 */
(function (global) {
  "use strict";

  // ---------- SHA-256 (rein in JS, weil crypto.subtle über http:// im LAN nicht verfügbar ist) ----------
  function sha256(bytes) {
    const K = new Uint32Array([
      0x428a2f98,0x71374491,0xb5c0fbcf,0xe9b5dba5,0x3956c25b,0x59f111f1,0x923f82a4,0xab1c5ed5,
      0xd807aa98,0x12835b01,0x243185be,0x550c7dc3,0x72be5d74,0x80deb1fe,0x9bdc06a7,0xc19bf174,
      0xe49b69c1,0xefbe4786,0x0fc19dc6,0x240ca1cc,0x2de92c6f,0x4a7484aa,0x5cb0a9dc,0x76f988da,
      0x983e5152,0xa831c66d,0xb00327c8,0xbf597fc7,0xc6e00bf3,0xd5a79147,0x06ca6351,0x14292967,
      0x27b70a85,0x2e1b2138,0x4d2c6dfc,0x53380d13,0x650a7354,0x766a0abb,0x81c2c92e,0x92722c85,
      0xa2bfe8a1,0xa81a664b,0xc24b8b70,0xc76c51a3,0xd192e819,0xd6990624,0xf40e3585,0x106aa070,
      0x19a4c116,0x1e376c08,0x2748774c,0x34b0bcb5,0x391c0cb3,0x4ed8aa4a,0x5b9cca4f,0x682e6ff3,
      0x748f82ee,0x78a5636f,0x84c87814,0x8cc70208,0x90befffa,0xa4506ceb,0xbef9a3f7,0xc67178f2]);
    const H = new Uint32Array([0x6a09e667,0xbb67ae85,0x3c6ef372,0xa54ff53a,0x510e527f,0x9b05688c,0x1f83d9ab,0x5be0cd19]);
    const l = bytes.length;
    const n = ((l + 9 + 63) >> 6) << 6;
    const m = new Uint8Array(n);
    m.set(bytes); m[l] = 0x80;
    const dv = new DataView(m.buffer);
    dv.setUint32(n - 4, (l * 8) >>> 0); dv.setUint32(n - 8, Math.floor(l / 0x20000000));
    const w = new Uint32Array(64);
    const r = (x, s) => (x >>> s) | (x << (32 - s));
    for (let o = 0; o < n; o += 64) {
      for (let i = 0; i < 16; i++) w[i] = dv.getUint32(o + i * 4);
      for (let i = 16; i < 64; i++) {
        const s0 = r(w[i-15],7) ^ r(w[i-15],18) ^ (w[i-15] >>> 3);
        const s1 = r(w[i-2],17) ^ r(w[i-2],19) ^ (w[i-2] >>> 10);
        w[i] = (w[i-16] + s0 + w[i-7] + s1) >>> 0;
      }
      let [a,b,c,d,e,f,g,h] = H;
      for (let i = 0; i < 64; i++) {
        const t1 = (h + (r(e,6) ^ r(e,11) ^ r(e,25)) + ((e & f) ^ (~e & g)) + K[i] + w[i]) >>> 0;
        const t2 = ((r(a,2) ^ r(a,13) ^ r(a,22)) + ((a & b) ^ (a & c) ^ (b & c))) >>> 0;
        h = g; g = f; f = e; e = (d + t1) >>> 0; d = c; c = b; b = a; a = (t1 + t2) >>> 0;
      }
      H[0]+=a; H[1]+=b; H[2]+=c; H[3]+=d; H[4]+=e; H[5]+=f; H[6]+=g; H[7]+=h;
    }
    const out = new Uint8Array(32);
    const odv = new DataView(out.buffer);
    for (let i = 0; i < 8; i++) odv.setUint32(i * 4, H[i]);
    return out;
  }
  const utf8 = (s) => new TextEncoder().encode(s);
  const b64 = (bytes) => btoa(String.fromCharCode.apply(null, bytes));
  const sha256b64 = (s) => b64(sha256(utf8(s)));

  // ---------- Streamer.bot-Client ----------
  class SBClient {
    constructor(opts) {
      this.host = opts.host || "127.0.0.1";
      this.port = opts.port || 8080;
      this.endpoint = opts.endpoint || "/";
      this.password = opts.password || "";
      this.subscriptions = opts.subscriptions || {};
      this.onEvent = opts.onEvent || (() => {});
      this.onStatus = opts.onStatus || (() => {});
      this.onReady = opts.onReady || (() => {});
      this.ws = null;
      this.ready = false;
      this.retry = 0;
      this.seq = 0;
    }
    connect() {
      const url = `ws://${this.host}:${this.port}${this.endpoint}`;
      this.onStatus("connecting", url);
      let ws;
      try { ws = new WebSocket(url); } catch (e) { return this._scheduleReconnect(); }
      this.ws = ws;
      this.ready = false;
      let helloTimer = null;
      ws.onopen = () => {
        this.retry = 0;
        // Ältere Streamer.bot-Versionen senden kein "Hello" → nach kurzer Zeit trotzdem abonnieren
        helloTimer = setTimeout(() => { if (!this.ready) this._subscribe(); }, 1500);
      };
      ws.onmessage = (ev) => {
        let msg;
        try { msg = JSON.parse(ev.data); } catch { return; }
        if (msg.request === "Hello") {
          clearTimeout(helloTimer);
          const auth = msg.authentication;
          if (auth && auth.challenge && auth.salt) {
            if (!this.password) { this.onStatus("auth-missing"); return; }
            const secret = sha256b64(this.password + auth.salt);
            const authentication = sha256b64(secret + auth.challenge);
            this._send({ request: "Authenticate", id: "auth", authentication });
          } else {
            this._subscribe();
          }
          return;
        }
        if (msg.id === "auth") {
          if (msg.status === "ok") this._subscribe();
          else this.onStatus("auth-failed", msg.error || "");
          return;
        }
        if (msg.event) { this.onEvent(msg); return; }
        // Rohe Broadcasts (z. B. CPH.WebsocketBroadcastJson) kommen ohne "event"-Hülle an
        if (!msg.id) this.onEvent({ event: { source: "Raw", type: "Broadcast" }, data: msg });
      };
      ws.onclose = () => {
        clearTimeout(helloTimer);
        this.ready = false;
        this.onStatus("disconnected", url);
        this._scheduleReconnect();
      };
      ws.onerror = () => { /* onclose folgt */ };
    }
    _scheduleReconnect() {
      const delay = Math.min(10000, 1000 * Math.pow(1.6, this.retry++));
      setTimeout(() => this.connect(), delay);
    }
    _subscribe() {
      if (this.ready) return;
      // Jede Quelle einzeln abonnieren, damit eine unbekannte Kategorie nicht alles blockiert
      for (const [source, types] of Object.entries(this.subscriptions)) {
        this._send({ request: "Subscribe", id: "sub-" + source, events: { [source]: types } });
      }
      this.ready = true;
      this.onStatus("connected");
      this.onReady();
    }
    _send(obj) {
      if (this.ws && this.ws.readyState === 1) { this.ws.send(JSON.stringify(obj)); return true; }
      return false;
    }
    doAction(name, args) {
      return this._send({ request: "DoAction", id: "act-" + (++this.seq), action: { name }, args: args || {} });
    }
  }

  // ---------- Bus zwischen Overlay und Dock ----------
  const BUS_ACTION = "Subathon Bus";
  const seenBus = new Set();
  const busSenderId = Math.random().toString(36).slice(2, 10);
  function busSend(client, payload) {
    const msg = Object.assign({ subathon: 1, _id: busSenderId + "-" + Date.now() + "-" + Math.random().toString(36).slice(2, 6), _from: busSenderId }, payload);
    return client.doAction(BUS_ACTION, { payload: JSON.stringify(msg) });
  }
  // Sucht in einer Streamer.bot-Nachricht nach einem Bus-Paket (egal über welchen Weg es kam)
  function busExtract(msg) {
    const candidates = [];
    const d = msg && msg.data;
    candidates.push(d);
    if (d && typeof d === "object") {
      candidates.push(d.data, d.payload);
      const args = d.arguments || d.args;
      if (args) candidates.push(args.payload);
    }
    for (let c of candidates) {
      if (typeof c === "string") { try { c = JSON.parse(c); } catch { continue; } }
      if (c && typeof c === "object" && c.subathon === 1 && c._id) {
        if (seenBus.has(c._id)) return null;
        seenBus.add(c._id);
        if (seenBus.size > 500) seenBus.delete(seenBus.values().next().value);
        if (c._from === busSenderId) return null; // eigene Nachricht
        return c;
      }
    }
    return null;
  }

  // ---------- Windows-Programm "Subathon-Tool" ----------
  // Werden die Seiten vom Programm ausgeliefert (http://127.0.0.1:8095/…), läuft der Austausch
  // zwischen Overlay und Dock direkt über das Programm – ohne Streamer.bot-Action.
  async function api(path, body) {
    const opts = body === undefined ? { cache: "no-store" }
      : { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body), keepalive: true };
    const r = await fetch(path, opts);
    if (!r.ok) throw new Error(path + ": HTTP " + r.status);
    return r.json();
  }
  const App = {
    info: null,
    async detect() {
      if (!/^https?:$/.test(location.protocol)) return null;
      // Vom Simulat-Streamer ausgeliefert (/o/…): dort ist /api die Weboberfläche mit Login.
      // Nicht anfragen, sonst zeigt OBS bei jedem Start ein Anmeldefenster.
      if (location.pathname.startsWith("/o/")) return null;
      try {
        const j = await api("/api/info");
        this.info = j && j.app === "subathon-tool" ? j : null;
      } catch { this.info = null; }
      return this.info;
    },
    config() { return api("/api/config"); },
    saveConfig(c) { return api("/api/config", c); },
    state() { return api("/api/state"); },
    saveState(obj) { return api("/api/state", obj).catch(() => {}); },
  };

  // Bus: über das Programm (Server-Sent Events) oder über die Streamer.bot-Action "Subathon Bus"
  class Bus {
    constructor() { this.app = false; this.sb = null; this.handlers = []; this.open = false; this.onOpen = null; }
    useApp() {
      this.app = true;
      const es = new EventSource("/api/bus"); // verbindet sich bei Abbruch selbst neu
      es.onopen = () => { this.open = true; if (this.onOpen) this.onOpen(); };
      es.onerror = () => { this.open = false; };
      es.onmessage = (e) => this.feed({ data: e.data });
    }
    ready() { return this.app ? this.open : !!(this.sb && this.sb.ready); }
    send(payload) {
      if (this.app) {
        const msg = Object.assign({ subathon: 1, _id: busSenderId + "-" + Date.now() + "-" + Math.random().toString(36).slice(2, 6), _from: busSenderId }, payload);
        fetch("/api/bus", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(msg) }).catch(() => {});
        return true;
      }
      return this.sb && this.sb.ready ? busSend(this.sb, payload) : false;
    }
    // true, wenn die Nachricht ein Bus-Paket war
    feed(msg) {
      const p = busExtract(msg);
      if (p) this.handlers.forEach((h) => h(p));
      return !!p;
    }
    on(h) { this.handlers.push(h); }
  }

  // ---------- Sprachen ----------
  // Einstellung "auto" folgt der Sprache des Browsers bzw. von OBS (Deutsch, sonst Englisch).
  const I18N = {
    de: {
      // Overlay
      badgeEnded: "Beendet", badgePaused: "Pause", badgeIdle: "Bereit",
      placeholder: "Gerade kein Subathon",
      anonymous: "Anonym", control: "Steuerung", timer: "Timer",
      evSub: "Sub {tier}", evResub: "Resub {tier}", evGift: "Gift Sub {tier}", evGiftBomb: "{n}× Gift Sub {tier}",
      evBits: "{n} Bits", evFollow: "Follow", evRaid: "Raid mit {n}", evCap: "{what} (Obergrenze erreicht)",
      logStart: "Start", logResume: "Weiter", logPause: "Pause", logAdded: "Zeit hinzugefügt", logRemoved: "Zeit abgezogen",
      logSet: "Zeit gesetzt auf {d}", logHappyOn: "Happy Hour x{f}", logHappyOnFor: "Happy Hour x{f} für {d}", logHappyOff: "Happy Hour aus",
      logSettings: "Einstellungen gespeichert", logReset: "Zurückgesetzt", logPlaceholder: "Platzhalter angezeigt",
      logShown: "Timer eingeblendet", logInvisible: "Overlay ganz ausgeblendet", logVisible: "Overlay wieder eingeblendet",
      logEnded: "Subathon beendet",
      endText: "Danke für diesen Subathon! ❤",
      // Dock
      dockTitle: "Subathon-Steuerung",
      connSb: "Verbinde mit Streamer.bot …", btnStart: "▶ Start / Weiter", btnPause: "❚❚ Pause",
      btnPlaceholder: "Platzhalter zeigen", btnShowTime: "Zeit wieder anzeigen", btnInvisible: "Ganz ausblenden", btnVisible: "Wieder einblenden",
      hAdjust: "Zeit anpassen", durPh: "z. B. 15m, 1h30m, 2:00:00", btnSet: "Setzen",
      hHappy: "Happy Hour", hhDurPh: "Dauer, z. B. 30m (leer = bis aus)", btnHappyOn: "Starten", btnHappyOff: "Beenden",
      hStats: "Statistik", stSubs: "Subs", stGifts: "Gifts", stBits: "Bits", stFollows: "Follows", stRaids: "Raids", stAdded: "durch Events",
      totalSoFar: "Gesamtdauer bisher: {d}", totalMax: " von max. {h} h",
      hLog: "Verlauf", logEmpty: "Noch keine Einträge",
      hSb: "Streamer.bot-Verbindung", sbHost: "Adresse", sbPort: "Port", sbEndpoint: "Endpoint", sbPassword: "Passwort (falls gesetzt)",
      btnSbSave: "Verbindung speichern", sbHint: "Standard in Streamer.bot: 127.0.0.1, Port 8080, Endpoint „/“ (Servers/Clients → WebSocket Server).",
      hSettings: "Einstellungen", cfgLang: "Sprache / Language", langAuto: "Automatisch", cfgStart: "Startzeit (Min.)", cfgMax: "Max. Gesamtdauer (h, 0 = aus)",
      cfgPrime: "Prime-Sub (Min.)", cfgT1: "Tier-1-Sub (Min.)", cfgT2: "Tier-2-Sub (Min.)", cfgT3: "Tier-3-Sub (Min.)",
      cfgGift: "Gift-Faktor", cfgBits: "pro 100 Bits (Min.)", cfgBitsMin: "Bits-Minimum", cfgFollow: "Follow (Min., 0 = aus)",
      cfgRaid: "Raid pro Zuschauer (Min.)", cfgRaidMin: "Raid ab Zuschauern", cfgLow: "Rot ab (Min.)",
      cfgIdle: "Zählen vor Start", cfgPaused: "Zählen in Pause", cfgChat: "Chat-Befehle (!sa)", cfgPlaceholder: "Platzhalter-Text",
      cfgFinale: "Feuerwerk am Ende", cfgEndText: "Dankestext am Ende", btnFinale: "🎆 Finale testen",
      btnSave: "Einstellungen speichern", btnReset: "Timer zurücksetzen", btnResetConfirm: "Wirklich? Nochmal klicken",
      resetHint: "Zurücksetzen stellt den Timer auf die Startzeit und löscht Statistik und Verlauf. Zur Sicherheit zweimal klicken.",
      stIdle: "Bereit – noch nicht gestartet", stRunning: "<b>Läuft</b>", stPaused: "Pausiert", stEnded: "Beendet",
      stInvisible: " · <b>ganz ausgeblendet</b>", stPlaceholder: " · <b>Platzhalter</b>", stHappy: " · Happy Hour x{f}", stHappyLeft: " noch {d}",
      noApp: "Keine Verbindung zum Subathon-Tool", noSb: "Keine Verbindung zu Streamer.bot",
      badDur: "Zeitangabe nicht verstanden (Beispiele: 15m, 1h30m, 2:00:00, 45)", badHhDur: "Dauer nicht verstanden",
      saved: "Gespeichert", savedReconnect: "Gespeichert – Overlay verbindet sich neu", saveFailed: "Speichern fehlgeschlagen",
      appDown: "Subathon-Tool nicht erreichbar – läuft das Programm?", waitOverlayApp: "Warte auf Overlay (Browserquelle in OBS aktiv?) …",
      waitOverlaySb: "Streamer.bot verbunden – warte auf Overlay …", overlayButSb: "Overlay läuft, aber {x}",
      connOk: "Verbunden mit Overlay", connOkApp: "Verbunden mit Overlay und Streamer.bot",
      sbConnecting: "Verbinde mit Streamer.bot …", sbDisconnected: "Streamer.bot nicht erreichbar (WebSocket-Server an?)",
      sbAuthMissing: "Streamer.bot verlangt ein Passwort", sbAuthMissingUrl: "Streamer.bot verlangt ein Passwort (?password=… an die Dock-URL hängen)",
      sbAuthFailed: "Streamer.bot-Passwort falsch",
    },
    en: {
      badgeEnded: "Ended", badgePaused: "Paused", badgeIdle: "Ready",
      placeholder: "No subathon right now",
      anonymous: "Anonymous", control: "Control", timer: "Timer",
      evSub: "Sub {tier}", evResub: "Resub {tier}", evGift: "Gift Sub {tier}", evGiftBomb: "{n}× Gift Sub {tier}",
      evBits: "{n} Bits", evFollow: "Follow", evRaid: "Raid with {n}", evCap: "{what} (limit reached)",
      logStart: "Start", logResume: "Resume", logPause: "Pause", logAdded: "Time added", logRemoved: "Time removed",
      logSet: "Time set to {d}", logHappyOn: "Happy hour x{f}", logHappyOnFor: "Happy hour x{f} for {d}", logHappyOff: "Happy hour off",
      logSettings: "Settings saved", logReset: "Reset", logPlaceholder: "Placeholder shown",
      logShown: "Timer shown", logInvisible: "Overlay hidden completely", logVisible: "Overlay shown again",
      logEnded: "Subathon ended",
      endText: "Thank you for this subathon! ❤",
      dockTitle: "Subathon control",
      connSb: "Connecting to Streamer.bot …", btnStart: "▶ Start / Resume", btnPause: "❚❚ Pause",
      btnPlaceholder: "Show placeholder", btnShowTime: "Show time again", btnInvisible: "Hide completely", btnVisible: "Show again",
      hAdjust: "Adjust time", durPh: "e.g. 15m, 1h30m, 2:00:00", btnSet: "Set",
      hHappy: "Happy hour", hhDurPh: "Duration, e.g. 30m (empty = until off)", btnHappyOn: "Start", btnHappyOff: "Stop",
      hStats: "Statistics", stSubs: "Subs", stGifts: "Gifts", stBits: "Bits", stFollows: "Follows", stRaids: "Raids", stAdded: "from events",
      totalSoFar: "Total so far: {d}", totalMax: " of max. {h} h",
      hLog: "History", logEmpty: "No entries yet",
      hSb: "Streamer.bot connection", sbHost: "Address", sbPort: "Port", sbEndpoint: "Endpoint", sbPassword: "Password (if set)",
      btnSbSave: "Save connection", sbHint: "Streamer.bot default: 127.0.0.1, port 8080, endpoint “/” (Servers/Clients → WebSocket Server).",
      hSettings: "Settings", cfgLang: "Sprache / Language", langAuto: "Automatic", cfgStart: "Start time (min)", cfgMax: "Max. total duration (h, 0 = off)",
      cfgPrime: "Prime sub (min)", cfgT1: "Tier 1 sub (min)", cfgT2: "Tier 2 sub (min)", cfgT3: "Tier 3 sub (min)",
      cfgGift: "Gift factor", cfgBits: "per 100 bits (min)", cfgBitsMin: "Minimum bits", cfgFollow: "Follow (min, 0 = off)",
      cfgRaid: "Raid per viewer (min)", cfgRaidMin: "Raid from viewers", cfgLow: "Red below (min)",
      cfgIdle: "Count before start", cfgPaused: "Count while paused", cfgChat: "Chat commands (!sa)", cfgPlaceholder: "Placeholder text",
      cfgFinale: "Fireworks at the end", cfgEndText: "Thank-you text at the end", btnFinale: "🎆 Test finale",
      btnSave: "Save settings", btnReset: "Reset timer", btnResetConfirm: "Sure? Click again",
      resetHint: "Reset sets the timer back to the start time and clears statistics and history. Click twice to be safe.",
      stIdle: "Ready – not started yet", stRunning: "<b>Running</b>", stPaused: "Paused", stEnded: "Ended",
      stInvisible: " · <b>hidden completely</b>", stPlaceholder: " · <b>placeholder</b>", stHappy: " · Happy hour x{f}", stHappyLeft: " {d} left",
      noApp: "No connection to Subathon-Tool", noSb: "No connection to Streamer.bot",
      badDur: "Time not understood (examples: 15m, 1h30m, 2:00:00, 45)", badHhDur: "Duration not understood",
      saved: "Saved", savedReconnect: "Saved – overlay is reconnecting", saveFailed: "Saving failed",
      appDown: "Subathon-Tool not reachable – is the program running?", waitOverlayApp: "Waiting for overlay (browser source active in OBS?) …",
      waitOverlaySb: "Streamer.bot connected – waiting for overlay …", overlayButSb: "Overlay running, but {x}",
      connOk: "Connected to overlay", connOkApp: "Connected to overlay and Streamer.bot",
      sbConnecting: "Connecting to Streamer.bot …", sbDisconnected: "Streamer.bot not reachable (WebSocket server on?)",
      sbAuthMissing: "Streamer.bot requires a password", sbAuthMissingUrl: "Streamer.bot requires a password (add ?password=… to the dock URL)",
      sbAuthFailed: "Wrong Streamer.bot password",
    },
  };
  function resolveLang(pref) {
    if (pref === "de" || pref === "en") return pref;
    const nav = (navigator.languages && navigator.languages[0]) || navigator.language || "de";
    return /^de\b/i.test(nav) ? "de" : "en";
  }
  function t(lang, key, vars) {
    let s = (I18N[lang] && I18N[lang][key]) ?? I18N.de[key] ?? key;
    if (vars) s = s.replace(/\{(\w+)\}/g, (m, k) => (vars[k] === undefined ? m : tx(lang, vars[k])));
    return s;
  }
  // Text aus dem Verlauf: fertiger Text (ältere Einträge) oder [Schlüssel, Werte]
  function tx(lang, x) {
    if (Array.isArray(x)) return t(lang, x[0], x[1]);
    return x == null ? "" : String(x);
  }
  // Seitentexte mit data-i18n / data-i18n-ph / data-i18n-html übersetzen
  function applyI18n(lang, root) {
    (root || document).querySelectorAll("[data-i18n]").forEach((el) => (el.textContent = t(lang, el.dataset.i18n)));
    (root || document).querySelectorAll("[data-i18n-html]").forEach((el) => (el.innerHTML = t(lang, el.dataset.i18nHtml)));
    (root || document).querySelectorAll("[data-i18n-ph]").forEach((el) => (el.placeholder = t(lang, el.dataset.i18nPh)));
    document.documentElement.lang = lang;
  }
  // Ist der Platzhalter einer der Standardtexte, wird er in der aktuellen Sprache gezeigt
  const DEFAULT_PLACEHOLDERS = ["", "??:??:??", I18N.de.placeholder, I18N.en.placeholder];
  function placeholderText(lang, custom) {
    return DEFAULT_PLACEHOLDERS.includes(custom || "") ? I18N[lang].placeholder : custom;
  }

  // ---------- Zeit-Hilfen ----------
  // Akzeptiert: "10m", "1h30m", "90s", "2h", "1:30:00", "45:00", "5" (= Minuten), "1,5h"
  function parseDuration(input) {
    if (input == null) return null;
    const s = String(input).trim().toLowerCase().replace(",", ".");
    if (!s) return null;
    if (/^\d+(\.\d+)?$/.test(s)) return Math.round(parseFloat(s) * 60000);
    if (/^\d+(:\d{1,2}){1,2}$/.test(s)) {
      const p = s.split(":").map(Number);
      const [h, m, sec] = p.length === 3 ? p : [0, p[0], p[1]];
      return ((h * 60 + m) * 60 + sec) * 1000;
    }
    const re = /(\d+(?:\.\d+)?)\s*(d|h|std|m|min|s|sek|sec)/g;
    let total = 0, matched = "", mm;
    while ((mm = re.exec(s))) {
      const v = parseFloat(mm[1]);
      const unit = { d: 86400, h: 3600, std: 3600, m: 60, min: 60, s: 1, sek: 1, sec: 1 }[mm[2]];
      total += v * unit * 1000;
      matched += mm[0];
    }
    if (!matched || matched.replace(/\s/g, "") !== s.replace(/\s/g, "")) return null;
    return Math.round(total);
  }
  function formatDuration(ms, opts) {
    const neg = ms < 0;
    let t = Math.floor(Math.abs(ms) / 1000);
    const h = Math.floor(t / 3600); t -= h * 3600;
    const m = Math.floor(t / 60); const s = t - m * 60;
    const pad = (x) => String(x).padStart(2, "0");
    const str = (opts && opts.short && h === 0) ? `${m}:${pad(s)}` : `${pad(h)}:${pad(m)}:${pad(s)}`;
    return (neg ? "-" : "") + str;
  }
  function formatAdd(ms) {
    const sign = ms < 0 ? "−" : "+";
    let t = Math.round(Math.abs(ms) / 1000);
    const h = Math.floor(t / 3600); t -= h * 3600;
    const m = Math.floor(t / 60); const s = t - m * 60;
    if (h) return `${sign}${h}:${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
    return `${sign}${m}:${String(s).padStart(2, "0")}`;
  }

  function urlParams() {
    const p = new URLSearchParams(location.search);
    return {
      host: p.get("host") || "127.0.0.1",
      port: parseInt(p.get("port") || "8080", 10),
      endpoint: p.get("endpoint") || "/",
      password: p.get("password") || p.get("passwort") || "",
      fromUrl: p.has("host") || p.has("port") || p.has("password") || p.has("passwort") || p.has("endpoint"),
      raw: p,
    };
  }

  // Streamer.bot-Verbindung: URL-Parameter haben Vorrang, sonst die Einstellungen des Programms
  async function sbSettings(params) {
    if (params.fromUrl || !App.info) return params;
    try {
      const c = await App.config();
      return Object.assign({}, params, {
        host: c.sbHost || params.host,
        port: parseInt(c.sbPort, 10) || params.port,
        endpoint: c.sbEndpoint || params.endpoint,
        password: c.sbPassword || "",
      });
    } catch { return params; }
  }

  global.Subathon = { I18N, resolveLang, t, tx, applyI18n, placeholderText, SBClient, Bus, App, busSend, busExtract, parseDuration, formatDuration, formatAdd, urlParams, sbSettings, sha256b64, BUS_ACTION };
})(window);
