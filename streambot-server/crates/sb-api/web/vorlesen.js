// Seite „Vorlesen“: Chat oder Ereignisse als Sprache, hörbar nur für den Streamer. Ausgewählt und
// gesprochen wird auf dem Server (sb-community/src/vorlesen.rs), abgespielt von vorlesen.html.
'use strict';

const ladeVorlesen = (() => {
  const QUELLE = 'Vorlesen (nur ich)', NUR_MONITOR = 'OBS_MONITORING_TYPE_MONITOR_ONLY';
  const MODI = [['aus', 'Aus'], ['chat', 'Ganzer Chat'], ['ereignisse', 'Nur Ereignisse']];
  const MODUS_TEXT = {
    aus: 'Es wird nichts vorgelesen.',
    chat: 'Du hörst jede Chatnachricht und die Ereignisse, die unten angehakt sind.',
    ereignisse: 'Du hörst nur die Ereignisse, die unten angehakt sind. Der Chat bleibt still.',
  };
  const ARTEN = { follow: 'Follows', sub: 'Neue Abos', resub: 'Verlängerte Abos', geschenkt: 'Verschenkte Abos', bits: 'Bits', spende: 'Spenden', punkte: 'Kanalpunkte', raid: 'Raids' };
  // Damit nimmt OBS auf, was aus dem Rechner kommt
  const DESKTOP = ['wasapi_output_capture', 'pulse_output_capture', 'coreaudio_output_capture', 'sck_audio_capture'];
  let d = null, uhr = null;

  const offen = () => $('#vorlesen').classList.contains('aktiv');
  const gewaehlt = () => d.stimmen.find(s => s.id === $('#vl-stimme').value);

  function kopf() {
    const m = d.einst.modus;
    $('#vl-modus').innerHTML = MODI.map(([id, name]) => `<button type="button" data-modus="${id}" class="${id === m ? 'aktiv' : ''}" aria-pressed="${id === m}">${name}</button>`).join('');
    $('#vl-modus').querySelectorAll('button').forEach(b => b.onclick = versuch(async () => {
      d.einst = await op('vorlesen.einstellen', { modus: b.dataset.modus });
      kopf();
    }));
    $('#vl-modus-text').textContent = MODUS_TEXT[m];
  }

  function stimmeZeigen() {
    const s = gewaehlt(), l = d.laedt;
    $('#vl-laden').hidden = s.installiert;
    $('#vl-laden').disabled = !!l || !d.moeglich;
    $('#vl-laden').textContent = l ? `Wird geladen: ${l.prozent} %` : `Stimme installieren (${s.mb} MB)`;
    $('#vl-probe').hidden = !s.installiert;
    $('#vl-stimm-text').textContent = !d.moeglich ? 'Für diesen Rechner gibt es das Sprachprogramm leider nicht.'
      : s.installiert ? 'Die Stimme läuft auf deinem Server. Es geht kein Text an einen Dienst.'
        : 'Der Server lädt die freie Stimme einmal herunter und spricht danach selbst, ohne Dienst und ohne Konto.';
  }

  // solange etwas lädt, den Stand jede Sekunde holen
  function verfolgen() {
    clearTimeout(uhr);
    if (!d.laedt || !offen()) return;
    uhr = setTimeout(versuch(async () => {
      const n = await op('vorlesen.stand');
      Object.assign(d, { laedt: n.laedt, stimmen: n.stimmen });
      stimmeZeigen();
      verfolgen();
    }), 1000);
  }

  function formular() {
    const e = d.einst, f = $('#vl-form').elements;
    $('#vl-arten').innerHTML = d.arten.map(a => `<label class="check"><input type="checkbox" name="art" value="${a}" ${e.arten.includes(a) ? 'checked' : ''}> ${ARTEN[a]}</label>`).join('');
    $('#vl-stimme').innerHTML = d.stimmen.map(s => `<option value="${esc(s.id)}">${esc(s.name)}</option>`).join('');
    f.stimme.value = e.stimme;
    f.tempo.value = e.tempo;
    f.lautstaerke.value = e.lautstaerke;
    f.namen.checked = e.namen;
    f.hoechstens.value = e.hoechstens;
    f.auslassen.value = e.auslassen.join('\n');
    stimmeZeigen();
  }

  // ---------- OBS ----------
  // Die Quelle an ihrer Adresse erkennen, damit sie in OBS umbenannt werden darf
  async function obsQuelle() {
    const { inputs } = await dnObs('GetInputList');
    for (const i of inputs.filter(x => x.inputKind === 'browser_source')) {
      const { inputSettings } = await dnObs('GetInputSettings', { inputName: i.inputName });
      if (/\/vorlesen\.html(\?|$)/.test(inputSettings.url || '')) return { name: i.inputName, einst: inputSettings, inputs };
    }
    return { name: '', inputs };
  }

  async function obsStand() {
    const q = await obsQuelle();
    const { scenes } = await dnObs('GetSceneList');
    const r = { name: q.name, fehlt: [], nurIch: false, desktop: [] };
    for (const i of q.inputs.filter(x => DESKTOP.includes(x.inputKind)))
      if (!(await dnObs('GetInputMute', { inputName: i.inputName })).inputMuted) r.desktop.push(i.inputName);
    if (!q.name) return r;
    const da = (await dnObsStellen({ quelle: q.name })).map(s => s.sceneName);
    r.fehlt = scenes.map(s => s.sceneName).filter(n => !da.includes(n));
    r.nurIch = q.einst.reroute_audio === true && (await dnObs('GetInputAudioMonitorType', { inputName: q.name })).monitorType === NUR_MONITOR;
    return r;
  }

  // Legt die Quelle an oder bringt sie in Ordnung. Sichtbar wird sie erst, wenn OBS sie auf
  // „Nur Monitor“ gestellt hat, vorher könnte ihr Ton in den Stream geraten.
  async function obsEinrichten() {
    const q = await obsQuelle();
    const inputSettings = { url: overlayUrl('vorlesen.html'), width: 100, height: 100, reroute_audio: true, shutdown: false, restart_when_active: false };
    const { scenes, currentProgramSceneName } = await dnObs('GetSceneList');
    const name = q.name || QUELLE;
    const nurIch = () => dnObs('SetInputAudioMonitorType', { inputName: name, monitorType: NUR_MONITOR });
    if (q.name) {
      await nurIch();
      await dnObs('SetInputSettings', { inputName: name, inputSettings });
    } else {
      const sceneName = currentProgramSceneName || scenes[0].sceneName;
      const { sceneItemId } = await dnObs('CreateInput', { sceneName, inputName: name, inputKind: 'browser_source', inputSettings, sceneItemEnabled: false });
      try { await nurIch(); } catch (e) {
        await dnObs('RemoveInput', { inputName: name }).catch(() => {});
        throw e;
      }
      await dnObs('SetSceneItemEnabled', { sceneName, sceneItemId, sceneItemEnabled: true });
    }
    // OBS spielt den Ton einer Quelle nur, solange sie in der laufenden Szene liegt
    const da = (await dnObsStellen({ quelle: name })).map(s => s.sceneName);
    for (const { sceneName } of scenes) if (!da.includes(sceneName)) await dnObs('CreateSceneItem', { sceneName, sourceName: name, sceneItemEnabled: true });
  }

  async function obsZeigen() {
    const box = $('#vl-obs');
    if (!asModul('obs').connected) {
      box.innerHTML = asStandZeile('', 'OBS ist gerade nicht verbunden. Öffne OBS und lade diese Seite neu.');
      return;
    }
    const s = await obsStand();
    const gut = s.name && s.nurIch && !s.fehlt.length;
    box.innerHTML = (!s.name ? asStandZeile('', 'In OBS ist noch nichts eingerichtet.')
      : !s.nurIch ? asStandZeile('schlecht', `Achtung: Die Quelle <b>${esc(s.name)}</b> steht in OBS nicht auf „Nur Monitor“. Deine Zuschauer hören sie mit.`)
        : asStandZeile('gut', `Die Quelle <b>${esc(s.name)}</b> steht auf „Nur Monitor“: OBS spielt sie dir vor, schickt sie aber nicht in den Stream.`))
      + (s.name && s.fehlt.length ? asStandZeile('schlecht', `In diesen Szenen fehlt sie, dort hörst du nichts: <b>${s.fehlt.map(esc).join(', ')}</b>`) : '')
      + (s.desktop.length ? asStandZeile('schlecht', `OBS nimmt auch den Ton deines Rechners auf (<b>${s.desktop.map(esc).join(', ')}</b>). Kommt das Vorlesen aus demselben Gerät, hören es deine Zuschauer doch. Stell in OBS unter Einstellungen → Audio → Erweitert als Monitoring-Gerät ein anderes ein, zum Beispiel deine Kopfhörer.`) : '')
      + (gut ? '' : `<div class="knoepfe"><button type="button" class="primaer" id="vl-obs-los">${s.name ? 'In OBS in Ordnung bringen' : 'In OBS einrichten'}</button></div>`);
    const los = $('#vl-obs-los');
    if (los) los.onclick = versuch(async () => {
      los.disabled = true;
      try { await obsEinrichten(); toast('In OBS eingerichtet'); } finally { await obsZeigen(); }
    });
  }

  // ---------- Knöpfe ----------
  $('#vl-stimme').onchange = () => stimmeZeigen();
  $('#vl-laden').onclick = versuch(async () => {
    const s = gewaehlt(), fertig = op('vorlesen.installieren', { stimme: s.id });
    d.laedt = { stimme: s.id, prozent: 0 };
    stimmeZeigen();
    verfolgen();
    try { await fertig; toast(`${s.name} ist installiert`); } finally {
      const n = await op('vorlesen.stand');
      Object.assign(d, { laedt: n.laedt, stimmen: n.stimmen });
      stimmeZeigen();
    }
  });
  let probe = null;
  $('#vl-probe').onclick = versuch(async () => {
    const f = $('#vl-form').elements, b = $('#vl-probe');
    b.disabled = true;
    try {
      const text = f.stimme.value.startsWith('en') ? 'Hello! This is what your chat will sound like.' : 'Hallo! So klingt es, wenn ich dir deinen Chat vorlese.';
      const { wav } = await op('vorlesen.hoerprobe', { text, stimme: f.stimme.value, tempo: Number(f.tempo.value) });
      if (probe) probe.pause();
      probe = new Audio('data:audio/wav;base64,' + wav);
      probe.volume = Number(f.lautstaerke.value) / 100;
      await probe.play();
    } finally { b.disabled = false; }
  });
  $('#vl-form').onsubmit = versuch(async ev => {
    ev.preventDefault();
    const f = ev.target.elements;
    d.einst = await op('vorlesen.einstellen', {
      arten: [...ev.target.querySelectorAll('[name=art]:checked')].map(x => x.value),
      stimme: f.stimme.value, tempo: Number(f.tempo.value), lautstaerke: Number(f.lautstaerke.value),
      namen: f.namen.checked, hoechstens: Number(f.hoechstens.value) || 200,
      auslassen: f.auslassen.value.split('\n').map(x => x.trim()).filter(Boolean),
    });
    toast('Gespeichert');
  });
  $('#vl-test').onclick = versuch(async () => {
    const { hoerer } = await op('vorlesen.sagen', { text: d.einst.stimme.startsWith('en') ? 'This is a test. Only you can hear me.' : 'Das ist ein Test. Mich hörst nur du.' });
    if (!hoerer) throw new Error('Gerade hört niemand zu. Richte es zuerst in OBS ein oder öffne die Vorlese-Seite im Browser.');
    toast('Test wird vorgelesen');
  });
  $('#vl-stopp').onclick = versuch(async () => { await op('vorlesen.stopp'); toast('Ansage abgebrochen'); });
  $('#vl-kopieren').onclick = versuch(async () => { await kopieren(overlayUrl('vorlesen.html')); toast('Adresse kopiert'); });

  return async () => {
    d = await op('vorlesen.stand');
    kopf();
    formular();
    verfolgen();
    $('#vl-seite').href = overlayUrl('vorlesen.html');
    await obsZeigen();
  };
})();
