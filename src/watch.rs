//! What is around the video: search, title, channel, comments, suggestions. Laid out like YouTube's page, but drawn here, so it
//! costs no web engine. Only the pictures that can be seen are in memory.
use super::*;
use windows::Win32::{Graphics::Imaging::*, Security::Cryptography::*};

// ---- what YouTube says ----
#[derive(Default, Debug, Clone, PartialEq)]
pub struct Card { pub id: String, pub list: String, pub title: String, pub who: String, pub line: String, pub len: String }
#[derive(Default)]
pub struct Info { title: String, views: String, date: String, who: String, chan: String, cid: String, face: String, subs: String, joined: bool, likes: String, liked: u8, about: String, talk: String, me: String }
/// A comment, or (`token`, without `id`) the line that gets more of them.
#[derive(Default, Clone, Debug)]
pub struct Talk { id: String, who: String, when: String, text: String, likes: String, face: String, pin: String, deep: i32, state: u8, votes: [String; 4], reply: String, token: String, count: String, all: bool }
fn runs(j: &J) -> String { let s = j.get("simpleText").str(); if !s.is_empty() { return s.into(); } let s = j.get("content").str(); if !s.is_empty() { return s.into(); } j.get("runs").list().iter().map(|r| r.get("text").str()).collect() }
fn face(j: &J) -> String { let l = j.first("thumbnails").list(); l.get(1).or(l.first()).map(|t| t.get("url").str()).filter(|u| u.starts_with("https://yt3.ggpht.com/") || u.starts_with("https://yt3.googleusercontent.com/")).unwrap_or("").into() }
pub fn info(d: &J) -> Option<Info> {
    let (a, b) = (d.first("videoPrimaryInfoRenderer"), d.first("videoSecondaryInfoRenderer")); if *a == J::No { return None; } let o = b.first("videoOwnerRenderer"); let name = runs(o.get("title")); let end = if name.is_empty() { o.first("attributedTitle") } else { o.get("title") };
    let chan = end.first("canonicalBaseUrl").str(); let mut v = vec![]; d.all("itemSectionRenderer", &mut v); let mut top = vec![]; d.first("topbar").all("topbarMenuButtonRenderer", &mut top); let state = a.first("likeStatusEntity").get("likeStatus").str(); let sub = d.first("subscriptionStateEntity");
    Some(Info { title: runs(a.get("title")), views: runs(a.first("videoViewCountRenderer").get("viewCount")), date: runs(a.get("relativeDateText")), who: if name.is_empty() { runs(end) } else { name }, chan: if chan.starts_with('/') { chan.into() } else { String::new() }, cid: end.first("browseId").str().into(), face: face(o), subs: runs(o.get("subscriberCountText")),
        joined: if *sub == J::No { b.first("subscribeButtonRenderer").get("subscribed") } else { sub.get("subscribed") }.num() != 0.0, likes: a.first("likeButtonViewModel").first("defaultButtonViewModel").first("title").str().into(), liked: match state { "LIKE" => 1, "DISLIKE" => 2, _ => 0 }, about: b.first("attributedDescription").get("content").str().into(),
        talk: v.iter().find(|v| v.get("sectionIdentifier").str() == "comment-item-section").map(|v| v.first("token").str().into()).unwrap_or_default(), me: top.iter().map(|t| face(t.get("avatar"))).find(|f| !f.is_empty()).unwrap_or_default() })
}
/// Suggested videos, and what to ask for more of them.
pub fn cards(d: &J) -> (Vec<Card>, String) {
    let part = match d.first("secondaryResults") { J::No => d, x => x }; let (mut v, mut more) = (vec![], vec![]); part.all("lockupViewModel", &mut v); part.all("continuationItemRenderer", &mut more);
    let ok = |s: &str| s.len() == 11 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    (v.iter().filter_map(|c| { let w = c.get("rendererContext").first("watchEndpoint"); let (id, list) = match c.get("contentType").str() { "LOCKUP_CONTENT_TYPE_VIDEO" => (c.get("contentId").str(), ""), "LOCKUP_CONTENT_TYPE_PLAYLIST" | "LOCKUP_CONTENT_TYPE_MIX" => (w.get("videoId").str(), w.get("playlistId").str()), _ => return None }; if !ok(id) { return None; }
        let m = c.get("metadata").get("lockupMetadataViewModel"); let rows = m.first("metadataRows").list(); let line = |r: &J| r.get("metadataParts").list().iter().map(|p| p.get("text").get("content").str()).map(|s| s.trim()).filter(|s| s.contains(char::is_alphanumeric)).map(|s| if s.len() < 7 && s.starts_with(|c: char| c.is_ascii_digit()) && s.ends_with(|c: char| c.is_ascii_digit() || "KMB".contains(c)) { format!("{s} views") } else { s.into() }).collect::<Vec<String>>().join("  \u{b7}  ");
        Some(Card { id: id.into(), list: list.into(), title: m.get("title").get("content").str().into(), who: rows.first().map(line).unwrap_or_default(), line: rows.iter().skip(1).map(line).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("  \u{b7}  "), len: c.get("contentImage").first("thumbnailBadgeViewModel").get("text").str().into() }) }).collect(),
     more.last().map(|m| m.first("token").str().into()).unwrap_or_default())
}
/// Comments or replies out of an answer, each followed by a line that gets its replies.
pub fn comments(d: &J, deep: i32) -> Vec<Talk> {
    let (mut all, mut lists, mut bars, mut states, mut out) = (vec![], vec![], vec![], vec![], vec![]); d.all("commentEntityPayload", &mut all); d.all("continuationItems", &mut lists); d.all("engagementToolbarSurfaceEntityPayload", &mut bars); d.all("engagementToolbarStateEntityPayload", &mut states);
    let with = |l: &[&J], k: &str| l.iter().position(|x| !k.is_empty() && x.get("key").str() == k);
    for i in lists.iter().flat_map(|l| l.list()) {
        let (key, token) = (i.first("commentKey").str(), i.first("continuationItemRenderer").first("token").str()); let Some(c) = with(&all, key).map(|n| all[n]) else { if key.is_empty() && !token.is_empty() { out.push(Talk { token: token.into(), count: if deep > 0 { "Show more replies" } else { "Show more comments" }.into(), deep, ..Default::default() }); } continue };
        let mut t = one(c, deep); let n = c.get("toolbar").get("replyCount"); let n = if n.str().is_empty() { n.num().to_string() } else { n.str().to_string() }; t.pin = i.first("pinnedText").str().into();
        if let Some(b) = with(&bars, i.first("toolbarSurfaceKey").str()).map(|n| bars[n]) { t.votes = ["likeCommand", "unlikeCommand", "dislikeCommand", "undislikeCommand"].map(|k| b.get(k).first("performCommentActionEndpoint").get("action").str().into()); t.reply = b.get("replyCommand").first("createReplyParams").str().into(); }
        if let Some(s) = with(&states, i.first("toolbarStateKey").str()) { let s = states[s].get("likeState").str(); t.state = if s.ends_with("_DISLIKED") { 2 } else if s.ends_with("_LIKED") { 1 } else { 0 }; }
        out.push(t); if deep == 0 && !token.is_empty() && n != "0" { out.push(Talk { token: token.into(), count: format!("{n} {}", if n == "1" { "reply" } else { "replies" }), deep: 1, ..Default::default() }); }
    } out
}
fn one(c: &J, deep: i32) -> Talk { let (p, t) = (c.get("properties"), c.get("toolbar")); let likes = t.get("likeCountNotliked").str().trim(); Talk { id: p.get("commentId").str().into(), who: c.get("author").get("displayName").str().into(), when: p.get("publishedTime").str().into(), text: p.get("content").get("content").str().trim().into(), likes: if likes == "0" { "" } else { likes }.into(), face: c.get("author").get("avatarThumbnailUrl").str().into(), deep, ..Default::default() } }

