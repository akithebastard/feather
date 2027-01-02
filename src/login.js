// Tells Feather when a login field is clicked and what was sent with a login, and fills in what the user picked.
(() => {
  const bridge = window.chrome && chrome.webview; if (!bridge) return; const sub = self !== top;
  // Most frames are ads and never touched: those cost nothing but this line. A frame without a site of its own gets no logins.
  let on = false; const start = () => { if (on) return; on = true;
  const post = bridge.postMessage.bind(bridge), say = (...a) => post('W|' + a.join('\x1f')), secrets = new WeakSet(); let cur = null, open = false, armed = false;
  const all = (root = document, out = []) => { for (const e of root.querySelectorAll('*')) { if (e.tagName === 'INPUT') out.push(e); if (e.shadowRoot) all(e.shadowRoot, out); } return out; };
  const shown = e => { const r = e.getBoundingClientRect(); return r.width > 20 && r.height > 8 && !e.disabled && getComputedStyle(e).visibility !== 'hidden'; };
  const secret = e => e.type === 'password' || secrets.has(e), texty = e => !secret(e) && /^(text|email|tel)$/.test(e.type), names = e => [e.autocomplete, e.name, e.id, e.placeholder, e.ariaLabel].join(' ');
  const isUser = e => texty(e) && (e.type === 'email' || (/user|e-?mail|login|identifier|account/i.test(names(e)) && !/search/i.test(names(e))));
  const userFor = p => { const l = all(), before = l.slice(0, l.indexOf(p)).filter(e => texty(e) && shown(e) && (!p.form || !e.form || e.form === p.form)); return before.filter(isUser).pop() || before.pop(); };
  const ask = (e, at) => {
    if (sub && at.clientX === undefined) return; // it has no place for the list without the mouse
    if (e.type === 'password') { secrets.add(e); armed = true; } const kind = e.type === 'password' ? (e.autocomplete === 'new-password' ? 'n' : 'p') : isUser(e) ? 'u' : ''; if (!kind || e.readOnly || !shown(e)) return hide();
    cur = e; open = true; const r = e.getBoundingClientRect(), d = devicePixelRatio, x = sub ? at.clientX : 0, y = sub ? at.clientY : 0; say('ask', kind, Math.round((r.left - x) * d), Math.round((r.bottom - y) * d), Math.round(r.width * d));
  };
  const hide = () => { if (open) { open = false; say('hide'); } }, input = e => { const t = e.composedPath()[0]; return t && t.tagName === 'INPUT' ? t : null; };
  const send = () => {
    if (!armed) return; const l = all().filter(e => secret(e) && e.value && shown(e)); if (!l.length) return;
    const p = l.length > 1 ? l.find(e => e.autocomplete === 'new-password') || (l.length > 2 || l[0].value === l[1].value ? l[l.length - 1] : l[0]) : l[0];
    const user = userFor(l[0])?.value || all().find(e => !shown(e) && !secret(e) && /@/.test(e.value) && /mail|user|ident/i.test(names(e)))?.value || ''; say('login', user, p.value);
  };
  addEventListener('pointerup', e => { if (e.isTrusted) { const i = input(e); i ? ask(i, e) : hide(); } }, true);
  addEventListener('focusin', e => { const i = input(e); if (e.isTrusted && i && navigator.userActivation.isActive) ask(i, e); }, true);
  addEventListener('input', e => { const i = input(e); if (i && secret(i)) { armed = true; secrets.add(i); } if (e.isTrusted) hide(); }, true);
  addEventListener('change', e => { const i = input(e); if (i && i.value && isUser(i)) say('user', i.value); }, true);
  for (const e of ['focusout', 'scroll', 'resize']) addEventListener(e, hide, true);
  addEventListener('submit', send, true); addEventListener('keydown', e => { if (e.isTrusted && e.key === 'Enter' && input(e)) { const i = input(e); if (isUser(i) && i.value) say('user', i.value); send(); } }, true);
  addEventListener('click', e => { if (e.isTrusted && e.composedPath().some(n => n.matches?.('button,[role=button],input[type=submit],input[type=image],a'))) send(); }, true);
  const put = (e, v) => { Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(e, v); for (const t of ['input', 'change']) e.dispatchEvent(new Event(t, { bubbles: true, composed: true })); };
  Object.defineProperty(window, Symbol.for('wl'), { value: {
    fill(kind, user, pass) {
      const c = cur; if (!c || !c.isConnected) return; armed = true; open = false; if (kind === 'e') return put(c, user);
      if (kind === 'n') { for (const e of all()) if (e === c || (e.type === 'password' && shown(e) && !e.value)) { secrets.add(e); put(e, pass); } return; }
      if (secret(c)) { const w = userFor(c); if (w && !w.readOnly && user) put(w, user); put(c, pass); } else { put(c, user); const l = all(), n = l.slice(l.indexOf(c) + 1).find(e => e.type === 'password' && shown(e)); if (n) { secrets.add(n); put(n, pass); } }
    },
    waiting: () => all().some(e => secret(e) && e.value && shown(e)) } });
  };
  if (!sub) start(); else { if (self.origin !== 'null') for (const e of ['pointerdown', 'keydown']) addEventListener(e, start, { capture: true, once: true }); return; }
  try { new PerformanceObserver((l, o) => { if (l.getEntriesByName('first-contentful-paint').length) { o.disconnect(); post('V'); } }).observe({ type: 'paint', buffered: true }); } catch (e) {}
  // A link about to open in a new tab: Feather gets one ready.
  const link = e => e.composedPath().find(x => x.tagName === 'A' && x.href); let wait = 0;
  addEventListener('pointerover', e => { clearTimeout(wait); const a = link(e); if (a && a.target && !/^_(self|top|parent)$/i.test(a.target)) wait = setTimeout(post, 40, 'S'); }, { capture: true, passive: true });
  addEventListener('pointerdown', e => { if (link(e) && (e.button === 1 || e.ctrlKey || e.metaKey)) post('S'); }, { capture: true, passive: true });
})();
