// The light YouTube page has touch controls only; this gives it a bar for mouse and keyboard.
if (location.hostname === 'm.youtube.com' && self === top) (() => {
  const css = new CSSStyleSheet(); css.replaceSync(`/*LOOK*/
    *{scrollbar-color:rgba(128,128,128,.6) transparent;scrollbar-width:thin}#wr-bar select:not(:has(option)){display:none}
    .wr #player-control-overlay{display:none!important}
    #wr-bar{position:absolute;left:0;right:0;bottom:0;z-index:60;padding:34px 14px 8px;display:flex;flex-wrap:wrap;align-items:center;gap:4px;font:14px 'Segoe UI Variable Text','Segoe UI',sans-serif;color:#fff;background:linear-gradient(transparent,rgba(0,0,0,.75));opacity:0;transition:opacity .15s}
    .wr-on #wr-bar{opacity:1}.wr-off #movie_player,.wr-off #wr-cover{cursor:none}#wr-cover{position:absolute;inset:0;z-index:59}
    #wr-bar button,#wr-bar select{height:34px;min-width:36px;border:0;border-radius:8px;background:none;color:#fff;font:inherit;padding:0 8px;cursor:pointer}#wr-bar button{font:17px 'Segoe Fluent Icons','Segoe MDL2 Assets'}
    #wr-bar button:hover,#wr-bar select:hover{background:rgba(255,255,255,.18)}#wr-bar select,#wr-bar ::picker(select){appearance:base-select}#wr-bar select{display:inline-flex;align-items:center;gap:8px}#wr-bar select::picker-icon{content:'\\E70D';font:10px 'Segoe Fluent Icons','Segoe MDL2 Assets'}
    #wr-bar ::picker(select){background:var(--front);color:var(--ink);border:1px solid var(--hot);border-radius:14px;padding:6px;margin:8px 0;box-shadow:0 12px 34px rgba(0,0,0,.5);font:14px var(--font),'Segoe UI',sans-serif}#wr-bar option{border-radius:9px;padding:7px 16px;min-height:0;background:none}#wr-bar option:hover,#wr-bar option:focus{background:var(--hot);outline:0}#wr-bar option:checked{color:var(--mark)}#wr-bar option::checkmark{display:none}#wr-bar :focus-visible{outline:2px solid #fff}#wr-bar .cc{font:600 13px 'Segoe UI'}#wr-bar .cc[aria-pressed=true]{box-shadow:inset 0 -2px #f03}
    #wr-bar input{accent-color:#f03;cursor:pointer;height:18px;margin:0}#wr-line{flex:1 0 100%;position:relative;height:18px;background:none!important;transform:none!important}#wr-seek{width:100%;display:block}
    #wr-line #previewbar{position:absolute!important;left:8px!important;right:8px!important;width:auto!important;top:6px!important;bottom:auto!important;height:6px!important;margin:0!important;padding:0!important;transform:none!important;pointer-events:none;z-index:1;overflow:visible!important}#wr-line .previewbar{height:6px!important}.sponsorSkipNoticeContainer,.skipButtonControlBarContainer{z-index:61!important}.skipButtonControlBarContainer.mobile{bottom:84px!important;left:10px;height:24px!important;opacity:1!important;background:rgba(0,0,0,.6)!important;color:#fff;cursor:pointer}#wr-vol{width:84px}#wr-time{margin:0 8px;font-variant-numeric:tabular-nums}#wr-gap{flex:1}
    #player-container-id:fullscreen{width:100vw!important;height:100vh!important;background:#000}#player-container-id:fullscreen :is(#player,#movie_player,.html5-video-container){width:100%!important;height:100%!important;top:0!important;left:0!important}#player-container-id:fullscreen video{width:100%!important;height:100%!important;left:0!important;top:0!important;object-fit:contain}`);
  const save = (k, v) => { try { v === undefined || localStorage.setItem('wr-' + k, v); return localStorage.getItem('wr-' + k); } catch { return null; } };
  const names = { highres: '4320p', hd2880: '2880p', hd2160: '2160p', hd1440: '1440p', hd1080: '1080p', hd720: '720p', large: '480p', medium: '360p', small: '240p', tiny: '144p', auto: 'Auto' };
  const time = s => { s = Math.max(0, s | 0); const h = s / 3600 | 0, m = (s / 60 | 0) % 60; return (h ? h + ':' + String(m).padStart(2, '0') : m) + ':' + String(s % 60).padStart(2, '0'); };
  const make = (tag, id, label) => { const e = document.createElement(tag); if (id) e.id = id; if (label) { e.ariaLabel = label; e.title = label; } return e; };
  let box, bar, cover, ui, hide, dragging = false, shown = '', track, told;
  const mp = () => document.getElementById('movie_player'), video = () => document.querySelector('#movie_player video');
  const wake = () => { if (!box) return; box.classList.add('wr-on'); box.classList.remove('wr-off'); clearTimeout(hide); hide = setTimeout(() => { if (!video()?.paused && !bar.matches(':hover')) { box.classList.remove('wr-on'); box.classList.add('wr-off'); } }, 2500); };
  const play = () => { const v = video(); if (v) v.paused ? (mp().playVideo?.(), v.play()) : (mp().pauseVideo?.(), v.pause()); };
  const full = () => document.fullscreenElement ? document.exitFullscreen() : box.requestFullscreen();
  const volume = n => { n = Math.min(100, Math.max(0, n)); const v = video(); v.muted = false; mp().unMute?.(); mp().setVolume?.(n); v.volume = n / 100; ui.vol.value = n; save('volume', n); };
  const mute = () => { const v = video(); v.muted ? (mp().unMute?.(), v.muted = false) : (mp().mute?.(), v.muted = true); };
  const jump = by => { const v = video(); mp().seekTo ? mp().seekTo(v.currentTime + by, true) : v.currentTime += by; };
  const captions = () => { const m = mp(); m.loadModule?.('captions'); setTimeout(() => { const l = m.getOption?.('captions', 'tracklist') || []; track = track ? null : l[0]; m.setOption?.('captions', 'track', track || {}); ui.cc.setAttribute('aria-pressed', !!track); }, 400); };
  function build() {
    box = document.getElementById('player-container-id'); cover = make('div', 'wr-cover'); bar = make('div', 'wr-bar'); ui = {};
    const add = (k, e) => (ui[k] = e, bar.append(e), e), button = (k, icon, label, f) => { const b = add(k, make('button', '', label)); b.textContent = icon; b.onclick = f; return b; };
    const range = (k, id, label, max, f) => { const r = add(k, make('input', id, label)); r.type = 'range'; r.min = 0; r.max = max; r.oninput = f; return r; };
    range('seek', 'wr-seek', 'Seek', 1000, () => { dragging = true; ui.time.textContent = time(ui.seek.value / 1000 * video().duration) + ' / ' + time(video().duration); }).onchange = () => { mp().seekTo?.(ui.seek.value / 1000 * video().duration, true); dragging = false; };
    const line = make('div', 'wr-line'); line.className = 'YtmProgressBarProgressBarLine'; bar.append(line); line.append(ui.seek); // the class SponsorBlock looks for, to draw its parts on
    button('play', '', 'Play or pause (Space)', play); button('next', '\uE893', 'Next video', () => document.querySelector('#player-control-overlay button[aria-label*="ext"], #player-control-overlay .player-controls-middle-core-buttons button:last-of-type')?.click());
    button('mute', '', 'Mute (M)', mute); range('vol', 'wr-vol', 'Volume', 100, () => volume(+ui.vol.value)); add('time', make('span', 'wr-time')); add('gap', make('span', 'wr-gap'));
    button('cc', 'CC', 'Captions (C)', captions).className = 'cc';
    const pick = (k, label, f) => { const s = add(k, make('select', '', label)); s.onchange = () => { f(s.value); s.blur(); }; return s; };
    for (const r of [.5, .75, 1, 1.25, 1.5, 1.75, 2]) pick0(ui.rate ||= pick('rate', 'Speed', r => { mp().setPlaybackRate?.(+r); video().playbackRate = +r; }), r, r + 'x'); ui.rate.value = 1;
    pick('quality', 'Quality', q => { save('quality', q); mp().setPlaybackQualityRange?.(q, q); }); button('full', '\uE740', 'Full screen (F)', full);
    cover.onclick = () => { play(); wake(); }; cover.ondblclick = full; box.addEventListener('mousemove', wake); box.append(cover, bar); for (const e of ['click', 'touchend']) bar.addEventListener(e, x => x.stopPropagation());
    const n = save('volume'); if (n !== null) volume(+n); else ui.vol.value = 100; wake();
  }
  const pick0 = (s, v, t) => { const o = document.createElement('option'); o.value = v; o.textContent = t; s.append(o); };
  function tick() {
    const v = video(), m = mp(), on = location.pathname === '/watch' && v && m;
    if (location.pathname !== '/watch' && bar?.isConnected) { document.documentElement.classList.remove('wr'); cover.hidden = true; bar.style.display = 'none'; } // Shorts take over the same player
    if (!on) return;
    if (!document.adoptedStyleSheets.includes(css)) document.adoptedStyleSheets.push(css);
    if (!bar?.isConnected) { if (!document.getElementById('player-container-id')) return; build(); }
    const ad = m.classList.contains('ad-showing'); document.documentElement.classList.toggle('wr', !ad); cover.hidden = bar.hidden = ad; bar.style.display = ad ? 'none' : ''; if (ad) return; // YouTube's own buttons while an ad plays
    const levels = m.getAvailableQualityLevels?.() || [], key = new URLSearchParams(location.search).get('v') + levels;
    if (levels.length && key !== shown) { shown = key; ui.quality.replaceChildren(); for (const q of levels) pick0(ui.quality, q, names[q] || q); const want = save('quality') || 'hd720', q = levels.includes(want) ? want : want === 'auto' ? 'auto' : levels[0]; ui.quality.value = q; m.setPlaybackQualityRange?.(q, q); }
    // YouTube swaps the video while it loads, and SponsorBlock may still watch the old one; this event makes it look again.
    if (told !== v && v.duration) { told = v; for (const wait of [0, 1500, 4000]) setTimeout(() => document.dispatchEvent(new CustomEvent('yt-navigate-finish', { detail: {} })), wait); }
    document.getElementById('player-control-overlay')?.classList.toggle('fadein', box.classList.contains('wr-on')); // tells SponsorBlock that the controls are out
    if (!dragging && v.duration) { ui.seek.value = v.currentTime / v.duration * 1000; ui.time.textContent = v.duration === Infinity ? 'Live' : time(v.currentTime) + ' / ' + time(v.duration); }
    ui.play.textContent = v.paused ? '\uE768' : '\uE769'; ui.mute.textContent = v.muted || !+ui.vol.value ? '\uE74F' : '\uE767'; if (v.paused) box.classList.add('wr-on');
  }
  setInterval(tick, 250);
  addEventListener('keydown', e => {
    if (!bar?.isConnected || location.pathname !== '/watch' || e.ctrlKey || e.altKey || e.metaKey || e.target.closest?.('input:not([type=range]),textarea,select,[contenteditable]') || (e.target.closest?.('button,a') && (e.key === ' ' || e.key === 'Enter'))) return;
    const f = { ' ': play, k: play, f: full, m: mute, c: captions, j: () => jump(-10), l: () => jump(10), arrowleft: () => jump(-5), arrowright: () => jump(5), arrowup: () => volume(+ui.vol.value + 5), arrowdown: () => volume(+ui.vol.value - 5) }[e.key.toLowerCase()];
    if (f) { f(); wake(); e.preventDefault(); e.stopImmediatePropagation(); } else if (/^\d$/.test(e.key)) { mp().seekTo?.(video().duration * e.key / 10, true); wake(); }
  }, true);
})();