// ---- the account ----
/// The login Feather has for YouTube, lent by the browser. It is only in memory and only sent to youtube.com.
#[derive(Clone, Debug, PartialEq)]
pub struct Login { cookie: String, key: String, user: String, page: String }
#[derive(Default, Clone, PartialEq)]
pub enum Who { #[default] Unknown, Asked, Out, In(Arc<Login>) }
/// Which of the accounts YouTube's own page would use: a wrong guess could write in the name of another channel.
pub fn account(cookie: String, page: &str) -> Option<Login> {
    let value = |k: &str| { let i = page.find(&format!("\"{k}\":"))? + k.len() + 3; let v = page[i..].split([',', '}']).next()?; Some(v.trim_matches('"').to_string()) }; if value("LOGGED_IN")? != "true" { return None; }
    // A channel of its own under the account: "channel||account".
    let own = value("DATASYNC_ID").and_then(|v| v.split_once("||").filter(|v| !v.1.is_empty()).map(|v| v.0.to_string()));
    let key = ["SAPISID", "__Secure-3PAPISID"].iter().find_map(|n| cookie.split("; ").find_map(|c| c.split_once('=').filter(|c| c.0 == *n)))?.1.to_string(); let plain = |s: &String| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()); let page = match value("DELEGATED_SESSION_ID") { Some(p) if plain(&p) => p, Some(p) if !p.is_empty() && p != "null" => return None, _ => own.filter(plain).unwrap_or_default() };
    // Some accounts come without a number; they are the first one then.
    let user = match value("SESSION_INDEX") { Some(u) if plain(&u) => u, None => "0".into(), _ => return None }; Some(Login { user, page, key, cookie })
}
fn who(cookie: String) -> Option<Login> {
    if cookie.is_empty() || cookie.contains(['\r', '\n']) { return None; } let mut n = Net::new("https://www.youtube.com/")?; n.extra = format!("Cookie: {cookie}"); let (mut b, mut fine) = (vec![], false); // its settings are near the top; the rest is not waited for
    let _ = n.once(None, None, &mut |x| { b.extend_from_slice(x); let s = b.len().saturating_sub(x.len() + 4000); fine = fine || b[s..].windows(11).any(|w| w == b"\"LOGGED_IN\""); !(fine && x.windows(9).any(|w| w == b"</script>")) && b.len() < 1_500_000 }); account(cookie, &String::from_utf8_lossy(&b))
}
fn sign(l: &Login, time: u64) -> String { let mut h = [0u8; 20]; unsafe { let _ = BCryptHash(BCRYPT_SHA1_ALG_HANDLE, None, format!("{time} {} https://www.youtube.com", l.key).as_bytes(), &mut h); }
    let mut s = format!("Cookie: {}\r\nOrigin: https://www.youtube.com\r\nX-Origin: https://www.youtube.com\r\nX-Goog-AuthUser: {}\r\nAuthorization: SAPISIDHASH {time}_{}", l.cookie, l.user, h.iter().map(|x| format!("{x:02x}")).collect::<String>()); if !l.page.is_empty() { s += &format!("\r\nX-Goog-PageId: {}", l.page); } s }
fn time() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_secs()) }
/// A question to YouTube as its own page asks it. `fields`: JSON after the context. `once`: it changes something, so it must not be sent twice.
pub fn ask(what: &str, fields: &str, l: &Option<Arc<Login>>, once: bool) -> Option<J> {
    let mut n = Net::new(&format!("https://www.youtube.com/youtubei/v1/{what}?prettyPrint=false"))?; if let Some(l) = l { n.extra = sign(l, time()); } let body = format!("{{\"context\":{{\"client\":{{\"clientName\":\"WEB\",\"clientVersion\":\"2.20261201.00.00\",\"hl\":\"en\"}}}},{fields}}}"); let mut b = vec![];
    if once { n.once(None, Some(&body), &mut |x| { b.extend_from_slice(x); b.len() < 9_000_000 })?; } else { b = n.ask(None, Some(&body))?; } J::read(&String::from_utf8_lossy(&b)).filter(|j| *j.get("error") == J::No)
}
fn me() -> Option<Arc<Login>> { f(|p| if let Who::In(l) = &p.page.who { Some(l.clone()) } else { None }).flatten() }
/// The browser's answer: a login, or nothing.
pub fn lent(cookie: String) { let had = !cookie.is_empty(); away(move || who(cookie), move |l| { let refused = had && l.is_none(); let then = f(|p| { p.page.who = l.map_or(Who::Out, |l| Who::In(Arc::new(l))); p.page.then.take() }).flatten(); load(); if let Some(a) = then { f(|p| p.page.toast = None); if me().is_some() || a == Act::SignIn && !refused { act(a); } else { f(|p| p.open = None); super::show(Some(Side::Ask)); if refused { toast("YouTube did not accept the login Feather has. Please sign in again."); } } } }); }
/// Does `a` now if someone is logged in, else when that is known.
fn signed(a: &Act) -> bool { match f(|p| p.page.who.clone()) { Some(Who::In(_)) => true, Some(Who::Out) => { super::show(Some(Side::Ask)); false } Some(w) => { f(|p| { p.page.then = Some(a.clone()); p.page.who = Who::Asked; }); if w == Who::Unknown { f(|p| p.page.since = Some(Instant::now())); tell(LOGIN, 0); toast("Checking your YouTube login\u{2026}"); } false } None => false } }
/// YouTube says "fine" to some changes of somebody who is not logged in, and does nothing.
fn taken(d: &J) -> bool { d.first("loggedOut").num() == 0.0 && d.first("status").str() != "STATUS_FAILED" }
/// Sends a change. `back` undoes what was already shown if YouTube did not take it.
fn change(what: &'static str, fields: String, back: impl FnOnce(&mut Film) + Send + 'static) { let (l, id) = (me(), f(|p| p.id.clone())); away(move || ask(what, &fields, &l, true).is_some_and(|d| taken(&d)), move |ok| if !ok { f(|p| { if Some(&p.id) == id.as_ref() { back(p) } p.page.who = Who::Unknown; /* an old login: the next click gets it anew */ }); toast("YouTube did not take that. Try again, or use the globe button for its page."); lay(); }); }
/// Puts the video into the account's history, as the page does, unless nobody is logged in.
pub fn seen_it() { let (Some(l), Some(id)) = (me(), f(|p| (p.played && !std::mem::replace(&mut p.page.noted, true)).then(|| p.id.clone())).flatten()) else { return }; let at = now(); away(move || { let l = Some(l); let d = ask("player", &format!("\"videoId\":{}", quoted(&id)), &l, false)?; let u = d.first("videostatsPlaybackUrl").get("baseUrl").str().to_string(); if !u.starts_with("https://s.youtube.com/api/stats/playback?") && !u.starts_with("https://www.youtube.com/api/stats/playback?") { return None; }
    let n: String = format!("{:016x}", time().wrapping_mul(0x9e37_79b9_7f4a_7c15)); let mut n = Net::new(&format!("{u}&ver=2&cpn={n}&cmt={at:.1}&el=detailpage"))?; n.extra = sign(l.as_deref()?, time()); n.once(None, None, &mut |_| true) }, |_| {}); }

// ---- what is shown ----
/// What the field for writing is for.
#[derive(Clone, PartialEq, Debug)]
pub enum Pen { Search, Comment, Reply(String) }
#[derive(Default)]
pub struct Page { /** What is being looked for on the page, in small letters, and which of the places is shown. */ look: (String, usize), pub who: Who, /** Since when the login is being looked for. */ since: Option<Instant>, then: Option<Act>, pub info: Option<Info>, talk: Vec<Talk>, count: String, sorts: Vec<(String, String, bool)>, write: String, pub cards: Vec<Card>, more: String, asked: Vec<String>, bits: Vec<Bit>, high: i32, pub scroll: i32, aim: i32, hot: Act, whole: bool, pub wide: bool, pub auto: bool, pub video: RECT, talk_at: i32, pics: Vec<Pic>, load: Option<Sender<(String, i32, i32)>>, pub edit: Option<(isize, Pen)>, edit_at: RECT, busy: bool, toast: Option<(String, Instant)>, grab: Option<i32>, noted: bool, pub end: Option<Instant>, pub saves: Vec<(String, String, bool)> }
impl Page {
    pub fn new(auto: bool, wide: bool) -> Page { Page { auto, wide, ..Default::default() } }
    pub fn shown(&self) -> RECT { RECT { top: self.video.top - self.scroll, bottom: self.video.bottom - self.scroll, ..self.video } }
    pub fn edit_now(&self) -> Option<(isize, RECT)> { let r = self.edit_at; self.edit.as_ref().map(|e| (e.0, RECT { top: r.top - self.scroll, bottom: r.bottom - self.scroll, ..r })) }
}
struct Pic { url: String, w: i32, bits: Vec<u32> }
enum What { Text(String, DRAW_TEXT_FORMAT), Box(i32), Pic(String, i32) }
/// A thing on the page, in points from its top.
struct Bit { r: RECT, act: Act, what: What, font: u8, ink: u8 }
const INK: u8 = 0; const SOFT: u8 = 1; const MARK: u8 = 2; const BACK: u8 = 3; const FIELD: u8 = 4; const HOT: u8 = 5;
fn colour(k: &Look, n: u8) -> COLORREF { [k.ink, k.soft, k.mark, k.back, k.field, k.hot][n as usize] }
fn rect(x: i32, y: i32, w: i32, h: i32) -> RECT { RECT { left: x, top: y, right: x + w, bottom: y + h } }
fn holds(r: &RECT, x: i32, y: i32) -> bool { x >= r.left && x < r.right && y >= r.top && y < r.bottom }

