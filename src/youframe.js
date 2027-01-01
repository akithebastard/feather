// Gives the light YouTube page the arrangement of the normal one: sidebar, search box in the middle, and on a video
// one column of suggestions, the description in place and the comments below, all moving together.
if (location.hostname === 'm.youtube.com' && self === top) (() => {
  const css = new CSSStyleSheet(); css.replaceSync(`
    ytm-badge-and-byline-renderer:has([data-wr-age]):not(:has(.ytBadgeShapeText)) .ytmBadgeAndBylineRendererItemByline{display:inline-block;max-width:100%;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;vertical-align:bottom}[data-wr-age]::after{content:' · ' attr(data-wr-age)}
    @media (min-width:700px){
    #header-bar,.mobile-topbar-header-background{transform:none!important;top:0!important}
    #wr-find{position:fixed;top:6px;left:50%;width:min(600px,42vw);transform:translateX(-50%);height:36px;z-index:5;box-sizing:border-box;border:1px solid #303030;border-radius:18px;background:#121212;color:#aaa;font:16px Roboto,sans-serif;text-align:left;padding:0 16px;cursor:text}#wr-find:hover{border-color:#555}
    html:not([dark],.wr-dark) #wr-find{background:#fff;border-color:#ccc;color:#777}
    html:not(.wr-shorts) .topbar-button-search-button{visibility:hidden}
    .mobile-topbar-header .search-bar{max-width:min(600px,42vw)!important;margin:0 auto!important}
    ytm-search{max-width:1100px!important}ytm-search ytm-video-with-context-renderer .media-item-thumbnail-container{flex:0 0 min(360px,38vw)!important;width:min(360px,38vw)!important;height:min(202px,21.4vw)!important}ytm-search ytm-video-with-context-renderer ytm-thumbnail-cover{width:100%!important;height:100%!important}ytm-search ytm-video-with-context-renderer :is(ytm-media-item,.media-item-details){height:auto!important}ytm-search ytm-video-with-context-renderer .media-item-headline{font-size:18px!important;line-height:26px!important;max-height:52px!important}
    ytm-rich-item-renderer .YtmCompactMediaItemMulticolumn{flex-direction:column!important}ytm-rich-item-renderer .YtmCompactMediaItemMulticolumn :is(.YtmCompactMediaItemImage,ytm-compact-thumbnail){width:100%!important;height:auto!important;aspect-ratio:16/9}ytm-rich-item-renderer .YtmCompactMediaItemMulticolumn .YtmCompactMediaItemMetadata{width:100%!important;margin:4px 0 16px -8px}
    .mobile-topbar-header>yt-searchbox{max-width:680px!important;margin:0 auto!important}.yt-searchbox-suggestions-container{left:50%!important;right:auto!important;width:min(680px,100vw)!important;transform:translateX(-50%);border-radius:0 0 14px 14px;scrollbar-width:none}
    ytm-pivot-bar-renderer{position:fixed!important;left:0!important;right:auto!important;top:48px!important;bottom:0!important;width:72px!important;height:auto!important;flex-direction:column!important;justify-content:flex-start!important;transform:none!important;border:0!important;padding:4px 0!important;box-sizing:border-box}
    ytm-pivot-bar-item-renderer{flex:0 0 74px!important;width:64px!important;margin:0 4px;border-radius:10px;cursor:pointer}ytm-pivot-bar-item-renderer:hover{background:rgba(128,128,128,.2)}
    ytm-app:has(ytm-pivot-bar-renderer) :not(.is-hashtag)>.rich-grid-sticky-header ytm-feed-filter-chip-bar-renderer:not(.filter-chip-bar-static){left:72px!important;width:auto!important}
    ytm-app:has(ytm-pivot-bar-renderer) .page-container{margin-left:72px;padding-bottom:0!important}
    }
    @media (min-width:1000px){
    .wr-watch{--side:402px;--main:min(calc(100vw - var(--side) - 78px),calc((100vh - 180px)*16/9))}
    .wr-watch :is(ytm-watch,.watch-below-the-player){position:static!important}
    .wr-watch #player-container-id:not(:fullscreen){position:absolute!important;top:60px!important;left:24px!important;width:var(--main)!important;height:calc(var(--main)*9/16)!important;border-radius:12px;overflow:hidden}
    .wr-watch .player-size.player-placeholder{width:var(--main)!important;height:calc(var(--main)*9/16 + 12px)!important;padding:0!important}
    .wr-watch ytm-watch{width:calc(var(--main) + 24px)!important;margin:0!important;padding-left:8px;box-sizing:border-box}
    .wr-watch .watch-below-the-player,.wr-watch ytm-single-column-watch-next-results-renderer{width:auto!important}
    .wr-watch .related-items-container{position:absolute!important;top:60px!important;left:calc(var(--main) + 48px)!important;right:auto!important;width:var(--side)!important;height:auto!important;max-height:none!important;overflow:visible!important;padding:0!important}
    .wr-watch .related-items-container ytm-item-section-renderer{padding:0!important;margin:0!important}
    .wr-watch .related-items-container ytm-video-with-context-renderer{display:block!important;width:100%!important;margin:0 0 8px!important;padding:0!important}
    .wr-watch .related-items-container ytm-media-item{display:flex!important;gap:8px;width:100%!important;margin:0!important;padding:0!important}
    .wr-watch .related-items-container .media-item-thumbnail-container{flex:0 0 168px!important;width:168px!important;height:94px!important;margin:0!important}
    .wr-watch .related-items-container .media-item-details{flex:1;min-width:0;padding:0!important}.wr-watch .related-items-container .media-channel{display:none!important}
    .wr-watch .related-items-container .media-item-info{padding:0!important;width:100%!important}.wr-watch .related-items-container .media-item-metadata{padding:0!important;margin:0!important;flex:1;min-width:0}
    .wr-watch .ytVideoMetadataViewModelSubtitleContainer{display:none!important}.wr-watch yt-video-metadata-view-model{pointer-events:none}.wr-watch .ytVideoMetadataViewModelTitle{font-size:20px!important;line-height:28px!important}
    .wr-watch .ytCompactChannelBarViewModelButtons{margin-left:12px}
    #wr-name{font:500 16px Roboto,sans-serif;color:inherit;text-decoration:none;margin-left:12px;align-self:center;white-space:nowrap}
    #wr-desc{margin:8px 16px 0;padding:12px;border-radius:12px;background:rgba(128,128,128,.2);font:14px/20px Roboto,sans-serif;white-space:pre-wrap;overflow-wrap:anywhere;cursor:pointer}#wr-desc b{display:block;font-weight:500}
    #wr-desc:not(.open):hover{background:rgba(128,128,128,.3)}#wr-desc.open{cursor:auto}#wr-desc a{color:#3ea6ff;text-decoration:none}html:not([dark],.wr-dark) #wr-desc a{color:#065fd4}#wr-desc:not(.open) div{display:-webkit-box;-webkit-line-clamp:3;-webkit-box-orient:vertical;overflow:hidden}
    #wr-desc button{border:0;background:none;color:inherit;font:500 14px Roboto,sans-serif;padding:4px 0 0;cursor:pointer}
    .wr-said yt-video-metadata-carousel-view-model{display:none!important}
    .wr-watch ytm-engagement-panel:has(.engagement-panel-comments-section){position:absolute!important;top:var(--wr-y)!important;left:16px!important;right:auto!important;bottom:auto!important;width:calc(var(--main) + 8px)!important;height:auto!important;max-height:none!important;transform:none!important;z-index:1!important;background:none!important}
    .wr-watch .engagement-panel-comments-section,.wr-watch .engagement-panel-comments-section :is(.engagement-panel-section-list-background,.engagement-panel-container,.engagement-panel-content-wrapper){position:static!important;width:auto!important;height:auto!important;max-height:none!important;overflow:visible!important;transform:none!important;background:none!important;box-shadow:none!important}
    .wr-watch .engagement-panel-comments-section .engagement-panel-section-list-header{position:static!important;background:none!important;border:0!important}.wr-watch .engagement-panel-comments-section .engagement-panel-section-list-header>:last-child:has(button){display:none!important}
    .wr-quiet :is(#menu,#dialog-container,#dialog-container dialog){position:fixed!important;top:0!important;opacity:0!important;pointer-events:none!important}.wr-quiet body{position:static!important;overflow:visible!important}
    .wr-watch .YtmCommentRendererContent{cursor:default;user-select:text}
    .wr-watch .YtmCommentRendererIcons{width:auto!important;min-width:20px;height:32px!important;padding:0 8px;border-radius:16px;cursor:pointer}.wr-watch .YtmCommentRendererIcons:first-child{margin-left:-8px}.wr-watch .YtmCommentRendererIcons:hover{background:rgba(128,128,128,.25)}
    .wr-watch .wr-more{display:flex;align-items:center;gap:6px;height:36px;margin:0 0 4px 48px;padding:0 14px 0 10px;border:0;border-radius:18px;background:none;color:#065fd4;font:500 14px Roboto,sans-serif;cursor:pointer}.wr-dark .wr-more{color:#3ea6ff}.wr-more:hover{background:rgba(62,166,255,.2)}
    .wr-more svg{width:20px;height:20px;fill:none;stroke:currentColor;stroke-width:2;stroke-linecap:round;stroke-linejoin:round}.wr-open>.wr-more svg,.wr-open>*>.wr-more svg{transform:rotate(180deg)}
    .wr-watch ytm-comment-thread-renderer:not(.wr-open) ytm-comment-replies-renderer{display:none!important}
    #wr-reply{display:flex;flex-wrap:wrap;justify-content:flex-end;gap:8px;margin:4px 16px 12px 56px;font:14px/20px Roboto,sans-serif}#wr-reply textarea{flex:1 0 100%;box-sizing:border-box;field-sizing:content;min-height:30px;max-height:200px;padding:4px 0;border:0;border-bottom:1px solid rgba(128,128,128,.6);outline:0;background:none;color:inherit;font:inherit;resize:none}#wr-reply textarea:focus{border-color:currentColor}
    #wr-reply button{height:36px;padding:0 16px;border:0;border-radius:18px;background:none;color:inherit;font:500 14px Roboto,sans-serif;cursor:pointer}#wr-reply button:hover{background:rgba(128,128,128,.25)}#wr-reply button:last-child{background:#065fd4;color:#fff}.wr-dark #wr-reply button:last-child{background:#3ea6ff;color:#0f0f0f}#wr-reply button:disabled{opacity:.4;pointer-events:none}
    }`);
  const el = (tag, id, text) => { const e = document.createElement(tag); if (id) e.id = id; if (text) e.textContent = text; return e; }, $ = s => document.querySelector(s);
  // Addresses, #tags and times in the description become links; everything else stays plain text.
  const linked = text => {
    const out = document.createDocumentFragment(); let at = 0;
    for (const m of text.matchAll(/https?:\/\/[^\s<>"]+[^\s<>".,;:!?)\]]|(?<![\w&/#])#[\p{L}\p{N}_]+|(?<![\w:.])(?:\d{1,2}:)?\d{1,2}:\d{2}(?![\w:])/gu)) {
      out.append(text.slice(at, m.index)); at = m.index + m[0].length; const a = el('a', '', m[0]);
      if (m[0][0] === '#') a.href = '/hashtag/' + encodeURIComponent(m[0].slice(1)); else if (m[0][0] === 'h') { a.href = m[0]; a.target = '_blank'; a.rel = 'noopener'; }
      else { const s = m[0].split(':').reduce((n, x) => n * 60 + +x, 0); a.href = '#'; a.onclick = e => { e.preventDefault(); $('#movie_player')?.seekTo?.(s, true); scrollTo({ top: 0, behavior: 'smooth' }); }; }
      out.append(a);
    }
    out.append(text.slice(at)); return out;
  };
  let desc, of = '', facts = '', asked = 0, tries = 0;
  function about(info) {
    const line = [...document.querySelectorAll('.ytVideoSubtitleViewModelHost .ytVideoSubtitleViewModelSubstring')].map(e => e.textContent.trim()).filter(t => t && t[0] !== '@'); const more = $('.ytVideoSubtitleViewModelShowMore')?.textContent.trim(); const now = line.filter(t => t !== more).join('   ');
    if (of !== info.videoId || !desc) {
      of = info.videoId; facts = ''; tries = 0; desc?.remove(); desc = el('div', 'wr-desc'); const text = (info.shortDescription || '').trim(), body = el('div'); body.append(linked(text)); const open = el('button', '', 'Show more'); desc.append(el('b'), body, open);
      desc.onclick = e => { if (e.target === open ? desc.classList.toggle('open') : !desc.classList.contains('open') && !e.target.closest('a') && desc.classList.add('open'), desc.classList.contains('open')) open.textContent = 'Show less'; else open.textContent = 'Show more'; place(); };
    }
    if (now && now !== facts) { facts = now; desc.firstChild.textContent = now; }
    const after = $('ytm-slim-video-metadata-section-renderer'); if (after && after.nextElementSibling !== desc) { after.after(desc); const body = desc.children[1]; desc.lastChild.hidden = body.scrollHeight <= body.clientHeight + 2; }
    const face = $('.ytChannelBarHeaderViewModelAvatar')?.closest('yt-channel-bar-header-view-model'); let name = $('#wr-name'); if (face && !name) { name = el('a', 'wr-name'); face.after(name); }
    if (name && name.textContent !== info.author) { name.textContent = info.author; name.href = '/channel/' + info.channelId; }
  }
  // Measured from the page, not with scrollY: YouTube pins the page while a menu is open and scrollY is 0 then.
  const place = () => { if (desc?.isConnected) document.documentElement.style.setProperty('--wr-y', Math.round(desc.getBoundingClientRect().bottom - document.body.getBoundingClientRect().top + 12) + 'px'); };
  // YouTube's own comment menu does the work (sign-in, sending, errors), unseen; whatever it does not offer as expected opens it as usual.
  const wait = async (find, ms) => { for (const end = Date.now() + ms; ;) { const got = find(); if (got || Date.now() > end) return got; await new Promise(f => setTimeout(f, 30)); } };
  const quiet = on => document.documentElement.classList.toggle('wr-quiet', on); let busy = false, native = false, held = -1;
  // Meanwhile YouTube scrolls to 0 (the page is pinned then, but not here) and moves the focus: both would flash the video.
  addEventListener('scroll', () => { if (held >= 0 && Math.abs(scrollY - held) > 1) document.scrollingElement.scrollTop = held; });
  const itemsOf = box => box.closest('ytm-comment-renderer')?.data?.actionMenu?.menuRenderer?.items || [];
  const find = (items, key) => items.flatMap((item, i) => { const t = JSON.stringify(item); return t.includes(key) && !t.includes('confirmDialog') ? [i] : []; });
  async function choose(box, at, then) {
    if (busy) return false; busy = true; held = scrollY; quiet(true); const scroll = window.scrollTo; window.scrollTo = () => {}; let ok = false;
    try {
      native = true; box.click(); native = false; const all = () => document.querySelectorAll('#menu .menu-item-button');
      if (await wait(() => all().length > at, 1500)) { all()[at].click(); ok = !!await wait(() => !$('#menu .menu-item-button'), 1500); if (ok && then) ok = await then(); }
    } finally { native = false; await wait(() => !document.body.style.top, 300); window.scrollTo = scroll; quiet(false); await new Promise(f => setTimeout(f, 60)); held = -1; busy = false; } return ok;
  }
  function reply(box, at) {
    const comment = box.closest('ytm-comment-renderer'), old = $('#wr-reply'), same = old?.previousElementSibling === comment; old?.remove(); if (same) return;
    const form = el('div', 'wr-reply'), text = el('textarea'), no = el('button', '', 'Cancel'), yes = el('button', '', 'Reply'); text.rows = 1; text.placeholder = 'Add a reply...'; yes.disabled = true; form.append(text, no, yes);
    text.oninput = () => { yes.disabled = !text.value.trim(); }; no.onclick = () => form.remove(); text.onkeydown = e => { if (e.key === 'Escape') form.remove(); };
    yes.onclick = async () => {
      yes.disabled = true; const sent = await choose(box, at, async () => {
        const field = await wait(() => $('#dialog-container textarea'), 2000); if (!field) return false;
        field.value = text.value; field.dispatchEvent(new Event('input', { bubbles: true })); const both = document.querySelectorAll('#dialog-container .dialog-flex-button button'); if (both.length !== 2) return false; await wait(() => !both[1].disabled, 500); both[1].click();
        return !!await wait(() => !field.isConnected, 8000);
      }); if (sent) { form.remove(); comment.closest('ytm-comment-thread-renderer')?.classList.add('wr-open'); } else yes.disabled = false;
    };
    comment.after(form); text.focus();
  }
  addEventListener('click', e => {
    const box = e.target.closest?.('.YtmCommentRendererContent'); if (!box || native || !document.documentElement.classList.contains('wr-watch') || innerWidth < 1000 || e.target.closest('a') || e.target.closest('button') !== box) return;
    const icons = [...box.querySelectorAll('.YtmCommentRendererIcons')], which = icons.indexOf(e.target.closest('.YtmCommentRendererIcons')); const items = itemsOf(box);
    if (which >= 0 && !items.length) return; // signed out: YouTube asks to sign in
    if (which < 0) { e.stopImmediatePropagation(); return; }
    let votes = find(items, 'updateCommentVoteAction'); if (votes.length !== 2) votes = find(items, 'performCommentActionEndpoint'); const answer = find(items, 'createCommentReplyDialogEndpoint')[0];
    if (which < 2 ? votes.length !== 2 : answer === undefined) return;
    e.stopImmediatePropagation(); if (which < 2) choose(box, votes[which]); else reply(box, answer);
  }, true);
  const arrow = () => { const NS = 'http://www.w3.org/2000/svg', v = document.createElementNS(NS, 'svg'), p = document.createElementNS(NS, 'path'); v.setAttribute('viewBox', '0 0 24 24'); v.setAttribute('aria-hidden', 'true'); p.setAttribute('d', 'm6 15 6-6 6 6'); v.append(p); return v; };
  // "^ 5 replies" under a comment: loads and shows the answers, a second click hides them.
  function threads() {
    const page = $('.page-container[inert]'); if (page) page.inert = false; // YouTube switches everything beside an open comment panel off; here both are in use
    for (const t of document.querySelectorAll('ytm-comment-thread-renderer')) {
      const answers = t.querySelector('ytm-comment-replies-renderer'), data = t.querySelector('ytm-comment-renderer')?.data; let more = t.querySelector('.wr-more'); if (!answers || !data || !(data.repliesCount || data.replyCount || answers.querySelector('ytm-comment-renderer'))) { more?.remove(); continue; }
      if (more && more.of === data.commentId) { more.ariaExpanded = t.classList.contains('wr-open'); continue; }
      if (more) t.classList.remove('wr-open'); else { more = el('button'); more.className = 'wr-more'; answers.before(more); } more.of = data.commentId;
      const label = el('span', '', data.repliesCount?.runs?.map(r => r.text).join('') || 'Replies'); more.replaceChildren(arrow(), label);
      more.onclick = () => { const open = t.classList.toggle('wr-open'); if (open && !answers.querySelector('ytm-comment-renderer')) answers.querySelector('button')?.click(); };
    }
  }
  function comments() {
    const there = $('ytm-engagement-panel:has(.engagement-panel-comments-section)'); document.documentElement.classList.toggle('wr-said', !!there); if (there) { threads(); return; }
    const teaser = $('yt-video-metadata-carousel-view-model'); if (!teaser || $('ytm-engagement-panel') || tries > 3 || Date.now() - asked < 2500) return;
    if (scrollY > 40 || teaser.getBoundingClientRect().bottom < innerHeight) { asked = Date.now(); tries++; teaser.click(); }
  }
  // Suggestions come without a date. The player answer of a video has it; each one on the screen is asked for once.
  const born = new Map(); let waiting = 0;
  const ago = s => { for (const [n, u] of [[31536000, 'y'], [2629800, 'mo'], [604800, 'w'], [86400, 'd'], [3600, 'h']]) if (s >= n) return (s / n | 0) + u + ' ago'; return Math.max(1, s / 60 | 0) + 'm ago'; };
  async function ask(id) {
    waiting++; born.set(id, 0); try { const r = await fetch('/youtubei/v1/player?prettyPrint=false', { method: 'POST', credentials: 'omit', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ context: ytcfg.get('INNERTUBE_CONTEXT'), videoId: id }) }); born.set(id, Date.parse((await r.json()).microformat?.playerMicroformatRenderer?.publishDate) || 0); } catch {} waiting--;
  }
  function ages() {
    for (const item of document.querySelectorAll('ytm-media-item')) {
      const lines = [...item.querySelectorAll('.ytmBadgeAndBylineRendererItemByline')].filter(e => e.textContent.trim()), views = lines.at(-1), shown = item.querySelector('[data-wr-age]'); if (shown && shown !== views) delete shown.dataset.wrAge;
      if (!views) continue; // shortcut: knows English only; other languages keep YouTube's own line
      const link = item.querySelector('a[href*="/watch?"]'), id = link && /views?$/i.test(views.textContent.trim()) && !lines.some(e => /\bago$/.test(e.textContent.trim())) ? new URL(link.href).searchParams.get('v') : null, when = id && born.get(id);
      if (when) { const a = ago((Date.now() - when) / 1000); if (views.dataset.wrAge !== a) views.dataset.wrAge = a; } else if (views.dataset.wrAge) delete views.dataset.wrAge; // the row may show another video now
      if (id && when === undefined && waiting < 4) { const y = item.getBoundingClientRect(); if (y.height && y.bottom > 0 && y.top < innerHeight) ask(id); }
    }
  }
  function tick() {
    const root = document.documentElement; if (!document.body) return; if (!document.adoptedStyleSheets.includes(css)) document.adoptedStyleSheets.push(css);
    const watch = location.pathname === '/watch'; if (root.classList.contains('wr-watch') !== watch) { root.classList.toggle('wr-watch', watch); dispatchEvent(new Event('resize')); }
    root.classList.toggle('wr-dark', getComputedStyle(document.body).backgroundColor.match(/\d+/)?.[0] < 128 || !!$('html[darker-dark-theme],html[dark]'));
    const shorts = location.pathname.startsWith('/shorts'); document.documentElement.classList.toggle('wr-shorts', shorts); // the field would lie on the video there, so only its button shows
    const glass = $('.topbar-button-search-button'); let find = $('#wr-find'); if (glass && !find) { find = el('button', 'wr-find', glass.ariaLabel || 'Search'); find.onclick = () => { $('.topbar-button-search-button')?.click(); setTimeout(() => $('yt-searchbox input[name=search_query]')?.focus(), 60); }; document.body.append(find); } else if (find) find.hidden = !glass; if (find) find.style.display = glass && !shorts && !document.fullscreenElement ? '' : 'none';
    if (!document.hidden) ages();
    if (!watch || innerWidth < 1000) return; const info = $('#movie_player')?.getPlayerResponse?.()?.videoDetails;
    if (info?.videoId && info.videoId === new URLSearchParams(location.search).get('v')) about(info); place(); comments();
  }
  setInterval(tick, 250); addEventListener('scroll', () => { if (location.pathname === '/watch' && innerWidth >= 1000) comments(); }, { passive: true });
})();
