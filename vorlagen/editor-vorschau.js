function inhaltMessen(f) {
  try {
    const doc = f.contentDocument, win = doc.defaultView;
    const sichtbar = el => {
      for (let x = el; x && x !== doc.body; x = x.parentElement) {
        const cs = win.getComputedStyle(x);
        if (cs.display === 'none' || cs.visibility === 'hidden' || Number(cs.opacity) < 0.05) return false;
      }
      return true;
    };
    let l = Infinity, t = Infinity, r = -Infinity, b = -Infinity;
    for (const el of doc.body.querySelectorAll('*')) {
      if (['SCRIPT', 'STYLE', 'AUDIO', 'LINK'].includes(el.tagName)) continue;
      const q = el.getBoundingClientRect();
      if (q.width < 2 || q.height < 2 || (q.width > 1900 && q.height > 1060)) continue;
      if (q.right < 0 || q.bottom < 0 || q.left > 1920 || q.top > 1080 || !sichtbar(el)) continue;
      l = Math.min(l, q.left); t = Math.min(t, q.top); r = Math.max(r, q.right); b = Math.max(b, q.bottom);
    }
    if (!isFinite(l)) return null;
    return { l: Math.max(0, l), t: Math.max(0, t), r: Math.min(1920, r), b: Math.min(1080, b) };
  } catch { return null; }
}
let zoomBox = null, messTimer = null;
// Nach dem Abspielen ein paar Sekunden messen; der Ausschnitt wächst mit (Animationen), springt aber nicht hin und her.
function zoomMessen() {
  clearInterval(messTimer);
  let neu = null, n = 0;
  messTimer = setInterval(() => {
    const q = inhaltMessen(iframe);
    if (q) {
      neu = neu ? { l: Math.min(neu.l, q.l), t: Math.min(neu.t, q.t), r: Math.max(neu.r, q.r), b: Math.max(neu.b, q.b) } : q;
      const alt = zoomBox;
      if (!alt || ['l', 't', 'r', 'b'].some(k => Math.abs(alt[k] - neu[k]) > 4)) { zoomBox = neu; skaliere(); }
    }
    if (++n > 30) clearInterval(messTimer);
  }, 200);
}
function skaliere() {
  const wrap = $('vwrap'), W = wrap.clientWidth;
  let s = W / 1920, tx = 0, ty = 0, H = W / 16 * 9;
  if ($('vZoom').checked && zoomBox) {
    const rand = 40;
    const bw = zoomBox.r - zoomBox.l + 2 * rand, bh = zoomBox.b - zoomBox.t + 2 * rand;
    s = Math.min(W / bw, Math.max(180, innerHeight * 0.5) / bh, 1);
    H = Math.ceil(bh * s);
    tx = (W - (zoomBox.r - zoomBox.l) * s) / 2 - zoomBox.l * s;
    ty = rand * s - zoomBox.t * s;
  }
  wrap.style.height = H + 'px';
  const t = `translate(${tx}px, ${ty}px) scale(${s})`;
  wrap.querySelectorAll('iframe').forEach(f => f.style.transform = t);
}