/// Gets the page around the video. The video does not wait for it.
pub fn load() {
    let Some((id, list, l)) = f(|p| { let g = &mut p.page; g.noted = false; (p.id.clone(), p.list.clone(), if let Who::In(l) = &g.who { Some(l.clone()) } else { None }) }) else { return }; let same = id.clone();
    away(move || { let d = ask("next", &format!("\"videoId\":{}{}", quoted(&id), if list.is_empty() { String::new() } else { format!(",\"playlistId\":{}", quoted(&list)) }), &l, false)?; Some((info(&d), cards(&d), playlist(&d))) },
        move |r| { f(|p| if p.id == same { if let Some((i, (c, more), items)) = r { p.page.asked.clear(); p.page.info = i; p.page.cards = c; p.page.more = more; if !p.list.is_empty() && !items.is_empty() { p.items = items; } } }); lay(); again(); });
}
/// Another video: the page starts at its top again.
pub fn reset() { pen(None); f(|p| { let g = &mut p.page; g.asked.clear(); g.talk.clear(); g.count.clear(); g.sorts.clear(); g.write.clear(); g.info = None; g.cards.clear(); g.more.clear(); g.scroll = 0; g.aim = 0; g.whole = false; g.end = None; g.hot = Act::None; }); load(); lay(); }
fn talk() { let Some((t, l, id)) = f(|p| { let g = &mut p.page; let t = g.info.as_ref().map(|i| i.talk.clone()).filter(|t| !t.is_empty() && !g.asked.contains(t))?; g.asked.push(t.clone()); Some((t, if let Who::In(l) = &g.who { Some(l.clone()) } else { None }, p.id.clone())) }).flatten() else { return }; sorted(t, l, id); }
fn sorted(t: String, l: Option<Arc<Login>>, id: String) { let key = t.clone(); away(move || { let d = ask("next", &format!("\"continuation\":{}", quoted(&t)), &l, false)?; let h = d.first("commentsHeaderRenderer"); Some((comments(&d, 0), runs(h.get("countText")), h.first("subMenuItems").list().iter().map(|s| (s.get("title").str().to_string(), s.first("token").str().to_string(), s.get("selected").num() != 0.0)).collect::<Vec<_>>(), h.first("createCommentEndpoint").get("createCommentParams").str().to_string())) },
    move |r| { f(|p| if p.id == id { let g = &mut p.page; if let Some((t, n, s, w)) = r { g.talk = t; if !n.is_empty() { g.count = n; } else if g.count.is_empty() { g.count = "Comments are turned off".into(); } if !s.is_empty() { g.sorts = s; } if !w.is_empty() { g.write = w; } } else { g.asked.retain(|a| *a != key); g.count = "The comments did not load".into(); } }); lay(); }); }
/// Replies under their comment, or the next comments in the place of the line that asked for them. The same for suggestions.
fn more(token: String) {
    let Some((id, l, deep, video)) = f(|p| { let g = &mut p.page; if g.asked.contains(&token) { return None; } g.asked.push(token.clone()); let video = g.more == token; let deep = g.talk.iter_mut().find(|t| t.token == token).map(|t| { t.count = "Loading\u{2026}".into(); t.deep }); Some((p.id.clone(), if let Who::In(l) = &g.who { Some(l.clone()) } else { None }, deep.unwrap_or(0), video)) }).flatten() else { return }; let t = token.clone(); if !video { lay(); }
    away(move || { let d = ask("next", &format!("\"continuation\":{}", quoted(&t)), &l, false)?; Some(if video { (vec![], cards(&d)) } else { (comments(&d, deep), (vec![], String::new())) }) }, move |r| { f(|p| if p.id == id { let g = &mut p.page; if video { g.more.clear(); if let Some((_, (c, m))) = r { g.cards.extend(c); g.more = m; } } else if let Some(i) = g.talk.iter().position(|t| t.token == token) { match r { Some((v, _)) => { g.talk.splice(i..=i, v); } None => { g.talk[i].count = "Did not load. Try again".into(); g.asked.retain(|a| *a != token); } } } }); lay(); });
}
pub fn toast(s: &str) { f(|p| p.page.toast = Some((s.into(), Instant::now()))); root(); }
fn root() { unsafe { let _ = InvalidateRect(f(|p| p.h), None, false); } }

