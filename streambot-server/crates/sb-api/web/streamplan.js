// Tab „Streamplan“: der Zeitplan des Twitch-Kanals als Woche, mit Anlegen, Ändern, Absagen und Löschen.
// Gespeichert wird nur bei Twitch (sb-twitch/src/streamplan.rs), hier gibt es keine Kopie.
'use strict';

const ladeStreamplan = (() => {
  const TAG = 86400000;
  const zone = Intl.DateTimeFormat().resolvedOptions().timeZone;
  let montag = null, plan = null, lauf = 0;

  const zwei = n => String(n).padStart(2, '0');
  const datum = d => `${d.getFullYear()}-${zwei(d.getMonth() + 1)}-${zwei(d.getDate())}`;
  const uhr = d => `${zwei(d.getHours())}:${zwei(d.getMinutes())}`;
  // über das Datum rechnen, nicht über Millisekunden: sonst verrutscht es bei der Zeitumstellung
  const plusTage = (d, n) => new Date(d.getFullYear(), d.getMonth(), d.getDate() + n, d.getHours(), d.getMinutes());
  const wochentag = d => (d.getDay() + 6) % 7;   // 0 = Montag
  const heute = () => { const d = new Date(); return new Date(d.getFullYear(), d.getMonth(), d.getDate()); };
  const dieseWoche = () => plusTage(heute(), -wochentag(new Date()));
  const tagName = (i, laenge) => new Date(2024, 0, 1 + i).toLocaleDateString('de-DE', { weekday: laenge });
  const kurz = d => d.toLocaleDateString('de-DE', { day: 'numeric', month: 'short' });
  const lang = d => d.toLocaleDateString('de-DE', { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' });

  const termin = s => ({
    id: s.id, titel: s.title || '', spiel: (s.category && s.category.name) || '', serie: !!s.is_recurring,
    start: new Date(s.start_time), ende: new Date(s.end_time), abgesagt: !!s.canceled_until,
  });
  // Twitch sagt bei einer Serie immer den nächsten Termin ab, egal welcher gemeint ist
  const absagbar = t => !t.serie || t.start - Date.now() < 7 * TAG;

  // ---------- Woche ----------
  function karte(t, i) {
    const vorbei = t.ende < Date.now();
    return `<li class="sp-termin${t.abgesagt ? ' sp-abgesagt' : ''}${vorbei ? ' sp-vorbei' : ''}">
        <span class="sp-zeit">${esc(uhr(t.start))} – ${esc(uhr(t.ende))}</span>
        <b>${esc(t.titel || 'Ohne Titel')}</b>
        ${t.spiel ? `<span>${esc(t.spiel)}</span>` : ''}
        <small class="hinweis">${t.abgesagt ? 'Abgesagt' : t.serie ? 'Jede Woche' : 'Einmalig'}</small>
        ${vorbei ? '' : `<div class="sp-knoepfe"><button class="klein" data-sp-edit="${i}">Bearbeiten</button>
          ${absagbar(t) ? `<button class="klein" data-sp-absage="${i}">${t.abgesagt ? 'Findet statt' : 'Absagen'}</button>` : ''}
          <button class="klein gefahr" data-sp-weg="${i}">Löschen</button></div>`}
      </li>`;
  }

  function zeichne() {
    const { termine, urlaub } = plan;
    $('#sp-woche').textContent = `${kurz(montag)} – ${kurz(plusTage(montag, 6))} ${plusTage(montag, 6).getFullYear()}`;
    $('#sp-zurueck').disabled = montag <= dieseWoche();
    const jetzt = datum(new Date());
    $('#sp-tage').innerHTML = Array.from({ length: 7 }, (_, n) => {
      const d = plusTage(montag, n), tag = datum(d);
      const pause = urlaub && d < urlaub.ende && plusTage(d, 1) > urlaub.start;
      const liste = termine.map((t, i) => datum(t.start) === tag ? karte(t, i) : '').join('');
      return `<section class="sp-tag${tag === jetzt ? ' sp-heute' : ''}">
          <h3>${esc(tagName(n, 'long'))} <span class="hinweis">${esc(kurz(d))}</span></h3>
          ${pause ? '<p class="sp-pause">Streampause</p>' : ''}
          <ul>${liste}</ul>
          ${tag < jetzt ? '' : `<button class="klein sp-plus" data-sp-neu="${tag}" aria-label="Termin am ${esc(lang(d))} anlegen">+ Termin</button>`}
        </section>`;
    }).join('');
    $('#sp-urlaub').textContent = urlaub ? 'Pause ändern' : 'Pause eintragen';

    const tage = $('#sp-tage');
    tage.querySelectorAll('[data-sp-neu]').forEach(b => b.onclick = () => bearbeiten(null, b.dataset.spNeu));
    tage.querySelectorAll('[data-sp-edit]').forEach(b => b.onclick = () => bearbeiten(termine[b.dataset.spEdit]));
    tage.querySelectorAll('[data-sp-absage]').forEach(b => b.onclick = versuch(async () => {
      const t = termine[b.dataset.spAbsage];
      if (!t.abgesagt && !confirm(`Stream am ${lang(t.start)} absagen? Zuschauer sehen ihn bei Twitch dann als abgesagt.`)) return;
      b.disabled = true;
      try { await op('twitch.scheduleCancel', { id: t.id, canceled: !t.abgesagt }); } finally { b.disabled = false; }
      toast(t.abgesagt ? 'Termin findet statt' : 'Termin abgesagt');
      await hole();
    }));
    tage.querySelectorAll('[data-sp-weg]').forEach(b => b.onclick = versuch(async () => {
      const t = termine[b.dataset.spWeg];
      if (!confirm(t.serie ? `Diesen Termin in allen Wochen löschen? Für eine einzelne Woche nimm „Absagen“.` : `Termin am ${lang(t.start)} löschen?`)) return;
      b.disabled = true;
      try { await op('twitch.scheduleDelete', { id: t.id }); } finally { b.disabled = false; }
      toast('Termin gelöscht');
      await hole();
    }));
  }

  function hinweise() {
    const tw = (status.modules && status.modules.twitch) || {}, l = [];
    if ((tw.missingScopes || []).includes('channel:manage:schedule'))
      l.push('<div class="ue-hinweis"><span>Zum Ändern fehlt noch das Recht „Streamplan verwalten“. Melde deinen Kanal in der <a href="#uebersicht">Übersicht</a> einmal neu an.</span></div>');
    if (plan && plan.urlaub)
      l.push(`<div class="ue-hinweis">Pause von ${esc(lang(plan.urlaub.start))} bis ${esc(lang(new Date(plan.urlaub.ende - 1000)))}</div>`);
    $('#sp-hinweise').innerHTML = l.join('');
  }

  async function hole() {
    const ich = ++lauf;
    let r;
    try {
      r = await op('twitch.schedule', { from: montag.toISOString(), to: plusTage(montag, 7).toISOString() });
    } catch (e) {
      if (ich !== lauf) return;
      plan = null;
      $('#sp-plan').hidden = true;
      $('#sp-hinweise').innerHTML = `<p class="hinweis">${/nicht verbunden/.test(e.message)
        ? 'Verbinde zuerst deinen Twitch-Kanal in der <a href="#uebersicht">Übersicht</a>.' : esc(e.message)}</p>`;
      return;
    }
    if (ich !== lauf) return;
    const u = r.vacation;
    plan = {
      termine: r.segments.map(termin).sort((a, b) => a.start - b.start),
      urlaub: u && new Date(u.end_time) > Date.now() ? { start: new Date(u.start_time), ende: new Date(u.end_time) } : null,
      einzeln: r.singleAllowed,
    };
    $('#sp-plan').hidden = false;
    hinweise();
    zeichne();
  }

  // ---------- Dialoge ----------
  // Bleibt bei einem Fehler offen, damit die Eingaben nicht verloren gehen
  function fenster(inhalt, speichern) {
    const d = document.createElement('dialog');
    d.innerHTML = `<form>${inhalt}<div class="knoepfe sp-ende"><button class="primaer">Speichern</button><button type="button" data-zu>Abbrechen</button></div></form>`;
    document.body.append(d);
    d.onclose = () => d.remove();
    d.querySelector('[data-zu]').onclick = () => d.close();
    const f = d.querySelector('form'), knopf = d.querySelector('.primaer');
    f.onsubmit = versuch(async ev => {
      ev.preventDefault();
      knopf.disabled = true;
      try { await speichern(f, d); } finally { knopf.disabled = false; }
    });
    d.showModal();
    return f;
  }

  // Nächster Zeitpunkt in der Zukunft an diesem Wochentag
  function naechster(tag, zeit) {
    const [h, m] = zeit.split(':').map(Number), n = new Date();
    const d = new Date(n.getFullYear(), n.getMonth(), n.getDate() + (tag - wochentag(n) + 7) % 7, h, m);
    return d > n ? d : plusTage(d, 7);
  }
  const minuten = zeit => { const [h, m] = zeit.split(':').map(Number); return h * 60 + m; };

  function bearbeiten(t, tag) {
    const start = t ? t.start : new Date((tag || datum(new Date())) + 'T20:00');
    const wt = wochentag(start), serie = t ? t.serie : true;
    const f = fenster(`<h2>${t ? 'Termin bearbeiten' : 'Neuer Termin'}</h2>
      <div class="formular">
        <label>Titel <input name="titel" maxlength="140" autocomplete="off" value="${esc(t ? t.titel : '')}"></label>
        <label>Kategorie <input name="spiel" list="sp-spiele" autocomplete="off" placeholder="z. B. Minecraft oder Just Chatting" value="${esc(t ? t.spiel : '')}"></label>
        <datalist id="sp-spiele"></datalist>
        ${t ? '' : `<label>Wiederholung <select name="art"><option value="serie">Jede Woche</option><option value="einmal" ${plan.einzeln ? '' : 'disabled'}>Einmalig</option></select></label>
          ${plan.einzeln ? '' : '<p class="hinweis">Einmalige Termine erlaubt Twitch nur Affiliates und Partnern.</p>'}`}
        <fieldset class="sp-wochentage" data-art="serie"><legend>${t ? 'Wochentag' : 'Wochentage'}</legend>
          ${Array.from({ length: 7 }, (_, i) => `<label><input type="${t ? 'radio' : 'checkbox'}" name="tag" value="${i}" ${i === wt ? 'checked' : ''}> ${esc(tagName(i, 'short'))}</label>`).join('')}
        </fieldset>
        <label data-art="einmal">Datum <input name="datum" type="date" min="${datum(new Date())}" value="${datum(start)}"></label>
        <div class="sp-von-bis">
          <label>Von <input name="von" type="time" required value="${uhr(start)}"></label>
          <label>Bis <input name="bis" type="time" required value="${t ? uhr(t.ende) : '23:00'}"></label>
        </div>
        ${t && t.serie ? '<p class="hinweis">Die Änderung gilt für alle Wochen.</p>' : ''}
      </div>`, async (f, d) => {
      const e = f.elements, istSerie = t ? t.serie : e.art.value === 'serie';
      const tage = [...f.querySelectorAll('[name=tag]:checked')].map(x => Number(x.value));
      const dauer = (minuten(e.bis.value) - minuten(e.von.value) + 1440) % 1440;
      if (istSerie && !tage.length) throw new Error('Wähle mindestens einen Wochentag');
      if (!istSerie && !e.datum.value) throw new Error('Das Datum fehlt');
      if (dauer < 30 || dauer > 1380) throw new Error('Ein Termin dauert mindestens 30 Minuten und höchstens 23 Stunden');
      const titel = e.titel.value.trim(), spiel = e.spiel.value.trim();
      const beginn = istSerie ? null : new Date(`${e.datum.value}T${e.von.value}`);
      if (t) {
        const p = { id: t.id };
        if (titel !== t.titel) p.title = titel;
        if (spiel !== t.spiel) p.category = spiel;
        if (dauer !== Math.round((t.ende - t.start) / 60000)) p.duration = dauer;
        if (istSerie ? tage[0] !== wt || e.von.value !== uhr(t.start) : +beginn !== +t.start)
          Object.assign(p, { start: (beginn || naechster(tage[0], e.von.value)).toISOString(), timezone: zone });
        try {
          if (Object.keys(p).length > 1) await op('twitch.scheduleUpdate', p);
        } catch (err) {
          // Nach einem abgelehnten Verschieben steht die Serie wieder im Plan, aber mit neuer Kennung
          await hole();
          const wieder = plan && plan.termine.find(x => x.serie === t.serie && +x.start === +t.start && x.titel === t.titel);
          if (wieder) t.id = wieder.id;
          throw err;
        }
      } else {
        for (const [i, x] of (istSerie ? tage : [null]).entries()) {
          try {
            await op('twitch.scheduleAdd', { title: titel, category: spiel, duration: dauer, timezone: zone, recurring: istSerie, start: (beginn || naechster(x, e.von.value)).toISOString() });
          } catch (err) {
            // schon angelegte Tage abwählen, damit ein zweiter Versuch sie nicht doppelt anlegt
            if (i) { tage.slice(0, i).forEach(n => { f.querySelector(`[name=tag][value="${n}"]`).checked = false; }); await hole(); }
            throw istSerie && tage.length > 1 ? new Error(`${tagName(x, 'long')}: ${err.message}`) : err;
          }
        }
      }
      d.close();
      toast('Streamplan gespeichert');
      // einmalige Termine liegen oft in einer anderen Woche: gleich dorthin
      if (beginn) montag = plusTage(new Date(beginn.getFullYear(), beginn.getMonth(), beginn.getDate()), -wochentag(beginn));
      await hole();
    });
    const zeigeArt = () => {
      const art = f.elements.art ? f.elements.art.value : serie ? 'serie' : 'einmal';
      f.querySelectorAll('[data-art]').forEach(x => { x.hidden = x.dataset.art !== art; });
    };
    if (f.elements.art) f.elements.art.onchange = zeigeArt;
    zeigeArt();
    let suche;
    f.elements.spiel.oninput = () => {
      clearTimeout(suche);
      const q = f.elements.spiel.value.trim();
      if (q.length < 2) return;
      suche = setTimeout(async () => {
        const namen = await op('twitch.searchCategories', { query: q }).catch(() => []);
        f.querySelector('datalist').innerHTML = namen.map(n => `<option value="${esc(n)}">`).join('');
      }, 350);
    };
  }

  function pause() {
    const u = plan.urlaub;
    const f = fenster(`<h2>Pause im Streamplan</h2>
      <p class="hinweis">Bei Twitch steht dann, dass du in dieser Zeit nicht streamst. Deine Termine bleiben erhalten.</p>
      <div class="formular sp-von-bis">
        <label>Erster Tag <input name="von" type="date" required value="${datum(u ? u.start : new Date())}"></label>
        <label>Letzter Tag <input name="bis" type="date" required value="${datum(u ? new Date(u.ende - 1000) : plusTage(new Date(), 7))}"></label>
      </div>`, async (f, d) => {
      const von = new Date(f.elements.von.value + 'T00:00'), bis = plusTage(new Date(f.elements.bis.value + 'T00:00'), 1);
      if (bis <= von) throw new Error('Der letzte Tag liegt vor dem ersten');
      await op('twitch.scheduleVacation', { from: von.toISOString(), to: bis.toISOString(), timezone: zone });
      d.close();
      toast('Pause eingetragen');
      await hole();
    });
    if (!u) return;
    const weg = document.createElement('button');
    weg.type = 'button'; weg.className = 'gefahr rechts'; weg.textContent = 'Pause beenden';
    weg.onclick = versuch(async () => {
      await op('twitch.scheduleVacation', { enabled: false });
      f.closest('dialog').close();
      toast('Pause beendet');
      await hole();
    });
    f.querySelector('.sp-ende').append(weg);
  }

  // erst beim ersten Öffnen: app.js wird nach dieser Datei geladen
  function einrichten() {
    if (montag) return;
    montag = dieseWoche();
    const woche = n => versuch(async () => { montag = n ? plusTage(montag, n) : dieseWoche(); await hole(); });
    $('#sp-zurueck').onclick = woche(-7);
    $('#sp-heute').onclick = woche(0);
    $('#sp-weiter').onclick = woche(7);
    $('#sp-neu').onclick = () => bearbeiten(null);
    $('#sp-urlaub').onclick = pause;
  }

  return async () => { einrichten(); await hole(); };
})();
