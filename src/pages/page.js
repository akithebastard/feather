const say = (k, v = '') => chrome.webview.postMessage(K + '|' + k + '=' + v), $ = (q, e = document) => [...e.querySelectorAll(q)], el = (t, c, s) => { const e = document.createElement(t); if (c) e.className = c; if (s !== undefined) e.textContent = s; return e; };
const urls = {}, pic = host => { if (!(host in ICONS)) return null; return urls[host] ??= URL.createObjectURL(new Blob([Uint8Array.from(ICONS[host].match(/../g), h => parseInt(h, 16))])); };
for (const e of $('.ic[data-h]')) { const u = pic(e.dataset.h); if (u) { const i = el('img'); i.src = u; i.alt = ''; e.replaceChildren(i); } }
$('button[data-k]').forEach(b => b.addEventListener('click', e => { e.preventDefault(); if (b.dataset.gone) { const c = b.closest('.card'); b.closest('.r').remove(); if (c && !c.querySelector('.r')) { c.previousElementSibling?.matches('h2') && c.previousElementSibling.remove(); c.remove(); } } say(b.dataset.k, b.dataset.v || ''); for (const k of ['theme', 'accent', 'youtube']) if (b.dataset.k === k) $(`[data-k=${k}]`).forEach(x => x.setAttribute('aria-pressed', x === b)); }));
{ // Brightness: the slider follows the chosen theme
  const b = document.getElementById('bright'), all = Object.fromEntries((b?.dataset.all || '').split(',').filter(Boolean).map(x => x.split('='))), on = () => $('[data-k=theme]').find(x => x.getAttribute('aria-pressed') === 'true')?.dataset.v || 'Picture'; let wait = 0;
  const show = () => { b.value = all[on()] || 0; }, send = () => { clearTimeout(wait); wait = 0; all[on()] = b.value; say('bright', `${on()}=${b.value}`); };
  if (b) { show(); b.addEventListener('input', () => { wait ||= setTimeout(send, 90); }); b.addEventListener('change', send); b.addEventListener('dblclick', () => { b.value = 0; send(); }); $('[data-k=theme]').forEach(x => x.addEventListener('click', show)); document.getElementById('tint')?.addEventListener('change', () => { $('[data-k=theme]').forEach(x => x.setAttribute('aria-pressed', false)); show(); }); }
}
$('select[data-k],input[data-k]').forEach(i => i.oninput = () => say(i.dataset.k, i.type === 'checkbox' ? +i.checked : i.value));
const find = $('.search')[0]; if (find) find.oninput = () => { const w = find.value.toLowerCase().split(/\s+/).filter(Boolean); for (const r of $('.list>.r')) r.hidden = !w.every(x => (r.dataset.q || r.textContent).toLowerCase().includes(x)); for (const c of $('.list')) { c.hidden = !$('.r:not([hidden])', c).length; if (c.previousElementSibling?.matches('h2')) c.previousElementSibling.hidden = c.hidden; } };
// History: one card for each day.
const days = document.getElementById('days'); if (days) {
  const name = d => { const n = new Date, y = new Date(n.getFullYear(), n.getMonth(), n.getDate() - 1), s = d.toDateString(); return s === n.toDateString() ? 'Today' : s === y.toDateString() ? 'Yesterday' : d.toLocaleDateString(undefined, { weekday: 'long', day: 'numeric', month: 'long', ...(d.getFullYear() === n.getFullYear() ? {} : { year: 'numeric' }) }); };
  let last = '', card, seen; const rows = $('.r', days); days.replaceChildren(); for (const r of rows) { const d = new Date(r.dataset.t * 1000), s = r.dataset.t > 0 ? name(d) : 'Earlier'; if (s !== last) { last = s; seen = new Set; card = el('div', 'card list'); days.append(el('h2', '', s), card); } if (seen.has(r.href)) continue; seen.add(r.href); r.querySelector('.when').textContent = r.dataset.t > 0 ? d.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' }) : ''; card.append(r); }
}
// Settings: one category at a time.
const tabs = $('.set nav button'); tabs.forEach((b, i) => b.onclick = () => { tabs.forEach((x, k) => { x.setAttribute('aria-current', k === i); $('.set section')[k].hidden = k !== i; }); scrollTo(0, 0); });
// The first start: one question at a time.
const hi = $('.hi')[0]; if (hi) {
  const mark = el('link'); mark.rel = 'icon'; mark.href = pic('feather'); document.head.append(mark);
  const steps = $('section', hi), dots = $('.at i', hi), back = document.getElementById('back'), next = document.getElementById('next'); let at = -1;
  // Steps with an answer button of their own have no Next.
  const own = s => s.querySelector('[data-k=setup-done]') || $('[data-next]', s).some(b => !b.closest('[hidden]'));
  const show = i => { if (i < 0 || i >= steps.length) return; if (at >= 0) steps[at].hidden = true; steps[i].hidden = false; const moved = at >= 0; at = i; hi.classList.toggle('mid', !!steps[i].querySelector('[data-h=feather]')); dots.forEach((d, k) => d.className = k === i ? 'on' : ''); back.style.visibility = i && i < steps.length - 1 ? '' : 'hidden'; next.hidden = !!own(steps[i]); scrollTo(0, 0); if (moved) say('setup', i + 1); };
  back.onclick = () => show(at - 1); next.onclick = () => show(at + 1); $('[data-next]', hi).forEach(b => b.addEventListener('click', () => show(at + 1)));
  window.gotAddons = text => { for (const l of text.split('\n').filter(Boolean)) { const [name, s] = l.split('\t'), r = $(`[data-addon="${name}"]`)[0]; r.dataset.state = s; r.querySelector('.state').textContent = ['Installing…', 'Installed', 'Not yet. Feather tries again when it is online.', ''][s]; const card = r.closest('.card'); if (name === 'BTRoblox' && s !== '3' && card.hidden) { card.hidden = false; card.previousElementSibling.hidden = true; if (steps[at].contains(card)) next.hidden = false; } } };
  // White is made for Black; every other theme brings its own accent, unless one was picked.
  const white = $('[data-k=accent][data-v="#ffffff"]', hi)[0], plain = $('.auto', hi)[0], on = b => b.getAttribute('aria-pressed') === 'true';
  $('[data-k=theme]', hi).forEach(b => b.addEventListener('click', () => { if (b.dataset.v === 'Black' ? on(plain) : on(white)) (on(white) ? plain : white).click(); }));
  show(Math.min(Math.max(hi.dataset.step - 1, 0), steps.length - 1)); say('addons');
}
// Downloads: asks how the running ones are doing.
const size = n => { n = +n; if (!(n > 0)) return ''; const u = ['B', 'KB', 'MB', 'GB', 'TB']; let i = 0; while (n >= 1000 && i < 4) { n /= 1024; i++; } return n.toFixed(i > 1 && n < 100 ? 1 : 0) + ' ' + u[i]; };
$('[data-size]').forEach(e => e.textContent = size(e.dataset.size));
if (document.getElementById('downs')) setInterval(() => say('dl-ask'), 700); let left = false; // one new page at a time: a second one cuts off the first
function downloads(text) { let again = false; for (const l of text.split('\n').filter(Boolean)) { const [id, got, all, state, speed] = l.split('\t'), r = $(`.r[data-id="${id}"]`)[0]; if (!r || r.dataset.state !== state) { again = true; continue; } if (state !== '0') continue;
  r.querySelector('.bar i').style.width = +all > 0 ? got / all * 100 + '%' : '30%';
  r.querySelector('.s').textContent = [size(got) + (+all > 0 ? ' of ' + size(all) : ''), (size(speed) || '0 B') + '/s', speed > 1023 && +all > 0 && (s => s > 90 ? Math.round(s / 60) + ' min left' : Math.ceil(s) + ' s left')((all - got) / speed)].filter(Boolean).join('  ·  '); } if (again && !left) { left = true; say('go', 'web:downloads'); } }
// Passwords.
// Bookmarks: name, address and picture of one of them.
const marks = document.getElementById('marks'); if (marks) {
  const form = document.getElementById('mark'), [name, url, folder, file] = $('input', form), face = $('.ic', form)[0], id = x => document.getElementById(x); let old, icon, host;
  const look = src => { const i = el('img'); i.src = src; i.alt = ''; face.replaceChildren(i); }, close = () => { form.hidden = true; };
  const edit = b => { old = b.dataset.u; icon = ''; host = b.closest('.r'); name.value = b.dataset.n; url.value = old; folder.value = b.dataset.f; face.replaceChildren(...[...host.querySelector('.ic').childNodes].map(n => n.cloneNode(true))); id('plain').hidden = !b.dataset.own; host.after(form); form.hidden = false; form.scrollIntoView({ block: 'nearest' }); name.focus(); };
  $('button[data-u]').forEach(b => b.onclick = e => { e.preventDefault(); edit(b); }); $('button[data-k=b-del]').forEach(b => b.addEventListener('click', () => { if (b.closest('.r') === host) close(); })); id('no').onclick = close;
  id('pick').onclick = () => file.click(); id('plain').onclick = () => { icon = '-'; face.replaceChildren('•'); id('plain').hidden = true; };
  file.onchange = () => { const f = file.files[0], i = new Image; file.value = ''; if (!f) return; i.src = URL.createObjectURL(f);
    i.onload = () => { const c = el('canvas'), w = i.naturalWidth || 32, h = i.naturalHeight || 32, k = 32 / Math.max(w, h); c.width = c.height = 32; const d = c.getContext('2d'); d.imageSmoothingQuality = 'high'; d.drawImage(i, (32 - w * k) / 2, (32 - h * k) / 2, w * k, h * k); URL.revokeObjectURL(i.src); look(c.toDataURL()); icon = [...atob(c.toDataURL().split(',')[1])].map(x => x.charCodeAt(0).toString(16).padStart(2, '0')).join(''); id('plain').hidden = false; }; i.onerror = () => { face.replaceChildren('?'); }; };
  id('yes').onclick = () => { if (url.value.trim()) say('b-save', [old, url.value, name.value, icon, folder.value].join('\x1f')); else url.focus(); }; form.onkeydown = e => { if (e.key === 'Enter' && e.target.tagName === 'INPUT') id('yes').click(); if (e.key === 'Escape') close(); };
  const at = marks.dataset.at && $('button[data-u]').find(b => b.dataset.u === marks.dataset.at); if (at) { at.closest('.r').scrollIntoView({ block: 'center' }); if (marks.dataset.open === '1') edit(at); }
}
const form = document.getElementById('login'); if (form) {
  const [site, user, pass] = $('input', form), edit = (id, s, u, p) => { form.dataset.id = id; site.value = s; user.value = u; pass.value = p; pass.type = 'password'; form.hidden = false; (s ? user : site).focus(); scrollTo(0, 0); };
  document.getElementById('add').onclick = () => edit('', '', '', ''); document.getElementById('no').onclick = () => { form.hidden = true; pass.value = ''; }; document.getElementById('eye').onclick = () => pass.type = pass.type === 'password' ? 'text' : 'password'; document.getElementById('make').onclick = () => say('pw-make');
  document.getElementById('yes').onclick = () => { if (site.value.trim() && pass.value) say('pw-save', [form.dataset.id, site.value.trim(), user.value, pass.value].join('\x1f')); else (site.value.trim() ? pass : site).focus(); };
  form.onkeydown = e => { if (e.key === 'Enter' && e.target.tagName === 'INPUT') document.getElementById('yes').click(); }; window.gotPass = (why, id, p) => { const r = $(`.r[data-id="${id}"]`)[0]; if (why === 'make') { pass.value = p; pass.type = 'text'; } else if (r && why === 'edit') edit(id, r.dataset.site, r.dataset.user, p); else if (r) { const d = r.querySelector('.dots8'); d.textContent = p; setTimeout(() => d.textContent = '••••••••', 20000); } };
}
chrome.webview.addEventListener('message', e => { const [k, ...v] = e.data.split('\x1f'); if (k === 'css') document.getElementById('look').textContent = v[0]; else if (k === 'dl') downloads(v[0]); else if (k === 'pw') window.gotPass?.(...v); else if (k === 'add') window.gotAddons?.(v[0]); });