// ---- where everything is ----
struct Lay { d: HDC, fonts: [HFONT; 7], dpi: i32, bits: Vec<Bit> }
impl Lay {
    fn z(&self, n: i32) -> i32 { n * self.dpi / 96 }
    fn size(&self, s: &str, font: u8, w: i32) -> (i32, i32) { let mut r = RECT { right: w.max(1), ..Default::default() }; super::text(self.d, self.fonts[font as usize], COLORREF(0), s, &mut r, DT_CALCRECT | if w > 0 { DT_WORDBREAK | DT_EDITCONTROL } else { DT_SINGLELINE }); (r.right, r.bottom) }
    /// Text of at most `lines` lines (0: all of them). Gives its height.
    fn text(&mut self, s: &str, font: u8, ink: u8, x: i32, y: i32, w: i32, lines: i32, act: Act) -> i32 { if s.is_empty() || w < 1 { return 0; } let mut few = String::new(); // a last line that is cut off would else swallow the ones after it
        let s = if lines > 1 { let most = self.size("X", font, 0).1 * lines; for l in s.lines() { if !few.is_empty() { if self.size(&few, font, w).1 >= most { few.push('\u{2026}'); break; } few.push('\n'); } few += l; } few.as_str() } else { s }; let h = if lines == 1 { self.size("X", font, 0).1 } else { let all = self.size(s, font, w).1; if lines > 0 { all.min(self.size("X", font, 0).1 * lines) } else { all } };
        self.bits.push(Bit { r: rect(x, y, w, h), act, what: What::Text(s.into(), if lines == 1 { DT_SINGLELINE | DT_END_ELLIPSIS } else { DT_WORDBREAK | DT_EDITCONTROL | DT_END_ELLIPSIS }), font, ink }); h }
    fn boxed(&mut self, r: RECT, radius: i32, ink: u8, act: Act) { self.bits.push(Bit { r, act, what: What::Box(radius), font: 0, ink }); }
    fn mid(&mut self, s: &str, font: u8, ink: u8, r: RECT, act: Act) { self.bits.push(Bit { r, act, what: What::Text(s.into(), DT_SINGLELINE | DT_CENTER | DT_VCENTER), font, ink }); }
    fn pic(&mut self, url: &str, r: RECT, radius: i32, act: Act) { self.boxed(r, radius, FIELD, act.clone()); if !url.is_empty() { self.bits.push(Bit { r, act, what: What::Pic(url.into(), radius), font: 0, ink: 0 }); } else if radius * 2 >= r.bottom - r.top { self.mid("\u{E77B}", 3, SOFT, r, act); } }
    /// A round button. Gives its width.
    fn pill(&mut self, icon: &str, s: &str, strong: bool, x: i32, y: i32, h: i32, act: Act) -> i32 { let i = if icon.is_empty() { 0 } else { self.z(18) }; let t = if s.is_empty() { 0 } else { self.size(s, 6, 0).0 }; let gap = if i > 0 && t > 0 { self.z(6) } else { 0 }; let side = self.z(if t > 0 { 14 } else { 9 }); let w = i + gap + t + 2 * side; let ink = if strong { BACK } else { INK };
        self.boxed(rect(x, y, w, h), h / 2, if strong { INK } else { FIELD }, act.clone()); if i > 0 { self.mid(icon, 3, ink, rect(x + side, y, i, h), act.clone()); } if t > 0 { self.mid(s, 6, ink, rect(x + side + i + gap, y, t + 2, h), act); } w }
    /// Text whose links and times can be clicked.
    fn rich(&mut self, s: &str, x: i32, mut y: i32, w: i32) -> i32 { let top = y; for l in s.lines() { if l.trim().is_empty() { y += self.size("X", 0, 0).1; continue; } let a = target(l); y += self.text(l, 0, if a == Act::None { INK } else { MARK }, x, y, w, 0, a); } y - top }
}
/// Where a line of text leads: its first address, or a time of the video.
fn target(l: &str) -> Act { for w in l.split_whitespace() { if w.starts_with("https://") || w.starts_with("http://") { return Act::Link(w.trim_end_matches(['.', ',', ')', ';']).into()); } let t = w.trim_matches(|c: char| !c.is_ascii_digit()); let n: Vec<&str> = t.split(':').collect(); if (2..4).contains(&n.len()) && n.iter().all(|p| (1..3).contains(&p.len()) && p.bytes().all(|c| c.is_ascii_digit())) && n.last().is_some_and(|p| p.len() == 2) { return Act::Seek(n.iter().fold(0, |a, p| a * 60 + p.parse::<u32>().unwrap_or(0))); } } Act::None }
/// Puts everything in its place for the size of the window. Gives the height of the page.
pub fn lay() {
    let Some((h, edit)) = f(|p| (p.h, p.page.edit.clone())) else { return }; let (w, high) = super::size(h); if w < 1 { return; } let d = unsafe { GetDC(Some(h)) }; let old = unsafe { SelectObject(d, GetStockObject(DEFAULT_GUI_FONT)) };
    f(|p| { let mut b = Lay { d, fonts: p.fonts, dpi: p.dpi, bits: vec![] }; let z = |n: i32| n * p.dpi / 96; let g = &mut p.page; let (m, right) = (z(24), z(402)); let (w, bar) = (w - z(12), z(46)); let two = w >= z(1000) && !g.wide;
        // The head: YouTube's start page, search, account.
        let head = z(56); let hy = z(10); let hh = z(36); b.mid("\u{E80F}", 3, INK, rect(m - z(10), hy, z(36), hh), Act::Home); b.text("YouTube", 2, INK, m + z(30), hy + z(7), z(90), 1, Act::Home); let sw = (w - z(360)).clamp(z(120), z(560)); let sx = ((w - sw) / 2).max(z(150)); b.boxed(rect(sx, hy, sw, hh), hh / 2, FIELD, Act::Search); b.mid("\u{E721}", 3, SOFT, rect(sx + sw - z(40), hy, z(36), hh), Act::Find);
        if matches!(edit, Some((_, Pen::Search))) { g.edit_at = rect(sx + z(16), hy + z(8), sw - z(60), hh - z(14)); } else { b.text("Search", 0, SOFT, sx + z(16), hy + z(8), sw - z(60), 1, Act::Search); }
        let mine = g.info.as_ref().map(|i| i.me.clone()).unwrap_or_default(); if matches!(g.who, Who::In(_)) { b.pic(&mine, rect(w - m - z(32), hy + z(2), z(32), z(32)), z(16), Act::None); } else { let t = b.size("Sign in", 6, 0).0 + z(52); if w - m - t > sx + sw { b.pill("\u{E77B}", "Sign in", false, w - m - t, hy, hh, Act::SignIn); } }
        // The video. Below it there is always room for the title.
        let most = (high - head - bar - z(96)).max(z(180)); let edge = if g.wide || w < z(640) { 0 } else { m }; let mut pw = if two { w - right - 3 * m } else { w - 2 * edge }; let vh = (pw * 9 / 16).min(most); if two { pw = pw.min(vh * 16 / 9).max(z(480)); } let x = if two { (w - pw - m - right) / 2 } else { edge }; let vh = vh.min(pw * 9 / 16); g.video = rect(x, head, pw, vh); let mut y = head + vh + bar + z(12);
        let (x, pw) = if two { (x, pw) } else { let e = m.min(w / 20); (e, w - 2 * e) }; let (rx, mut ry) = if two { (x + pw + m, head) } else { (x, 0) }; let rw = if two { right } else { pw };
        if let Some(i) = &g.info {
            y += b.text(&i.title, 5, INK, x, y, pw, 0, Act::None) + z(10); let chan = Act::Chan(if i.chan.is_empty() { format!("/channel/{}", i.cid) } else { i.chan.clone() }); let hi = z(40);
            b.pic(&i.face, rect(x, y, hi, hi), hi / 2, chan.clone()); let most = (pw - z(200)).min(z(220)).max(z(60)); let n = b.size(&i.who, 2, 0).0.max(b.size(&i.subs, 1, 0).0).min(most) + z(2); b.text(&i.who, 2, INK, x + z(52), y, n, 1, chan); b.text(&i.subs, 1, SOFT, x + z(52), y + z(21), n, 1, Act::None);
            let s = b.pill(if i.joined { "\u{EA8F}" } else { "" }, if i.joined { "Subscribed" } else { "Subscribe" }, !i.joined, x + z(68) + n, y + z(2), z(36), Act::Sub(!i.joined));
            // Likes and the rest at the right, or on a line of their own.
            let from = b.bits.len(); let (mut bx, by) = (0, y + z(2)); for (icon, t, on, a) in [("\u{E8E1}", if i.likes.is_empty() { "Like" } else { i.likes.as_str() }, i.liked == 1, Act::Like(if i.liked == 1 { 0 } else { 1 })), ("\u{E8E0}", "", i.liked == 2, Act::Like(if i.liked == 2 { 0 } else { 2 })), ("\u{E72D}", "Share", false, Act::Share), ("\u{E8F4}", "Save", false, Act::Save)] { bx += b.pill(icon, t, on, bx, by, z(36), a) + z(8); }
            let all = bx - z(8); let (dx, dy) = if x + z(84) + n + s + all <= x + pw { (x + pw - all, 0) } else { (x, z(48)) }; for k in &mut b.bits[from..] { k.r.left += dx; k.r.right += dx; k.r.top += dy; k.r.bottom += dy; } y += hi + dy + z(12);
            // The description, three lines of it until it is clicked.
            let about = if p.found.about.is_empty() { &i.about } else { &p.found.about }; let at = b.bits.len(); b.boxed(rect(x, y, pw, 0), z(12), FIELD, Act::None); let (ax, aw) = (x + z(12), pw - z(24)); y += z(12); y += b.text(format!("{}   {}", i.views, i.date).trim(), 6, INK, ax, y, aw, 1, Act::None) + z(4);
            if g.whole { y += b.rich(about, ax, y, aw) + z(10); y += b.text("Show less", 6, INK, ax, y, z(90), 1, Act::Whole(String::new())); } else { y += b.text(about, 0, INK, ax, y, aw, 3, Act::None); if !about.is_empty() { y += z(4); y += b.text("Show more", 6, INK, ax, y, z(90), 1, Act::Whole(String::new())); } } y += z(12); b.bits[at].r.bottom = y; if !g.whole { b.bits[at].act = Act::Whole(String::new()); } y += z(20);
        } else { y += b.text(&p.found.title, 5, INK, x, y, pw, 0, Act::None) + z(20); }
        // The playlist and the suggestions: at the right, or before the comments.
        if !two { ry = y; }
        if !p.items.is_empty() { let at = b.bits.len(); b.boxed(rect(rx, ry, rw, 0), z(12), FIELD, Act::None); ry += z(12); let here = p.items.iter().position(|i| i.0 == p.id); ry += b.text(&format!("Playlist   {} / {}", here.map_or(0, |i| i + 1), p.items.len()), 6, INK, rx + z(12), ry, rw - z(24), 1, Act::None) + z(8);
            let from = here.unwrap_or(0).saturating_sub(2); for (i, x) in p.items.iter().enumerate().skip(from).take(if g.asked.iter().any(|a| a == "list") { usize::MAX } else { 7 }) { let a = Act::Play(x.0.clone()); let on = Some(i) == here; b.boxed(rect(rx + z(4), ry, rw - z(8), z(62)), z(8), if on { HOT } else { FIELD }, a.clone()); b.pic(&thumb(&x.0), rect(rx + z(10), ry + z(4), z(96), z(54)), z(6), a.clone()); b.text(&x.1, 6, INK, rx + z(116), ry + z(4), rw - z(130), 2, a.clone()); b.text(&x.2, 1, SOFT, rx + z(116), ry + z(42), rw - z(130), 1, a); ry += z(64); }
            if p.items.len() > 7 && !g.asked.iter().any(|a| a == "list") { ry += z(6); ry += b.text("Show the whole playlist", 6, INK, rx + z(12), ry, rw - z(24), 1, Act::All); } ry += z(12); b.bits[at].r.bottom = ry; ry += z(16); }
        if !g.cards.is_empty() { b.text("Up next", 2, INK, rx, ry, z(120), 1, Act::None); let t = b.size("Autoplay", 1, 0).0; b.text("Autoplay", 1, SOFT, rx + rw - z(44) - t, ry + z(2), t + 2, 1, Act::Auto); b.boxed(rect(rx + rw - z(36), ry + z(1), z(36), z(18)), z(9), if g.auto { MARK } else { HOT }, Act::Auto); b.boxed(rect(rx + rw - if g.auto { z(16) } else { z(34) }, ry + z(3), z(14), z(14)), z(7), BACK, Act::Auto); ry += z(32); }
        let (tw, th) = (z(168), z(94)); for c in &g.cards { let a = if c.list.is_empty() { Act::Play(c.id.clone()) } else { Act::Mix(c.id.clone(), c.list.clone()) }; b.boxed(rect(rx - z(4), ry - z(4), rw + z(8), th + z(8)), z(10), BACK, a.clone()); b.pic(&thumb(&c.id), rect(rx, ry, tw, th), z(8), a.clone());
            if !c.len.is_empty() { let (n, k) = b.size(&c.len, 1, 0); let r = rect(rx + tw - n - z(12), ry + th - k - z(6), n + z(8), k + z(2)); b.boxed(r, z(4), BACK, a.clone()); b.mid(&c.len, 1, INK, r, a.clone()); } let (tx, n) = (rx + tw + z(8), rw - tw - z(8)); let mut t = ry; t += b.text(&c.title, 6, INK, tx, t, n, 2, a.clone()) + z(4); t += b.text(&c.who, 1, SOFT, tx, t, n, 1, a.clone()) + z(1); b.text(&c.line, 1, SOFT, tx, t, n, 1, a); ry += th + z(10); }
        if !two { y = ry + z(16); if !g.more.is_empty() && !g.cards.is_empty() { y += b.text("Show more videos", 6, INK, x, y, pw, 1, Act::More(g.more.clone())) + z(20); } } let right_end = ry;
        // Comments.
        g.talk_at = if g.info.as_ref().is_some_and(|i| !i.talk.is_empty()) { y } else { i32::MAX }; if g.info.is_some() { let t = if g.talk_at == i32::MAX { "Comments are turned off" } else if g.count.is_empty() { "Comments" } else { &g.count }; let n = b.size(t, 5, 0).0; b.text(t, 5, INK, x, y, n + 2, 1, Act::None); let mut sx = x + n + z(24); for (s, k, on) in &g.sorts { sx += b.pill("", s, *on, sx, y - z(2), z(28), Act::Sort(k.clone())) + z(6); } y += z(40); }
        let pen = edit.as_ref().map(|e| &e.1); let field = |b: &mut Lay, at: &mut RECT, x: i32, y: i32, w: i32, s: &str| { b.boxed(rect(x, y, w, z(84)), z(10), FIELD, Act::None); *at = rect(x + z(10), y + z(8), w - z(20), z(68)); let t = b.size(s, 6, 0).0 + z(28); b.pill("", s, true, x + w - t, y + z(92), z(32), Act::Send); let c = b.size("Cancel", 6, 0).0 + z(28); b.pill("", "Cancel", false, x + w - t - c - z(8), y + z(92), z(32), Act::Cancel); z(136) };
        if !g.sorts.is_empty() { b.pic(&mine, rect(x, y, z(40), z(40)), z(20), Act::None); if pen == Some(&Pen::Comment) { y += field(&mut b, &mut g.edit_at, x + z(56), y, pw - z(56), "Comment"); } else { b.boxed(rect(x + z(56), y, pw - z(56), z(40)), z(20), FIELD, Act::Write); b.text("Add a comment\u{2026}", 0, SOFT, x + z(72), y + z(10), pw - z(90), 1, Act::Write); y += z(56); } }
        for t in &g.talk { let s = x + z(56) * t.deep; let n = z(if t.deep > 0 { 24 } else { 40 }); let tx = s + n + z(16); let tw = x + pw - tx; if t.id.is_empty() { y += b.text(&t.count, 6, MARK, if t.deep > 0 { s } else { x }, y, tw, 1, Act::More(t.token.clone())) + z(16); continue; }
            b.pic(&t.face, rect(s, y, n, n), n / 2, Act::Chan(format!("/{}", t.who))); if !t.pin.is_empty() { y += b.text(&t.pin, 1, SOFT, tx, y, tw, 1, Act::None); } let wn = b.size(&t.who, 6, 0).0.min(tw * 2 / 3) + 2; b.text(&t.who, 6, INK, tx, y, wn, 1, Act::Chan(format!("/{}", t.who))); y += b.text(&t.when, 1, SOFT, tx + wn + z(8), y + 1, tw - wn - z(8), 1, Act::None) + z(4);
            let line = b.size("X", 0, 0).1; if !t.all && b.size(&t.text, 0, tw).1 > line * 5 { y += b.text(&t.text, 0, INK, tx, y, tw, 4, Act::Whole(t.id.clone())) + z(2); y += b.text("Read more", 6, SOFT, tx, y, tw.min(z(120)), 1, Act::Whole(t.id.clone())); } else { y += b.rich(&t.text, tx, y, tw); } y += z(4);
            let k = z(28); let mut bx = tx - z(6); for (icon, v) in [("\u{E8E1}", 1u8), ("\u{E8E0}", 2)] { let a = Act::Vote(t.id.clone(), if t.state == v { 0 } else { v }); let r = rect(bx, y, k, k); b.boxed(r, k / 2, BACK, a.clone()); b.mid(icon, 3, if t.state == v { MARK } else { INK }, r, a.clone()); bx += k; if v == 1 { let n = b.size(&t.likes, 1, 0).0; b.mid(&t.likes, 1, SOFT, rect(bx, y, n + z(4), k), a); bx += n + z(10); } }
            let n = b.size("Reply", 6, 0).0 + z(20); let r = rect(bx + z(4), y, n, k); let a = Act::Reply(t.id.clone()); b.boxed(r, k / 2, BACK, a.clone()); b.mid("Reply", 6, INK, r, a); y += k + z(12); if pen == Some(&Pen::Reply(t.id.clone())) { y += field(&mut b, &mut g.edit_at, tx, y, tw, "Reply"); } }
        g.bits = b.bits; g.high = y.max(if two { right_end } else { 0 }) + z(24); let most = (g.high - high).max(0); g.scroll = g.scroll.clamp(0, most); g.aim = g.aim.clamp(0, most); });
    unsafe { SelectObject(d, old); ReleaseDC(Some(h), d); } place(); near(); told();
}
/// What can be clicked and where, for the tests.
fn told() { if let Ok(n) = std::env::var("FEATHER_FILM") { let s = f(|p| p.page.bits.iter().filter(|b| b.act != Act::None).map(|b| format!("{},{},{},{}\t{:?}\t{}\n", b.r.left, b.r.top - p.page.scroll, b.r.right, b.r.bottom - p.page.scroll, b.act, if let What::Text(s, _) = &b.what { s.replace('\n', " ") } else { String::new() })).collect::<String>()); let _ = std::fs::write(n, s.unwrap_or_default()); } // the variable is for tests
}
fn thumb(id: &str) -> String { format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg") }
/// Gets what is about to be seen: comments, more suggestions, pictures. Lets the pictures go that are far away.
fn near() {
    let Some((h, full)) = f(|p| (p.h, p.full)) else { return }; if full { return; } let (_, high) = super::size(h); let Some((first, next)) = f(|p| { let g = &mut p.page; let end = g.scroll + high; let first = g.talk_at < end; let mut next = vec![]; if g.scroll > 0 && g.high < end + high { if let Some(t) = g.talk.last().filter(|t| t.id.is_empty() && t.deep == 0) { next.push(t.token.clone()); } } if g.scroll > 0 && !g.more.is_empty() && g.video.right < g.bits.iter().filter(|b| matches!(b.act, Act::Auto)).map(|b| b.r.left).max().unwrap_or(0) && g.bits.iter().filter(|b| matches!(b.act, Act::Play(_) | Act::Mix(..))).map(|b| b.r.bottom).max().unwrap_or(0) < end + high { next.push(g.more.clone()); } (first, next) }) else { return };
    if first { talk(); } for t in next { more(t); }
    f(|p| { let h = p.h.0 as isize; let g = &mut p.page; let (top, end) = (g.scroll - high / 3, g.scroll + high + high / 3); let want: Vec<(String, i32, i32)> = g.bits.iter().filter(|b| b.r.bottom > top && b.r.top < end).filter_map(|b| if let What::Pic(u, _) = &b.what { Some((u.clone(), b.r.right - b.r.left, b.r.bottom - b.r.top)) } else { None }).collect();
        if let Ok(mut l) = WANT.lock() { *l = want.iter().map(|w| w.0.clone()).collect(); } g.pics.retain(|p| want.iter().any(|w| w.0 == p.url && w.1 == p.w)); for w in want { if g.pics.iter().any(|p| p.url == w.0 && p.w == w.1) { continue; } g.pics.push(Pic { url: w.0.clone(), w: w.1, bits: vec![] }); let w = match &g.load { Some(l) => match l.send(w) { Ok(()) => continue, Err(e) => e.0 }, None => w }; let (to, jobs) = channel(); let _ = to.send(w); g.load = Some(to); std::thread::spawn(move || loader(h, jobs)); } });
}
/// The pictures that can be seen now. What was only scrolled past is not fetched.
static WANT: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(vec![]);
/// Gets pictures one after another, and ends when there was nothing to do for a while.
fn loader(h: isize, jobs: Receiver<(String, i32, i32)>) { unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); } let mut nets: Vec<Net> = vec![];
    while let Ok((url, w, high)) = jobs.recv_timeout(Duration::from_secs(5)) { let Some((host, path)) = split(&url) else { continue }; if !WANT.lock().is_ok_and(|l| l.contains(&url)) { continue; } if !["i.ytimg.com", "yt3.ggpht.com", "yt3.googleusercontent.com"].contains(&host.as_str()) { continue; } let i = match nets.iter().position(|n| n.host == host) { Some(i) => i, None => { let Some(n) = Net::new(&url) else { continue }; nets.push(n); nets.len() - 1 } };
        let n = &mut nets[i]; n.path = path; n.host = host; let mut b = vec![]; for _ in 0..2 { b.clear(); if n.once(None, None, &mut |x| { b.extend_from_slice(x); b.len() < 3_000_000 }).is_some() { break; } b.clear(); } let bits = decode(&b, w, high).unwrap_or_default(); let j: Box<Job> = Box::new(Box::new(move || { let r = f(|p| { let g = &mut p.page; for q in g.pics.iter_mut().filter(|q| q.url == url && q.w == w) { q.bits = bits.clone(); } let s = g.scroll; g.bits.iter().filter(|b| matches!(&b.what, What::Pic(u, _) if *u == url)).map(|b| RECT { top: b.r.top - s, bottom: b.r.bottom - s, ..b.r }).collect::<Vec<_>>() }).unwrap_or_default(); let h = f(|p| p.h); for r in r { unsafe { let _ = InvalidateRect(h, Some(&r), false); } } })); post(h, DO, 0, Box::into_raw(j) as isize); } }
