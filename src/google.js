if (/^www\.google\./.test(location.hostname) && location.pathname === '/search') {
  const links = new URLSearchParams(location.search).get('udm') === '14', css = new CSSStyleSheet(); css.replaceSync(`/*LOOK*/
    html,body{background-color:var(--back)!important;color:var(--ink)}`);
  // Any Google page: its own style rules, with every colour swapped for the nearest one of the theme.
  const dark = /color-scheme:dark/.test(`/*LOOK*/`), base = dark ? 35 : 255;
  const near = (r, g, b, pic) => {
    const hi = Math.max(r, g, b), far = Math.abs((r + g + b) / 3 - base) / (dark ? 220 : 255);
    if (hi - Math.min(r, g, b) > 45) return !pic && b === hi && b - r > 45 ? far < .3 ? 'var(--hot)' : 'color-mix(in srgb,var(--mark) 60%,var(--ink))' : ''; // stars, warnings: kept
    return `var(--${far < .06 || (dark && hi < 35) ? 'back' : far < .16 ? 'front' : far < .36 ? 'hot' : far < .78 ? 'soft' : 'ink'})`;
  };
  const swap = (v, pic) => v.replace(/rgba?\(\s*(\d+)[\s,]+(\d+)[\s,]+(\d+)(?:\s*[,/]\s*([\d.]+)(%?))?\s*\)|#([\da-f]{8}|[\da-f]{6}|[\da-f]{3,4})\b/gi, (all, r, g, b, a, pc, hex) => {
    if (hex) { if (hex.length < 5) hex = hex.replace(/./g, '$&$&'); [r, g, b, a] = hex.match(/../g).map(x => parseInt(x, 16)); a = a === undefined ? 1 : a / 255; } else a = a === undefined ? 1 : pc ? a / 100 : +a;
    const to = near(+r, +g, +b, pic); return !to || !a ? all : a >= 1 ? to : `color-mix(in srgb,${to} ${Math.round(a * 100)}%,transparent)`;
  });
  const paint = st => { for (const k of [...st]) {
    const v = st.getPropertyValue(k); let n = v;
    if (k === 'font-family') { if (/arial|google sans|roboto/i.test(v) && !/symbol|icon|mono|--font/i.test(v)) n = "var(--font),'Segoe UI',sans-serif"; } else if (/rgb|#/.test(v) && !/url\(/.test(v)) n = swap(v, /^(fill|stroke|stop-color|background-image|mask)/.test(k));
    if (n !== v) st.setProperty(k, n, st.getPropertyPriority(k));
  } };
  const walk = rules => { for (const r of rules) { if (r.style) paint(r.style); if (r.cssRules) walk(r.cssRules); } };
  const done = new WeakMap(), sheets = () => { for (const s of document.styleSheets) try { const n = s.cssRules.length; if (done.get(s) !== n) { walk(s.cssRules); done.set(s, n); } } catch {} }; // another site's sheet cannot be read
  new MutationObserver(l => { sheets(); for (const m of l) for (const e of m.addedNodes) if (e.nodeType === 1) { if (e.style?.length) paint(e.style); for (const c of e.querySelectorAll('[style*="rgb"],[style*="#"]')) paint(c.style); } }).observe(document, { childList: true, subtree: true });
  addEventListener('load', sheets, true);
  // Icons that take their blue from the link colour get Google's blue back.
  const seen = new WeakSet(), blue = dark ? '#99c3ff' : '#0b57d0'; let link = '';
  const icons = () => { for (const e of document.querySelectorAll('svg,svg path,svg stop')) if (!seen.has(e)) {
    seen.add(e); if (!link) { const t = document.createElement('i'); t.style.color = near(0, 90, 255); document.body.append(t); link = getComputedStyle(t).color; t.remove(); }
    const c = getComputedStyle(e); for (const k of ['color', 'fill', 'stop-color']) if (c.getPropertyValue(k) === link) e.style.setProperty(k, blue, 'important');
  } }; let due = false;
  new MutationObserver(() => { if (!due) { due = true; requestAnimationFrame(() => { due = false; if (document.body) icons(); }); } }).observe(document, { childList: true, subtree: true });
  // Google's strip on the left goes, and so does the room kept for it. AI Mode keeps it: past chats are in there.
  if (new URLSearchParams(location.search).get('udm') !== '50') {
    let strip, wide = 0, asked = false;
    const tidy = () => { asked = false;
      if (!strip?.isConnected) { const found = document.elementsFromPoint(6, innerHeight / 2).filter(e => { const r = e.getBoundingClientRect(); return r.left <= 0 && r.width >= 40 && r.width <= 100 && r.height >= innerHeight * .8; }).pop(); if (found) { strip = found; wide = found.getBoundingClientRect().width; found.style.setProperty('display', 'none', 'important'); } }
      if (wide) for (const id of ['searchform', 'cnt', 'rso', 'appbar', 'sfooter']) for (let e = document.getElementById(id); e; e = e.parentElement) { const c = getComputedStyle(e); for (const k of ['margin-left', 'padding-left', 'left']) if (Math.abs(parseFloat(c.getPropertyValue(k)) - wide) < 1) e.style.setProperty(k, '0px', 'important'); }
    };
    new MutationObserver(() => { if (!asked) { asked = true; requestAnimationFrame(tidy); } }).observe(document, { childList: true, subtree: true });
  }
  // Only links: one column, no logo row clutter. Everything a result needs stays.
  if (links) { const more = new CSSStyleSheet(); more.replaceSync(`
    html,body,#gsr,#main,#cnt,#searchform,#sfooter,#footcnt,#fbar,#appbar,#rcnt,#top_nav,#cnt [role=navigation],#searchform>div,#cnt>div,#cnt>div>div{background-color:var(--back)!important;border-color:transparent!important;box-shadow:none!important}
    body,#rso *,#botstuff *,#cnt [role=navigation] *,#searchform textarea{font-family:var(--font),'Segoe UI',sans-serif!important}body{color:var(--ink)!important}#rso,#rso span,#rso div,#rso em,#rso b{color:var(--soft)!important}#rso em,#rso b{font-weight:400!important}#rso a:has(h3) span{color:var(--ink)!important}
    #rso a h3{color:color-mix(in srgb,var(--mark) 60%,var(--ink))!important;font-size:19px!important;font-weight:500!important}#rso a:hover h3{color:var(--mark)!important;text-decoration:none!important}#rso a:visited h3{color:var(--soft)!important}
    #rso cite,#rso a cite *,#rso [data-sncf] span,#rso [data-sncf]{color:var(--soft)!important}#rso [style*="-webkit-line-clamp"] *,#rso [style*="-webkit-line-clamp"]{color:color-mix(in srgb,var(--soft) 55%,var(--ink))!important}
    #rso a:has(h3) cite,#rso a:has(h3) cite span{color:var(--soft)!important}#searchform form>div>div:has(>div textarea){margin-left:0!important}#searchform form>div>div>div:has(textarea){background:var(--front)!important;border:0!important;box-shadow:none!important;border-radius:23px!important}#searchform textarea{color:var(--ink)!important;caret-color:var(--mark)}#searchform button svg,#searchform [role=button] svg{color:var(--soft)!important;fill:var(--soft)!important}
    #searchform .logo,div:has(>textarea)+div>div+div,div:has(>#og-te)+[role=button],#searchform a[href*="about/products"],#sfooter update-location,#sfooter .fbar.b2hzT{display:none!important}
    #cnt [role=navigation] [role=listitem] span{color:var(--soft)!important}#cnt [role=navigation] [role=listitem]:not(:has(a[href])) span,#cnt [role=navigation] [aria-current] span{color:var(--ink)!important}#cnt [role=navigation] [role=listitem] div{border-color:transparent!important}#cnt div:has([role=navigation]),#cnt div:has([role=navigation])::after,#cnt div:has([role=navigation])::before,#cnt [role=navigation]::after{border-color:transparent!important;box-shadow:none!important}
    #botstuff [role=navigation] a,#botstuff [role=navigation] span{color:var(--ink)!important}#botstuff [role=navigation] td{color:var(--mark)!important}#sfooter a,#sfooter span,#sfooter div{color:var(--soft)!important}
    #gb a[href*="ServiceLogin"]{background:var(--hot)!important;color:var(--ink)!important}#gb a[href*="ServiceLogin"] *{color:inherit!important}#botstuff [role=navigation] td *{background-image:none!important}#botstuff [role=navigation] td a>span:first-child:empty,#botstuff [role=navigation] td>span:first-child:empty{height:0!important}
    @media(min-width:900px){.YNk70c{grid-template-columns:1fr minmax(0,708px) 1fr 0 0!important}#rcnt.YNk70c:has(#rhs *){grid-template-columns:104px 708px 76px 341px 20px!important}}
  `);
  // Nor the language box and the AI tab.
  more.insertRule('#slim_appbar [jscontroller]:has(a[href*="hl="]),[role=navigation] :is([role=listitem]:has(a[href*="udm=50"]),a[href*="udm=50"]){display:none!important}'); document.adoptedStyleSheets.push(more); }
  document.adoptedStyleSheets.push(css);
}