fn decode(b: &[u8], w: i32, h: i32) -> Option<Vec<u32>> { if b.is_empty() { return None; } unsafe { let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?; let s = f.CreateStream().ok()?; s.InitializeFromMemory(b).ok()?; let b = crate::icon::fit(&f, &f.CreateDecoderFromStream(&s, std::ptr::null(), WICDecodeMetadataCacheOnDemand).ok()?.GetFrame(0).ok()?, w, h).ok()?; Some(b.chunks_exact(4).map(|p| p[0] as u32 | (p[1] as u32) << 8 | (p[2] as u32) << 16).collect()) } }

// ---- drawing ----
/// Draws what needs it, a strip at a time: one picture of the whole window would be the biggest thing in memory.
pub fn paint(d: HDC, area: &RECT, w: i32, high: i32) {
    let sought = f(|p| places(&p.page).get(p.page.look.1).copied()).flatten();
    const STRIP: i32 = 96; let mut y = area.top; while y < area.bottom { let n = STRIP.min(area.bottom - y); let Some(c) = crate::Canvas::new(d, w, n) else { return }; let old = unsafe { SelectObject(c.dc, GetStockObject(DEFAULT_GUI_FONT)) };
        f(|p| { let k = p.look; let full = p.full; block(c.dc, if full { COLORREF(0) } else { k.back }, 0, 0, w, n); let g = &p.page; let up = g.scroll + y;
            if !full { let v = RECT { top: g.video.top - up, bottom: g.video.bottom - up, ..g.video }; block(c.dc, COLORREF(0), v.left, v.top, v.right, v.bottom); let said = if p.mini.is_some() { "Playing in the miniplayer. Click here to bring it back." } else { p.said.as_str() }; if !said.is_empty() { super::text(c.dc, p.fonts[0], COLORREF(0x9a9a9a), said, &mut v.clone(), DT_SINGLELINE | DT_CENTER | DT_VCENTER); }
                for b in &g.bits { if b.r.bottom <= up || b.r.top >= up + n { continue; } let r = RECT { top: b.r.top - up, bottom: b.r.bottom - up, ..b.r }; let hot = b.act != Act::None && b.act == g.hot; match &b.what {
                    What::Text(s, how) => { super::text(c.dc, p.fonts[b.font as usize], colour(&k, b.ink), s, &mut r.clone(), *how); if !g.look.0.is_empty() { found(&c, p, sought, b, s, &r, *how); } }
                    What::Box(radius) => { let ink = if hot && (b.ink == BACK && b.r.right - b.r.left > 20 || b.ink == FIELD && *radius > 12 * p.dpi / 96) { HOT } else { b.ink }; c.round(&r, *radius, colour(&k, ink)); }
                    What::Pic(u, radius) => if let Some(q) = g.pics.iter().find(|q| q.url == *u && q.w == r.right - r.left && !q.bits.is_empty()) { c.picture(&r, *radius, &q.bits); } } }
                let all = g.high - high; if all > 0 { let (t, n) = thumb_at(g, high); c.round(&rect(w - 9 * p.dpi / 96, t - y, 6 * p.dpi / 96, n), 3 * p.dpi / 96, if g.grab.is_some() { k.soft } else { k.hot }); }
                if let Some((s, _)) = &g.toast { let z = |n: i32| n * p.dpi / 96; let mut r = RECT { right: w, ..Default::default() }; super::text(c.dc, p.fonts[0], k.back, s, &mut r, DT_SINGLELINE | DT_CALCRECT); let r = rect(z(20), high - z(60) - y, (r.right + z(32)).min(w - z(40)), z(40)); c.round(&r, z(8), k.ink); super::text(c.dc, p.fonts[0], k.back, s, &mut RECT { left: r.left + z(16), right: r.right - z(8), ..r }, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS); }
            } else { super::text(c.dc, p.fonts[0], COLORREF(0x9a9a9a), &p.said, &mut RECT { left: 0, top: -y, right: w, bottom: high - y }, DT_SINGLELINE | DT_CENTER | DT_VCENTER); } });
        unsafe { let _ = BitBlt(d, 0, y, w, n, Some(c.dc), 0, 0, SRCCOPY); SelectObject(c.dc, old); } y += n; }
}
fn thumb_at(g: &Page, high: i32) -> (i32, i32) { let n = (high as i64 * high as i64 / g.high.max(1) as i64).max(40) as i32; ((g.scroll as i64 * (high - n) as i64 / (g.high - high).max(1) as i64) as i32, n) }

// ---- finding ----
/// Marks the word in a line of the page; in longer text an edge shows where it is.
fn found(c: &crate::Canvas, p: &Film, at: Option<RECT>, b: &Bit, s: &str, r: &RECT, how: DRAW_TEXT_FORMAT) {
    let (g, k, z) = (&p.page, p.look, |n: i32| n * p.dpi / 96); let low = s.to_lowercase(); let Some(from) = low.find(&g.look.0) else { return }; let here = at == Some(b.r); let font = p.fonts[b.font as usize];
    if how.0 & DT_SINGLELINE.0 == 0 || how.0 & (DT_CENTER | DT_RIGHT).0 != 0 { c.round(&RECT { left: r.left - z(7), right: r.left - z(4), ..*r }, z(1), if here { k.mark } else { k.hot }); return; }
    let (skip, len) = (low[..from].chars().count(), g.look.0.chars().count()); let before: String = s.chars().take(skip).collect(); let word: String = s.chars().skip(skip).take(len).collect(); let wide = |t: &str| { let mut q = RECT::default(); super::text(c.dc, font, k.ink, t, &mut q, DT_SINGLELINE | DT_CALCRECT); q.right };
    let l = r.left + if before.is_empty() { 0 } else { wide(&before) }; let q = RECT { left: l, right: (l + wide(&word)).min(r.right), ..*r }; if q.right <= q.left { return; } c.round(&q, z(3), if here { k.soft } else { k.hot }); super::text(c.dc, font, if here { k.back } else { k.ink }, &word, &mut q.clone(), how);
}
/// Where the word is, from the top of the page.
fn places(g: &Page) -> Vec<RECT> { if g.look.0.is_empty() { return vec![]; } let mut v: Vec<RECT> = g.bits.iter().filter(|b| matches!(&b.what, What::Text(s, _) if s.to_lowercase().contains(&g.look.0))).map(|b| b.r).collect(); v.sort_by_key(|r| (r.top, r.left)); v }
/// "step, tab, word": a new word with step 0, else on to the next place or back.
pub fn find(s: &str) {
    let Some((step, word)) = s.split_once('\t') else { return }; let Some(h) = f(|p| p.h) else { return }; let (_, high) = super::size(h);
    let Some((i, n, by)) = f(|p| { let g = &mut p.page; if step == "0" { g.look = (word.trim().to_lowercase(), 0); } let v = places(g); let n = v.len(); if n == 0 { return (0, 0, 0); } g.look.1 = match step { "0" => v.iter().position(|r| r.top >= g.scroll).unwrap_or(0), "1" => (g.look.1 + 1) % n, _ => (g.look.1.min(n) + n - 1) % n }; let r = v[g.look.1]; (g.look.1 + 1, n, if r.top < g.aim || r.bottom > g.aim + high { r.top - high / 2 - g.aim } else { 0 }) }) else { return };
    tell(FOUND, (i.min(0x7fff) << 16 | n.min(0xffff)) as isize); root(); if by != 0 { roll(by); }
}

// ---- moving ----
pub fn roll(by: i32) { let Some(h) = f(|p| p.h) else { return }; let (_, high) = super::size(h); f(|p| { let g = &mut p.page; g.aim = (g.aim + by).clamp(0, (g.high - high).max(0)); }); unsafe { SetTimer(Some(h), 2, 10, None); } step(); }
/// One picture of the way to where the wheel wants to be. What is on the screen moves along; only the new part is drawn.
pub fn step() {
    let Some((h, by, done, fixed, dpi)) = f(|p| { let g = &mut p.page; let d = g.aim - g.scroll; let by = if d.abs() < 4 { d } else { d / 4 + d.signum() }; g.scroll += by; (p.h, by, g.scroll == g.aim, g.toast.is_some(), p.dpi) }) else { return }; let (w, high) = super::size(h);
    if by != 0 { unsafe { ScrollWindowEx(h, 0, -by, None, None, None, None, SW_INVALIDATE | SW_SCROLLCHILDREN); let _ = InvalidateRect(Some(h), Some(&RECT { left: w - 10 * dpi / 96, top: 0, right: w, bottom: high }), false); if fixed { let _ = InvalidateRect(Some(h), Some(&RECT { left: 0, top: high - 200 * dpi / 96, right: w, bottom: high }), false); } let _ = UpdateWindow(h); } } if done { unsafe { let _ = KillTimer(Some(h), 2); } place(); near(); told(); } else if by != 0 { near_pics(); }
}
fn near_pics() { static N: AtomicU32 = AtomicU32::new(0); if N.fetch_add(1, Ordering::Relaxed) % 6 == 0 { near(); } }
/// Several times a second: messages go, the next video comes.
pub fn tick() {
    if f(|p| p.page.who == Who::Asked && p.page.since.is_some_and(|s| s.elapsed().as_secs() >= 20)) == Some(true) { f(|p| p.page.since = None); lent(String::new()); } // no answer: then it is a matter for Google's page
    if f(|p| if p.page.toast.as_ref().is_some_and(|t| t.1.elapsed().as_secs() >= 5) { p.page.toast = None; true } else { false }) == Some(true) { root(); } if now() > 3.0 { seen_it(); }
    if f(|p| p.page.who == Who::Unknown && !p.page.asked.iter().any(|a| a == "first") && p.born.elapsed().as_millis() > if p.lends { 2500 } else { 0 }) == Some(true) { f(|p| p.page.asked.push("first".into())); if f(|p| p.page.info.is_none()) == Some(true) { load(); f(|p| p.page.asked.push("first".into())); } }
    if let Some(Some((left, title))) = f(|p| { let e = p.page.end?; Some((6 - e.elapsed().as_secs() as i64, p.page.cards.first().map(|c| c.title.clone())?)) }) { if left <= 0 { f(|p| p.page.end = None); forward(); } else { super::note(&format!("Next in {left}: {title}")); } }
}
/// The next video of the playlist, else the first suggestion.
pub fn forward() -> bool { if super::next(1) { return true; } let c = f(|p| p.page.cards.iter().find(|c| c.list.is_empty() && c.id != p.id).map(|c| c.id.clone())).flatten(); if let Some(c) = &c { f(|p| { p.list.clear(); p.items.clear(); }); super::play(c); } c.is_some() }

// ---- mouse, keys and writing ----
pub fn hover(x: i32, y: i32) -> bool { let Some((h, old, new, s)) = f(|p| { let g = &mut p.page; let y = y + g.scroll; let new = if p.full { Act::None } else { g.bits.iter().rev().find(|b| b.act != Act::None && holds(&b.r, x, y)).map(|b| b.act.clone()).unwrap_or_default() }; (p.h, std::mem::replace(&mut g.hot, new.clone()), new, g.scroll) }) else { return false }; let on = new != Act::None;
    if old != new { let r = f(|p| p.page.bits.iter().filter(|b| b.act != Act::None && (b.act == old || b.act == new)).map(|b| RECT { top: b.r.top - s, bottom: b.r.bottom - s, ..b.r }).collect::<Vec<_>>()).unwrap_or_default(); for r in r { unsafe { let _ = InvalidateRect(Some(h), Some(&r), false); } } } on }
pub fn hot() -> bool { f(|p| p.page.hot != Act::None) == Some(true) }
pub fn cool() { hover(-1, -1); }
pub fn in_video(x: i32, y: i32) -> bool { f(|p| p.full || holds(&p.page.video, x, y + p.page.scroll)) == Some(true) }
pub fn press(x: i32, y: i32, other: bool) { let Some((h, dpi)) = f(|p| (p.h, p.dpi)) else { return }; let (w, high) = super::size(h); if x > w - 12 * dpi / 96 && !other && f(|p| p.page.high > high) == Some(true) { f(|p| { let (t, n) = thumb_at(&p.page, high); p.page.grab = Some(if y >= t && y < t + n { y - t } else { n / 2 }); }); unsafe { SetCapture(h); } drag(y); return; }
    hover(x, y); let a = f(|p| p.page.hot.clone()).unwrap_or_default(); if other { let u = match &a { Act::Play(i) => watch_url(i, ""), Act::Mix(i, l) => watch_url(i, l), Act::Chan(c) => format!("https://www.youtube.com{c}"), _ => return }; super::act(Act::Link(u)); } else { super::act(a); } }
pub fn drag(y: i32) -> bool { let Some((h, Some(g))) = f(|p| (p.h, p.page.grab)) else { return false }; let (_, high) = super::size(h); let to = f(|p| { let (_, n) = thumb_at(&p.page, high); ((y - g) as i64 * (p.page.high - high) as i64 / (high - n).max(1) as i64) as i32 }).unwrap_or(0); f(|p| { let g = &mut p.page; g.scroll = to.clamp(0, (g.high - high).max(0)); g.aim = g.scroll; }); place(); root(); near(); true }
pub fn drop_it() -> bool { let on = f(|p| p.page.grab.take().is_some()) == Some(true); if on { unsafe { let _ = ReleaseCapture(); } root(); } on }
pub fn watch_url(id: &str, list: &str) -> String { format!("https://www.youtube.com/watch?v={id}{}", if list.is_empty() { String::new() } else { format!("&list={list}") }) }
/// Something for the browser to do with the tab: go to an address, or copy it.
pub fn browser(kind: usize, s: &str) { if let Some((h, t)) = f(|p| (p.h, p.tab)) { super::send(unsafe { GetAncestor(h, GA_ROOT) }, kind, &format!("{t}\t{s}")); } }
pub fn go(u: &str) { browser(3, u); }
fn video_id() -> String { f(|p| p.id.clone()).unwrap_or_default() }
pub fn act(a: Act) { match a.clone() {
    Act::Home => go("https://www.youtube.com/"), Act::Chan(c) => go(&format!("https://www.youtube.com{c}")), Act::SignIn => { if f(|p| p.page.who == Who::Out) == Some(true) { act(Act::Login); } else if signed(&a) { load(); toast("You are signed in."); } } Act::Login => { let u = watch_url(&video_id(), ""); go(&format!("https://accounts.google.com/ServiceLogin?service=youtube&continue={}", u.replace(':', "%3A").replace('/', "%2F").replace('?', "%3F").replace('=', "%3D").replace('&', "%26"))); }
    Act::Share => share::open(), Act::Auto => { f(|p| p.page.auto = !p.page.auto); super::keep(); lay(); } Act::All => { f(|p| p.page.asked.push("list".into())); lay(); }
    Act::Mix(v, l) => { f(|p| { p.list = l; p.items.clear(); }); super::play(&v); } Act::More(t) => more(t), Act::Search => pen(Some(Pen::Search)), Act::Cancel => pen(None), Act::Find | Act::Send => send_it(), Act::Seek(s) => { super::seek(s as f64); f(|p| p.page.aim = 0); roll(0); }
    Act::Whole(i) => { f(|p| if i.is_empty() { p.page.whole = !p.page.whole; } else if let Some(t) = p.page.talk.iter_mut().find(|t| t.id == i) { t.all = true; }); lay(); } Act::Sort(t) => { let Some((l, id)) = f(|p| { for s in &mut p.page.sorts { s.2 = s.1 == t; } (if let Who::In(l) = &p.page.who { Some(l.clone()) } else { None }, p.id.clone()) }) else { return }; lay(); sorted(t, l, id); }
    Act::Like(n) => if signed(&a) { let Some(old) = f(|p| p.page.info.as_mut().map(|i| std::mem::replace(&mut i.liked, n))).flatten() else { return }; lay(); change(["like/removelike", "like/like", "like/dislike"][n as usize], format!("\"target\":{{\"videoId\":{}}}", quoted(&video_id())), move |p| if let Some(i) = &mut p.page.info { i.liked = old; }); }
    Act::Sub(on) => if signed(&a) { let Some(c) = f(|p| p.page.info.as_mut().map(|i| { i.joined = on; i.cid.clone() })).flatten() else { return }; lay(); change(if on { "subscription/subscribe" } else { "subscription/unsubscribe" }, format!("\"channelIds\":[{}]", quoted(&c)), move |p| if let Some(i) = &mut p.page.info { i.joined = !on; }); }
    Act::Vote(i, n) => if signed(&a) { let Some((old, cmd)) = f(|p| p.page.talk.iter_mut().find(|t| t.id == i).map(|t| { let old = t.state; let k = match (old, n) { (_, 1) => 0, (_, 2) => 2, (2, _) => 3, _ => 1 }; (std::mem::replace(&mut t.state, n), t.votes[k].clone()) })).flatten() else { return }; if cmd.is_empty() { f(|p| if let Some(t) = p.page.talk.iter_mut().find(|t| t.id == i) { t.state = old; }); return; } lay(); change("comment/perform_comment_action", format!("\"actions\":[{}]", quoted(&cmd)), move |p| if let Some(t) = p.page.talk.iter_mut().find(|t| t.id == i) { t.state = old; }); }
    Act::Write => if signed(&a) { pen(Some(Pen::Comment)) } Act::Reply(i) => if signed(&a) { pen(Some(Pen::Reply(i))) }
    Act::Save => if signed(&a) { let (l, id) = (me(), video_id()); away(move || { let d = ask("playlist/get_add_to_playlist", &format!("\"videoIds\":[{}]", quoted(&id)), &l, false)?; let mut v = vec![]; d.all("playlistAddToOptionRenderer", &mut v); Some(v.iter().map(|o| (o.get("playlistId").str().to_string(), runs(o.get("title")), o.get("containsSelectedVideos").str() == "ALL")).filter(|o| !o.0.is_empty()).collect::<Vec<_>>()) }, |v| match v { Some(v) if !v.is_empty() => { f(|p| p.page.saves = v); super::show(Some(Side::Save)); } _ => toast("Your playlists did not load") }); }
    Act::Put(l, on) => { f(|p| for s in p.page.saves.iter_mut().filter(|s| s.0 == l) { s.2 = on; }); super::fill(); let v = quoted(&video_id()); let same = l.clone(); change("browse/edit_playlist", format!("\"playlistId\":{},\"actions\":[{}]", quoted(&l), if on { format!("{{\"action\":\"ACTION_ADD_VIDEO\",\"addedVideoId\":{v}}}") } else { format!("{{\"action\":\"ACTION_REMOVE_VIDEO_BY_VIDEO_ID\",\"removedVideoId\":{v}}}") }), move |p| for s in p.page.saves.iter_mut().filter(|s| s.0 == same) { s.2 = !on; }); }
    _ => {} } }
/// Opens the field for writing, or closes it.
pub fn pen(new: Option<Pen>) {
    let Some((h, old, font)) = f(|p| { p.page.busy = false; (p.h, p.page.edit.take(), p.fonts[0]) }) else { return }; if let Some((e, _)) = &old { unsafe { let _ = SetFocus(Some(h)); let _ = DestroyWindow(HWND(*e as _)); } } let none = new.is_none();
    if let Some(n) = new { unsafe { let many = if n == Pen::Search { ES_AUTOHSCROLL } else { ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN }; let Ok(e) = CreateWindowExW(WS_EX_NOPARENTNOTIFY, w!("EDIT"), PCWSTR::null(), WS_CHILD | WINDOW_STYLE(many as u32), 0, 0, 10, 10, Some(h), None, None, None) else { return }; SendMessageW(e, WM_SETFONT, Some(WPARAM(font.0 as usize)), None); SendMessageW(e, 0xC5, Some(WPARAM(10_000)), None); f(|p| p.page.edit = Some((e.0 as isize, n))); lay(); let _ = ShowWindow(e, SW_SHOW); let _ = SetFocus(Some(e)); } } else if old.is_some() && none { lay(); }
}
fn written() -> Option<(String, Pen)> { let (e, n) = f(|p| p.page.edit.clone()).flatten()?; unsafe { let h = HWND(e as _); let mut b = vec![0u16; GetWindowTextLengthW(h) as usize + 1]; let k = GetWindowTextW(h, &mut b) as usize; Some((String::from_utf16_lossy(&b[..k]).replace("\r\n", "\n").trim().to_string(), n)) } }
fn send_it() {
    let Some((s, n)) = written() else { return }; if s.is_empty() { return; } if n == Pen::Search { let q: String = s.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect(); return go(&format!("https://www.youtube.com/results?search_query={q}")); } if f(|p| std::mem::replace(&mut p.page.busy, true)) != Some(false) { return; } // one click, one comment
    let Some((what, key, token)) = f(|p| match &n { Pen::Reply(i) => ("comment/create_comment_reply", "createReplyParams", p.page.talk.iter().find(|t| t.id == *i).map(|t| t.reply.clone()).unwrap_or_default()), _ => ("comment/create_comment", "createCommentParams", p.page.write.clone()) }) else { return }; if token.is_empty() { f(|p| p.page.busy = false); return toast("YouTube does not let you write here. The globe button opens its page."); }
    let (l, id) = (me(), video_id()); let text = s.lines().map(|l| { let q = quoted(l); q[1..q.len() - 1].to_string() }).collect::<Vec<_>>().join("\\n");
    away(move || { let d = ask(what, &format!("\"{key}\":{},\"commentText\":\"{text}\"", quoted(&token)), &l, true)?; if d.first("status").str() != "STATUS_SUCCEEDED" { return None; } Some(match d.first("commentEntityPayload") { J::No => None, c => Some(one(c, 0)) }) }, move |r| { if f(|p| p.id == id) != Some(true) { return; } match r {
        Some(t) => { f(|p| if let Some(mut t) = t { let g = &mut p.page; let at = match &n { Pen::Reply(i) => { t.deep = 1; g.talk.iter().position(|t| t.id == *i).map_or(0, |i| i + 1) } _ => 0 }; g.talk.insert(at, t); }); pen(None); toast(if matches!(n, Pen::Comment) { "Comment posted" } else { "Reply posted" }); }
        None => { f(|p| p.page.busy = false); toast("Not sure that was posted. Look at YouTube's page (the globe button) before you send it again."); } } });
}
/// Keys while writing. True: the field does not get this one.
pub fn typed(m: &MSG) -> bool { let Some(Some((e, n))) = f(|p| p.page.edit.clone()) else { return false }; if m.hwnd.0 as isize != e { return false; } if m.message == WM_CHAR && m.wParam.0 == 13 && n == Pen::Search { return true; } if m.message != WM_KEYDOWN && m.message != WM_SYSKEYDOWN { return false; } let ctrl = unsafe { GetKeyState(VK_CONTROL.0 as i32) < 0 }; let k = VIRTUAL_KEY(m.wParam.0 as u16); let alt = m.message == WM_SYSKEYDOWN;
    if k == VK_ESCAPE { pen(None); return true; } if k == VK_RETURN && (ctrl || n == Pen::Search) { send_it(); return true; } if ctrl && k == VK_A { unsafe { SendMessageW(m.hwnd, 0xB1, Some(WPARAM(0)), Some(LPARAM(-1))); } return true; }
    if ctrl && !alt && ![VK_C, VK_V, VK_X, VK_Z, VK_BACK, VK_LEFT, VK_RIGHT, VK_UP, VK_DOWN, VK_HOME, VK_END, VK_CONTROL, VK_SHIFT, VK_INSERT, VK_DELETE].contains(&k) && unsafe { GetKeyState(VK_MENU.0 as i32) >= 0 } { super::key(k.0 as u32); return true; } if alt && k == VK_F4 { super::key(k.0 as u32); return true; } false }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn page_parts() {
        let d = J::read(r#"{"a":[{"lockupViewModel":{"contentType":"LOCKUP_CONTENT_TYPE_VIDEO","contentId":"9bZkp7q19f0","contentImage":{"thumbnailBadgeViewModel":{"text":"4:13"}},"metadata":{"lockupMetadataViewModel":{"title":{"content":"T"},"metadata":{"contentMetadataViewModel":{"metadataRows":[{"metadataParts":[{"text":{"content":"W"}}]},{"metadataParts":[{"text":{"content":"5.4M"}},{"text":{"content":" "}},{"text":{"content":"1 day ago"}}]}]}}}}}},{"lockupViewModel":{"contentType":"LOCKUP_CONTENT_TYPE_VIDEO","contentId":"bad\"id"}},{"continuationItemRenderer":{"token":"M"}}]}"#).unwrap();
        let (c, more) = cards(&d); assert_eq!(more, "M"); assert_eq!(c, [Card { id: "9bZkp7q19f0".into(), list: "".into(), title: "T".into(), who: "W".into(), line: "5.4M views  \u{b7}  1 day ago".into(), len: "4:13".into() }]);
        let d = J::read(r#"{"continuationItems":[{"commentThreadRenderer":{"commentViewModel":{"commentKey":"K","toolbarSurfaceKey":"S","toolbarStateKey":"X"}}}],"m":[{"commentEntityPayload":{"key":"K","properties":{"commentId":"C","content":{"content":"hi"}},"toolbar":{"replyCount":"0"}}},{"engagementToolbarSurfaceEntityPayload":{"key":"S","likeCommand":{"performCommentActionEndpoint":{"action":"A"}},"replyCommand":{"createReplyParams":"R"}}},{"engagementToolbarStateEntityPayload":{"key":"X","likeState":"TOOLBAR_LIKE_STATE_LIKED"}}]}"#).unwrap();
        let c = comments(&d, 0); assert_eq!((c.len(), c[0].text.as_str(), c[0].votes[0].as_str(), c[0].reply.as_str(), c[0].state), (1, "hi", "A", "R", 1));
        assert_eq!(target("see 1:02:03 there"), Act::Seek(3723)); assert_eq!(target("(0:30) start"), Act::Seek(30)); assert_eq!(target("x https://a.b/c."), Act::Link("https://a.b/c".into())); assert_eq!(target("16:9x 1:2 10:30:5"), Act::None);
    }
    #[test]
    fn answers() { let t = |s: &str| taken(&J::read(s).unwrap()); assert!(t(r#"{"a":{"loggedOut":false}}"#) && !t(r#"{"a":{"loggedOut":true}}"#) && !t(r#"{"status":"STATUS_FAILED"}"#)); }
    #[test]
    fn accounts() {
        let c = || "A=1; SAPISID=key/1; B=2".to_string(); let l = account(c(), r#"{"LOGGED_IN":true,"SESSION_INDEX":"1","DELEGATED_SESSION_ID":"123"}"#).unwrap(); assert_eq!((l.key.as_str(), l.user.as_str(), l.page.as_str()), ("key/1", "1", "123")); assert!(sign(&l, 5).contains("SAPISIDHASH 5_") && sign(&l, 5).ends_with("PageId: 123"));
        assert!(account(c(), r#"{"LOGGED_IN":false}"#).is_none()); assert_eq!(account(c(), r#"{"LOGGED_IN":true,"DATASYNC_ID":"77||"}"#).map(|l| (l.user, l.page)), Some(("0".into(), "".into()))); assert_eq!(account(c(), r#"{"LOGGED_IN":true,"SESSION_INDEX":2,"DATASYNC_ID":"77||88"}"#).map(|l| (l.user, l.page)), Some(("2".into(), "77".into()))); assert!(account(c(), r#"{"LOGGED_IN":true,"SESSION_INDEX":"x"}"#).is_none()); assert!(account("A=1".into(), r#"{"LOGGED_IN":true,"SESSION_INDEX":"0"}"#).is_none());
    }
}
