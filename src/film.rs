//! YouTube videos without YouTube's page. A separate short run of this program (`--film`) sits in the tab's place, so the web
//! engine can end, and all its memory is gone with the video. Windows decodes the video; yt-dlp finds where it is.
use crate::{addons, store, wide, Look};
#[path = "watch.rs"] mod watch;
#[path = "mini.rs"] mod mini;
#[path = "share.rs"]
mod share;
use std::{cell::RefCell, ffi::c_void, os::windows::process::CommandExt, sync::{atomic::{AtomicU32, Ordering}, mpsc::*, Arc}, time::{Duration, Instant}};
use windows::{core::*, Win32::{Foundation::*, Graphics::Gdi::*, Media::MediaFoundation::*, Networking::WinHttp::*, System::{Com::*, DataExchange::COPYDATASTRUCT, LibraryLoader::*, Power::*, Threading::*}, UI::{Controls::WM_MOUSELEAVE, HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*}}};

// ---- between the browser and the player ----
/// From the player to its window: what, with the tab's id above the low byte; then a number.
pub const TELL: u32 = WM_APP + 12;
/// From the browser to the player.
pub const MUTE: u32 = WM_APP + 20; pub const FULL: u32 = WM_APP + 21; pub const MINI: u32 = WM_APP + 22;
pub const READY: u8 = 1; pub const PAGE: u8 = 2; pub const WHOLE: u8 = 3; pub const NAMED: u8 = 4; pub const SOUND: u8 = 5; pub const KEY: u8 = 6; pub const TRAVEL: u8 = 7; pub const FAILED: u8 = 8; pub const GONE: u8 = 9; pub const LOGIN: u8 = 10; pub const FRONT: u8 = 11; pub const FOUND: u8 = 12;

/// The video, the playlist and the second of a YouTube address, when it is a video's page.
pub fn video(url: &str) -> Option<(String, String, u32)> {
    let (host, rest) = url.strip_prefix("https://")?.split_once('/')?; let short = host == "youtu.be"; if !short && !["www.youtube.com", "youtube.com", "m.youtube.com"].contains(&host) { return None; }
    let rest = rest.split('#').next()?; let (path, query) = rest.split_once('?').unwrap_or((rest, "")); if !short && path != "watch" { return None; }
    let get = |k: &str| query.split('&').find_map(|q| q.split_once('=').filter(|q| q.0 == k).map(|q| q.1)); let plain = |s: &&str| s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    let id = if short { Some(path) } else { get("v") }.filter(|v| v.len() == 11).filter(plain)?; let list = get("list").filter(|l| l.len() < 80).filter(plain).unwrap_or("");
    let (mut at, mut n) = (0u32, 0u32); for c in get("t").unwrap_or("").chars() { match c { '0'..='9' => n = n.saturating_mul(10).saturating_add(c as u32 - 48), 'h' => { at = at.saturating_add(n.saturating_mul(3600)); n = 0; } 'm' => { at = at.saturating_add(n.saturating_mul(60)); n = 0; } _ => { at = at.saturating_add(n); n = 0; } } }
    Some((id.into(), list.into(), at.saturating_add(n)))
}

// ---- the browser's side ----
pub struct Player { child: std::process::Child, h: HWND, /** YouTube's login, until the player is there to take it. */ login: Option<String> }
impl Player { pub fn pid(&self) -> u32 { self.child.id() } }
impl Drop for Player { fn drop(&mut self) { let _ = self.child.kill(); } }
/// The theme as the player takes it.
/// Fields and buttons lie on the plain page here, where the field colour of most themes is too close to the background.
fn colours(a: &crate::App) -> String { let k = a.look; [k.back, k.front, k.front, k.ink, k.soft, k.hot, k.mark].map(|c| c.0.to_string()).join(",") }
/// Gives the players of this window a changed theme.
pub fn dress() { let (c, all) = crate::app(|a| (colours(a), a.tabs.iter().filter_map(|t| t.film.as_ref().map(|f| f.h)).filter(|h| !h.is_invalid()).collect::<Vec<_>>())); for h in all { send(h, 1, &c); } }
/// A piece of text for another window of ours.
fn send(h: HWND, kind: usize, s: &str) { let s = wide(s); let d = COPYDATASTRUCT { dwData: kind, cbData: (s.len() * 2) as u32, lpData: s.as_ptr() as _ }; unsafe { let _ = SendMessageTimeoutW(h, WM_COPYDATA, WPARAM(0), LPARAM(&d as *const _ as isize), SMTO_ABORTIFHUNG, 2000, None); } }
/// Gives the keys to the player of the tab in front. False: there is none.
pub fn focus() -> bool { let Some(h) = crate::app(|a| a.current().film.as_ref().map(|f| f.h)).filter(|h| !h.is_invalid()) else { return false }; unsafe { let _ = SetFocus(Some(h)); } true }
static HELD: AtomicU32 = AtomicU32::new(0);
/// Ctrl, shift and alt as they were when a key was pressed in the player; by now they may be up again.
pub fn held() -> Option<(bool, bool, bool)> { let n = HELD.load(Ordering::Relaxed); (n & 8 != 0).then_some((n & 1 != 0, n & 2 != 0, n & 4 != 0)) }
/// The tab went on to another address: a video whose page was asked for is a normal one again.
pub fn passed(id: u64, url: &str) { let v = video(url).map(|v| v.0); tab(id, |t| if t.page.is_some() && t.page != v { t.page = None; }); }
fn tab<R>(id: u64, w: impl FnOnce(&mut crate::Tab) -> R) -> Option<R> { crate::app(|a| a.all_mut().find(|t| t.id == id).map(w)) }
/// Whether this address belongs in the player: the setting is on and the page was not asked for.
pub fn wanted(id: u64, url: &str) -> bool { crate::app(|a| a.prefs.film) && video(url).is_some_and(|v| tab(id, |t| t.page.as_ref() != Some(&v.0)) == Some(true)) }
/// Plays the video in the tab and lets its web page go.
pub fn open(id: u64, url: &str) -> bool {
    if !wanted(id, url) { return false; } let Some((v, list, at)) = video(url) else { return false }; let _w = crate::of_tab(id); let Ok(me) = std::env::current_exe() else { return false };
    let lends = tab(id, |t| t.view.is_some()) == Some(true); let (h, look, size, font) = crate::app(|a| (a.hwnd.0 as isize, colours(a), a.prefs.size, a.prefs.font.clone()));
    let Ok(child) = std::process::Command::new(me).args(["--film", &h.to_string(), &id.to_string(), &v, &list, &at.to_string(), &look, &size.to_string(), &font, if lends { "1" } else { "0" }]).spawn() else { return false };
    // If it ends by itself, the tab must not stay black: the page opens then.
    let (pid, mut wait) = (child.id(), HANDLE::default()); unsafe { let me = GetCurrentProcess(); if DuplicateHandle(me, HANDLE(std::os::windows::io::AsRawHandle::as_raw_handle(&child)), me, &mut wait, 0, false, DUPLICATE_SAME_ACCESS).is_ok() { let wait = wait.0 as isize; let _ = std::thread::Builder::new().stack_size(32768).spawn(move || { let w = HANDLE(wait as _); WaitForSingleObject(w, INFINITE); let _ = CloseHandle(w); post(h, TELL, (id as usize) << 8 | GONE as usize, pid as isize); }); } }
    let Some((old, view, opener)) = tab(id, |t| { t.url = url.into(); t.trail.moved(url, false, false); t.trail.slept = true; t.back = false; t.place = None; t.broken = None; t.loading = false; t.audio = false; t.page = None; (t.film.replace(Player { child, h: HWND::default(), login: None }), t.view.take(), t.opener.take()) }) else { return false }; drop(old); if let Some(o) = opener { o.decline(); }
    if let Some(v) = view { crate::app(|a| if a.downs.iter().any(|d| d.open() && d.tab == id) { a.loads.push((id, v.clone())); }); crate::show(&v, false); let w = v.web.clone(); crate::engine::cookies(&w, move |s| crate::later(crate::Later::Do(Box::new(move || { { let _w = crate::of_tab(id); crate::shut(&v); } lend(id, s); let _w = crate::of_tab(id); crate::engine::quit_if_unused(); })))); } crate::engine::quit_if_unused(); crate::address(); crate::redraw(); true
}
/// Lends the player the login for YouTube that Feather has, if any.
pub fn lend(id: u64, login: String) { let _w = crate::of_tab(id); if let Some(Some(h)) = tab(id, |t| t.film.as_mut().and_then(|f| if f.h.is_invalid() { f.login = Some(login.clone()); None } else { Some(f.h) })) { send(h, 2, &login); } }
/// What the page in a player wants: another address in its tab (3), or a link in the clipboard (4).
pub fn told(kind: usize, s: &str) { let Some((id, u)) = s.split_once('\t').and_then(|(i, u)| Some((i.parse::<u64>().ok()?, u.to_string()))) else { return }; if !u.starts_with("https://") || tab(id, |t| t.film.is_some()) != Some(true) { return; } crate::later(crate::Later::Do(Box::new(move || { let _w = crate::of_tab(id); if kind == 4 { crate::copy(&u, false); } else if tab(id, |t| t.film.is_some()) == Some(true) { crate::fullscreen(false); crate::engine::go(id, &u); crate::address(); crate::redraw(); } }))); }
pub fn end(id: u64) { let old = tab(id, |t| { t.audio = false; t.film.take() }); drop(old); }
/// Puts the players of this window where they belong; only the one in front shows.
pub fn put() {
    let (h, full, all) = crate::app(|a| { let now = a.current().id; (a.hwnd, a.full.is_some(), a.tabs.iter().filter_map(|t| t.film.as_ref().map(|f| (f.h, t.id == now))).filter(|f| !f.0.is_invalid()).collect::<Vec<_>>()) }); let mut r = RECT::default(); unsafe { let _ = GetClientRect(h, &mut r); } let top = if full { 0 } else { crate::app(|a| crate::head(a)) };
    for (p, on) in all { unsafe { if GetAncestor(p, GA_PARENT) != h { let _ = SetParent(p, Some(h)); } let _ = SetWindowPos(p, Some(HWND_TOP), 0, top, r.right, (r.bottom - top).max(1), SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS | if on { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW }); let _ = PostMessageW(Some(p), FULL, WPARAM(full as usize), LPARAM(0)); } }
}
/// Searches the page of the player. `step`: 0 for a new word, else to the next or the one before. False: this tab has no player.
pub fn find_in(id: u64, step: i32, term: &str) -> bool { let Some(h) = tab(id, |t| t.film.as_ref().map(|f| f.h)).flatten() else { return false }; if !h.is_invalid() { send(h, 3, &format!("{step}\t{term}")); } true }
/// The player's video in its small window, or back. False: this tab has no player.
pub fn small(id: u64) -> bool { let Some(h) = tab(id, |t| t.film.as_ref().map(|f| f.h)).flatten() else { return false }; if !h.is_invalid() { unsafe { let _ = PostMessageW(Some(h), MINI, WPARAM(0), LPARAM(0)); } } true }
pub fn mute(id: u64, on: bool) { if let Some(Some(h)) = tab(id, |t| t.film.as_ref().map(|f| f.h)) { unsafe { let _ = PostMessageW(Some(h), MUTE, WPARAM(on as usize), LPARAM(0)); } } }
/// Something a player said.
pub fn heard(w: usize, n: isize) {
    let (id, what) = ((w >> 8) as u64, (w & 255) as u8); let _w = crate::of_tab(id); let Some((h, url, muted, pid)) = tab(id, |t| t.film.as_mut().map(|f| { if what == READY { f.h = HWND(n as _); } (f.h, t.url.clone(), t.muted, f.child.id()) })).flatten() else { return }; let front = crate::app(|a| a.current().id == id);
    let (what, n) = if what == GONE { if n != pid as isize { return; } (FAILED, 0) } else { (what, n) };
    match what {
        READY => { if let Some(Some(s)) = tab(id, |t| t.film.as_mut().and_then(|f| f.login.take())) { send(h, 2, &s); } if front { if let Some(v) = crate::app(|a| a.veil.take()) { crate::lift(v); } crate::photo::hide(None); } put(); if muted { mute(id, true); } if front && !crate::app(|a| a.typing) { unsafe { if GetForegroundWindow() == crate::app(|a| a.hwnd) { let _ = SetFocus(Some(h)); } } } }
        PAGE | FAILED => { let Some((v, list, _)) = video(&url) else { return }; end(id); tab(id, |t| t.page = Some(v.clone())); if front { crate::fullscreen(false); } let mut to = format!("https://www.youtube.com/watch?v={v}"); if !list.is_empty() { to += &format!("&list={list}"); } if n > 1 { to += &format!("&t={n}s"); } crate::engine::go(id, &to); crate::address(); crate::redraw(); if what == FAILED && front { crate::panel::tip("This video only plays on YouTube's page", false); } }
        WHOLE if front => { let on = crate::app(|a| a.full.is_some()); crate::fullscreen(n == 2 && !on); crate::layout(); }
        NAMED => { let mut b = [0u16; 400]; let k = unsafe { GetWindowTextW(h, &mut b) } as usize; let s = String::from_utf16_lossy(&b[..k]); let Some((v, title)) = s.split_once('\t') else { return }; let Some((old, list, _)) = video(&url) else { return };
            let to = if old == v { url.clone() } else { format!("https://www.youtube.com/watch?v={v}{}", if list.is_empty() { String::new() } else { format!("&list={list}") }) }; if video(&to).is_none() { return; }
            tab(id, |t| { t.title = format!("{title} - YouTube"); if t.url != to { t.url = to.clone(); t.trail.moved(&to, false, false); } }); if !crate::app(|a| { a.dirty = true; a.private }) { store::visited(&to, title); } if front { crate::address(); } crate::redraw(); }
        SOUND => { tab(id, |t| { t.audio = n & 1 != 0; t.muted = n & 2 != 0; }); crate::redraw(); } KEY if front => { HELD.store((n >> 16) as u32 & 7 | 8, Ordering::Relaxed); crate::shortcut(n as u32 & 0xffff, false); HELD.store(0, Ordering::Relaxed); } LOGIN => crate::engine::login(id), FRONT => crate::in_front(id), FOUND if front => { crate::app(|a| a.found = ((n >> 16) as i32, (n & 0xffff) as i32)); crate::redraw(); } TRAVEL if front => crate::engine::travel(id, n.signum()), _ => {}
    }
}

// ---- Windows' parts, loaded only here: the browser itself must not carry them ----
macro_rules! from { ($dll:literal $(fn $name:ident($($a:ident: $t:ty),*) -> $r:ty;)*) => { $(#[allow(non_snake_case)] unsafe fn $name($($a: $t),*) -> $r { static F: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    let f = *F.get_or_init(|| unsafe { LoadLibraryExW(w!($dll), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok().and_then(|m| GetProcAddress(m, PCSTR(concat!(stringify!($name), "\0").as_ptr()))).map_or(0, |f| f as usize) });
    if f == 0 { std::process::exit(1); } unsafe { std::mem::transmute::<usize, unsafe extern "system" fn($($t),*) -> $r>(f)($($a),*) } })* } }
from! { "mfplat.dll" fn MFStartup(v: u32, f: u32) -> HRESULT; fn MFCreateAttributes(a: *mut *mut c_void, n: u32) -> HRESULT; fn MFCreateAsyncResult(o: *mut c_void, c: *mut c_void, s: *mut c_void, r: *mut *mut c_void) -> HRESULT; }
from! { "winhttp.dll" fn WinHttpOpen(a: PCWSTR, t: u32, p: PCWSTR, b: PCWSTR, f: u32) -> *mut c_void; fn WinHttpSetTimeouts(h: *mut c_void, a: i32, b: i32, c: i32, d: i32) -> BOOL; fn WinHttpConnect(s: *mut c_void, h: PCWSTR, p: u16, r: u32) -> *mut c_void;
    fn WinHttpOpenRequest(c: *mut c_void, v: PCWSTR, o: PCWSTR, x: PCWSTR, r: PCWSTR, t: *const PCWSTR, f: u32) -> *mut c_void; fn WinHttpSetOption(h: *mut c_void, o: u32, b: *const c_void, n: u32) -> BOOL;
    fn WinHttpSendRequest(r: *mut c_void, h: *const u16, n: u32, b: *const c_void, l: u32, t: u32, c: usize) -> BOOL; fn WinHttpReceiveResponse(r: *mut c_void, x: *mut c_void) -> BOOL; fn WinHttpQueryHeaders(r: *mut c_void, l: u32, n: PCWSTR, b: *mut c_void, s: *mut u32, i: *mut u32) -> BOOL;
    fn WinHttpReadData(r: *mut c_void, b: *mut c_void, n: u32, g: *mut u32) -> BOOL; fn WinHttpCloseHandle(h: *mut c_void) -> BOOL; }

// ---- the net ----
struct Net { session: *mut c_void, link: *mut c_void, host: String, path: String, /** More head lines: the account's. They go to this one address and nowhere else. */ extra: String }
unsafe impl Send for Net {} // one thread at a time uses it
impl Drop for Net { fn drop(&mut self) { unsafe { for h in [self.link, self.session] { if !h.is_null() { let _ = WinHttpCloseHandle(h); } } } } }
fn split(u: &str) -> Option<(String, String)> { let (h, p) = u.strip_prefix("https://")?.split_once('/')?; Some((h.into(), format!("/{p}"))) }
impl Net {
    fn new(url: &str) -> Option<Net> { let (host, path) = split(url)?; unsafe { let session = WinHttpOpen(w!("Mozilla/5.0"), 4, PCWSTR::null(), PCWSTR::null(), 0); if session.is_null() { return None; } let _ = WinHttpSetTimeouts(session, 8000, 8000, 8000, 8000); Some(Net { session, link: std::ptr::null_mut(), host, path, extra: String::new() }) } }
    /// `part`: from where and how much of a file. `body`: a question in JSON.
    fn ask(&mut self, part: Option<(u64, u64)>, body: Option<&str>) -> Option<Vec<u8>> { for i in 0..5 { if i > 0 { std::thread::sleep(Duration::from_millis(250 * i)); } let mut all = vec![]; if self.once(part, body, &mut |b| { all.extend_from_slice(b); all.len() < 40_000_000 }).is_some() { return Some(all); } } None }
    /// A piece of a file, handed on as it arrives. After a break it goes on where it was. `give` says whether it is still wanted.
    fn pour(&mut self, at: u64, len: u64, give: &mut dyn FnMut(&[u8]) -> bool) -> bool { let (mut done, mut fails, mut stop) = (0, 0, false); while done < len && !stop && fails < 5 { if fails > 0 { std::thread::sleep(Duration::from_millis(250 * fails)); } let was = done; let all = self.once(Some((at + done, len - done)), None, &mut |b| { done += b.len() as u64; stop = !give(b); !stop }).is_some(); if !all && !stop { fails = if done > was { 1 } else { fails + 1 }; } else if done == was { fails += 1; } } done >= len || stop }
    fn once(&mut self, part: Option<(u64, u64)>, body: Option<&str>, give: &mut dyn FnMut(&[u8]) -> bool) -> Option<()> { unsafe {
        if self.link.is_null() { self.link = WinHttpConnect(self.session, PCWSTR(HSTRING::from(&self.host).as_ptr()), 443, 0); }
        let (path, verb) = (HSTRING::from(&self.path), if body.is_some() { w!("POST") } else { w!("GET") }); let r = WinHttpOpenRequest(self.link, verb, PCWSTR(path.as_ptr()), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), WINHTTP_FLAG_SECURE.0); if r.is_null() { return None; }
        let answer = (|| {
            let no = WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_COOKIES; let _ = WinHttpSetOption(r, WINHTTP_OPTION_DISABLE_FEATURE, &no as *const u32 as _, 4); if part.is_none() { let both = 3u32; let _ = WinHttpSetOption(r, WINHTTP_OPTION_DECOMPRESSION, &both as *const u32 as _, 4); }
            let head = wide(&match part { Some((at, n)) => format!("Range: bytes={at}-{}", at + n - 1), None if self.extra.is_empty() => "Content-Type: application/json".into(), None => format!("Content-Type: application/json\r\n{}", self.extra) }); let b = body.unwrap_or("").as_bytes();
            WinHttpSendRequest(r, head.as_ptr(), head.len() as u32, b.as_ptr() as _, b.len() as u32, b.len() as u32, 0).ok().ok()?; WinHttpReceiveResponse(r, std::ptr::null_mut()).ok().ok()?;
            let told = |what: u32| { let mut b = [0u16; 4096]; let mut n = 8192u32; WinHttpQueryHeaders(r, what, PCWSTR::null(), b.as_mut_ptr() as _, &mut n, std::ptr::null_mut()).ok().ok()?; Some(String::from_utf16_lossy(&b[..n as usize / 2])) };
            let code = told(WINHTTP_QUERY_STATUS_CODE)?; if code.starts_with('3') { if !self.extra.is_empty() { return None; } (self.host, self.path) = split(&told(WINHTTP_QUERY_LOCATION)?)?; let _ = WinHttpCloseHandle(std::mem::replace(&mut self.link, std::ptr::null_mut())); return None; }
            if !code.starts_with('2') { return None; } let mut b = [0u8; 16384];
            loop { let mut n = 0; WinHttpReadData(r, b.as_mut_ptr() as _, b.len() as u32, &mut n).ok().ok()?; if n == 0 { break; } if !give(&b[..n as usize]) { return None; } } Some(())
        })(); let _ = WinHttpCloseHandle(r); answer } }
}

// ---- JSON, as much as is needed here ----
#[derive(Debug, PartialEq)]
enum J { No, Num(f64), Text(String), List(Vec<J>), Map(Vec<(String, J)>) }
impl J {
    fn read(s: &str) -> Option<J> { let mut i = 0; J::value(s.as_bytes(), &mut i, 0) }
    fn value(b: &[u8], i: &mut usize, deep: u32) -> Option<J> {
        let skip = |i: &mut usize| while b.get(*i).is_some_and(|c| c.is_ascii_whitespace()) { *i += 1; }; skip(i); if deep > 200 { return None; }
        match *b.get(*i)? {
            b'"' => J::text(b, i).map(J::Text),
            b'[' => { *i += 1; let mut v = vec![]; loop { skip(i); match b.get(*i)? { b']' => { *i += 1; return Some(J::List(v)); } b',' => *i += 1, _ => v.push(J::value(b, i, deep + 1)?) } } }
            b'{' => { *i += 1; let mut v = vec![]; loop { skip(i); match b.get(*i)? { b'}' => { *i += 1; return Some(J::Map(v)); } b',' => *i += 1, _ => { let k = J::text(b, i)?; skip(i); if *b.get(*i)? != b':' { return None; } *i += 1; v.push((k, J::value(b, i, deep + 1)?)); } } } }
            _ => { let from = *i; while b.get(*i).is_some_and(|c| !b",]} \n\r\t".contains(c)) { *i += 1; } let w = std::str::from_utf8(&b[from..*i]).ok()?; match w { "true" => Some(J::Num(1.0)), "false" | "null" => Some(J::No), _ => w.parse().ok().map(J::Num) } }
        }
    }
    fn text(b: &[u8], i: &mut usize) -> Option<String> {
        if *b.get(*i)? != b'"' { return None; } *i += 1; let mut o = vec![]; let hex = |i: usize| u16::from_str_radix(std::str::from_utf8(b.get(i..i + 4)?).ok()?, 16).ok();
        loop { let c = *b.get(*i)?; *i += 1; match c { b'"' => return Some(String::from_utf8_lossy(&o).into_owned()), b'\\' => { let e = *b.get(*i)?; *i += 1; match e { b'n' => o.push(b'\n'), b't' => o.push(b' '), b'r' | b'b' | b'f' => {}
            b'u' => { let mut w = vec![hex(*i)?]; *i += 4; if (0xd800..0xdc00).contains(&w[0]) && b.get(*i..*i + 2) == Some(b"\\u") { w.push(hex(*i + 2)?); *i += 6; } o.extend_from_slice(String::from_utf16_lossy(&w).as_bytes()); } _ => o.push(e) } } _ => o.push(c) } }
    }
    fn get(&self, k: &str) -> &J { match self { J::Map(v) => v.iter().find(|x| x.0 == k).map_or(&J::No, |x| &x.1), _ => &J::No } }
    fn str(&self) -> &str { match self { J::Text(s) => s, _ => "" } }
    fn num(&self) -> f64 { match self { J::Num(n) => *n, _ => 0.0 } }
    fn list(&self) -> &[J] { match self { J::List(v) => v, _ => &[] } }
    /// Everything called `k`, however deep, in order.
    fn all<'a>(&'a self, k: &str, to: &mut Vec<&'a J>) { match self { J::Map(v) => for (n, x) in v { if n == k { to.push(x); } x.all(k, to); }, J::List(v) => for x in v { x.all(k, to); }, _ => {} } }
    fn first(&self, k: &str) -> &J { match self { J::Map(v) => { for (n, x) in v { if n == k { return x; } let y = x.first(k); if *y != J::No { return y; } } &J::No } J::List(v) => v.iter().map(|x| x.first(k)).find(|x| **x != J::No).unwrap_or(&J::No), _ => &J::No } }
}
fn quoted(s: &str) -> String { format!("\"{}\"", s.chars().filter(|c| !c.is_control()).map(|c| match c { '"' => "\\\"".into(), '\\' => "\\\\".into(), c => c.to_string() }).collect::<String>()) }
// ---- what the panel at the side shows ----
#[derive(Clone, PartialEq, Debug, Default)]
enum Act { #[default] None, More(String), Play(String), Quality(u32), Speed(u32), Words(Option<usize>), Link(String), Close, /** To Google's page. */ Login, SignIn, Home, Search, Find, Chan(String), Mix(String, String), Seek(u32), Like(u8), Sub(bool), Share, Save, /** Into or out of a list. */ Put(String, bool), Auto, All, Whole(String), Sort(String), Vote(String, u8), Write, Reply(String), Send, Cancel }
#[derive(Clone, Debug)]
struct Row { head: String, body: String, deep: i32, act: Act, on: bool, high: i32 }
fn row(head: &str, body: &str, deep: i32, act: Act) -> Row { Row { head: head.into(), body: body.trim().into(), deep, act, on: false, high: 0 } }
fn playlist(d: &J) -> Vec<(String, String, String)> { let mut v = vec![]; d.first("playlist").all("playlistPanelVideoRenderer", &mut v); v.iter().map(|p| (p.get("videoId").str().to_string(), p.get("title").first("simpleText").str().to_string(), p.get("lengthText").get("simpleText").str().to_string())).filter(|p| p.0.len() == 11).collect() }
/// The subtitles of a WebVTT file: from, until, text.
fn cues(s: &str) -> Vec<(f64, f64, String)> {
    let time = |t: &str| t.trim().split(' ').next()?.split(':').try_fold(0.0, |a, p| Some(a * 60.0 + p.parse::<f64>().ok()?)); let mut out: Vec<(f64, f64, String)> = vec![];
    for b in s.replace('\r', "").split("\n\n") { let mut l = b.lines().skip_while(|l| !l.contains("-->")); let Some((a, z)) = l.next().and_then(|t| t.split_once("-->")).and_then(|(a, z)| Some((time(a)?, time(z)?))) else { continue }; if z - a < 0.05 { continue; } // the in-between steps of automatic ones
        let mut t = String::new(); for l in l { let mut tag = false; let l: String = l.chars().filter(|c| match c { '<' => { tag = true; false } '>' => !std::mem::replace(&mut tag, false), _ => !tag }).collect(); let l = l.trim(); if !l.is_empty() { if !t.is_empty() { t.push('\n'); } t += l; } }
        for (a, b) in [("&nbsp;", " "), ("&lt;", "<"), ("&gt;", ">"), ("&amp;", "&"), ("&#39;", "'"), ("&quot;", "\"")] { t = t.replace(a, b); } if !t.is_empty() { out.push((a, z, t)); } } out
}
fn clock(t: f64) -> String { let t = t.max(0.0) as u32; if t >= 3600 { format!("{}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60) } else { format!("{}:{:02}", t / 60, t % 60) } }

// ---- finding the video ----
#[derive(Default)]
struct Found { title: String, about: String, video: Vec<(u32, String)>, audio: String, words: Vec<(String, String)>, sponsor: Vec<(f64, f64)> }
/// Err(true): no use in asking again.
fn find(id: &str) -> std::result::Result<Found, bool> { let (o, no) = ask_for(id).ok_or(false)?; found(&o).ok_or(no || o.contains("\"is_live\": true")) }
fn ask_for(id: &str) -> Option<(String, bool)> {
    let one = |h: u32| format!("bv[vcodec^=avc1][ext=mp4][protocol=https][height<={h}]"); let formats = format!("{},{},{},{},ba[acodec^=mp4a.40][ext=m4a][protocol=https]", one(1080), one(720), one(480), one(360));
    let o = std::process::Command::new(addons::finder()?).creation_flags(0x0800_0000).args(["--ignore-config", "--no-cache-dir", "--no-js-runtimes", "--no-playlist", "-q", "--no-warnings", "--encoding", "utf-8", "--socket-timeout", "10", "--sponsorblock-mark", "sponsor", "-f", &formats,
        "-O", "after_filter:%(.{title,description,is_live,subtitles,automatic_captions})j", "-O", "video:%(height)s|%(url)s", "-O", "video:%(sponsorblock_chapters)j", "--", &format!("https://www.youtube.com/watch?v={id}")]).output().ok()?;
    Some((String::from_utf8_lossy(&o.stdout).into_owned(), String::from_utf8_lossy(&o.stderr).contains("ERROR: [youtube]")))
}
fn found(o: &str) -> Option<Found> {
    let d = J::read(o.lines().find(|l| l.starts_with('{'))?)?; if d.get("is_live").num() != 0.0 { return None; }
    let mut f = Found { title: d.get("title").str().into(), about: d.get("description").str().into(), ..Default::default() };
    for (h, u) in o.lines().filter_map(|l| l.split_once('|')) { if !u.starts_with("https://") { continue; } match h.parse() { Ok(h) => if f.video.iter().all(|v| v.0 != h) { f.video.push((h, u.into())); }, _ => f.audio = u.into() } }
    for s in o.lines().find(|l| l.starts_with('[')).and_then(J::read).unwrap_or(J::No).list() { if s.get("category").str() == "sponsor" { f.sponsor.push((s.get("start_time").num(), s.get("end_time").num())); } }
    for (from, auto) in [("subtitles", false), ("automatic_captions", true)] { if let J::Map(v) = d.get(from) { for (k, l) in v { if auto && !k.ends_with("-orig") { continue; }
        if let Some(x) = l.list().iter().find(|x| x.get("ext").str() == "vtt" && !x.get("protocol").str().starts_with("m3u8")) { let n = x.get("name").str(); let n = if n.is_empty() { k } else { n }; f.words.push((if auto { format!("{} (automatic)", n.trim_end_matches(" (Original)")) } else { n.into() }, x.get("url").str().into())); } } } }
    (!f.video.is_empty() && !f.audio.is_empty()).then_some(f)
}
struct Seg { at: f64, off: u64, len: u64 }
fn be(b: &[u8], i: usize, n: usize) -> Option<u64> { Some(b.get(i..i + n)?.iter().fold(0, |a, x| a << 8 | *x as u64)) }
/// How long the start of the file is (the decoder needs it first), where each piece of the rest is, and the length in seconds.
fn index(b: &[u8]) -> Option<(usize, Vec<Seg>, f64)> {
    let mut i = 0; loop { let n = be(b, i, 4)? as usize; if b.get(i + 4..i + 8)? != b"sidx" { i = i.checked_add(n.max(8))?; continue; }
        let scale = be(b, i + 16, 4)?.max(1) as f64; let (mut t, first, mut p) = if *b.get(i + 8)? == 0 { (be(b, i + 20, 4)?, be(b, i + 24, 4)?, i + 28) } else { (be(b, i + 20, 8)?, be(b, i + 28, 8)?, i + 36) };
        let count = be(b, p + 2, 2)?; p += 4; let mut off = (i + n) as u64 + first; let mut all = vec![];
        for _ in 0..count { let len = be(b, p, 4)? & 0x7fff_ffff; if len == 0 || len > 60_000_000 { return None; } all.push(Seg { at: t as f64 / scale, off, len }); off += len; t += be(b, p + 4, 4)?; p += 12; } return (!all.is_empty()).then_some((i, all, t as f64 / scale)); }
}
/// The piece in which second `t` is.
fn piece(s: &[Seg], t: f64) -> usize { s.iter().rposition(|s| s.at <= t).unwrap_or(0) }
struct Head { net: Net, init: Vec<u8>, segs: Vec<Seg>, kind: String, len: f64 }
fn head(u: &str) -> Option<Head> {
    let mut net = Net::new(u)?; let mut init = net.ask(Some((0, 1 << 16)), None)?; let (n, segs, len) = match index(&init) { Some(x) => x, None => { init = net.ask(Some((0, 1 << 20)), None)?; index(&init)? } }; init.truncate(n); init.shrink_to_fit();
    let kind = match init.windows(4).position(|w| w == b"avcC") { Some(k) => { let c = init.get(k + 5..k + 8)?; format!("video/mp4; codecs=\"avc1.{:02x}{:02x}{:02x}\"", c[0], c[1], c[2]) } None => "audio/mp4; codecs=\"mp4a.40.2\"".into() }; Some(Head { net, init, segs, kind, len })
}
// ---- the player ----
struct Track { ask: Sender<(u32, u64, u64)>, segs: Vec<Seg>, init: Vec<u8>, kind: String, first: usize, next: usize, waiting: bool, here: std::collections::VecDeque<(Vec<u8>, bool)>, /** A piece is in there only in part. */ part: bool, buf: Option<IMFSourceBuffer>, cut: f64, /** Something from before a seek may still be here further on. */ far: bool }
#[derive(Clone, Copy, PartialEq, Debug)]
enum Side { Options, Save, Ask }
struct Film {
    tab: u64, h: HWND, pic: HWND, bar: HWND, side: HWND, sub: HWND, share: Option<share::Box>, /** The volume, upright over the speaker, where the bar has no room for it. */ vol: HWND, look: Look, dpi: i32, fonts: [HFONT; 7],
    page: watch::Page, list: String, born: Instant, lends: bool,
    id: String, items: Vec<(String, String, String)>, found: Found, want: u32, most: u32, hold: bool, told: String, name: String, size: i32, from: f64, said: String, turn: u32, heads: [Option<Head>; 2],
    engine: Option<IMFMediaEngine>, mse: Option<IMFMediaSourceExtension>, tracks: Vec<Track>, length: f64, ended: bool, played: bool, over: bool, tries: u32, tried: Instant, stall: Option<Instant>,
    volume: f64, silent: bool, speed: u32, words: Option<usize>, cues: Vec<(f64, f64, String)>, cue: String, lang: String, last: String, note: Option<(String, Instant)>,
    open: Option<Side>, rows: Vec<Row>, scroll: i32, hot: Option<usize>, full: bool, moved: Instant, mouse: (i32, i32), awake: bool, drag: Option<f64>, /** The volume is being dragged. */ pull: bool, loud: u8, /** What came since the start of loading, to tell how fast the line is. */ got: u64, begun: Instant,
    /** The video starts over at its end. */ loops: bool, /** The small window, while the video is out there; where it was last, and how wide. */ mini: Option<HWND>, spot: Option<(i32, i32, i32)>, /** The mouse holds the small window: since where, and whether it moved. */ held: Option<(POINT, RECT, bool)>, /** When the video came back to the page. */ came: Instant, menu: Option<(HWND, Option<usize>)>,
    /** The second the picture stands at, since when, and when that was last looked at. */ stood: (f64, Instant, Instant),
}
thread_local! { static F: RefCell<Option<Film>> = const { RefCell::new(None) }; }
impl Film { /** A quality this line can carry, if the one now is too much for it. */ fn slower(&self) -> Option<u32> { let (now, t) = (self.pick()?.0, self.tracks.first()?); let need = t.segs.iter().map(|s| s.len).sum::<u64>() as f64 / self.length.max(1.0); let have = self.got as f64 / self.begun.elapsed().as_secs_f64().max(0.5); if have > need * 2.0 { return None; } let lower = || self.found.video.iter().map(|v| v.0).filter(move |v| *v < now); lower().filter(|v| need * (*v as f64 / now as f64).powf(1.5) * 2.0 < have).max().or(lower().min()) }
    /** The video in the quality to play: the wanted one, unless the connection is too slow for it. */ fn pick(&self) -> Option<&(u32, String)> { let most = self.want.min(self.most); self.found.video.iter().find(|v| v.0 <= most).or(self.found.video.last()) } }
/// Nothing that can send a window message belongs inside `w`.
fn f<R>(w: impl FnOnce(&mut Film) -> R) -> Option<R> { F.with(|x| x.try_borrow_mut().ok()?.as_mut().map(w)) }
const DATA: u32 = WM_APP; const OPEN: u32 = WM_APP + 1; const PUMP: u32 = WM_APP + 2; const EVENT: u32 = WM_APP + 3; const DO: u32 = WM_APP + 4;
fn post(h: isize, m: u32, w: usize, l: isize) { unsafe { let _ = PostMessageW(Some(HWND(h as _)), m, WPARAM(w), LPARAM(l)); } }
type Job = Box<dyn FnOnce() + Send>;
/// Work on another thread, and then what to do with its result on this one.
fn away<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static, then: impl FnOnce(T) + Send + 'static) { let Some(h) = f(|p| p.h.0 as isize) else { return }; std::thread::spawn(move || { let r = work(); let j: Box<Job> = Box::new(Box::new(move || then(r))); post(h, DO, 0, Box::into_raw(j) as isize); }); }
fn tell(what: u8, n: isize) { if let Some((h, t)) = f(|p| (p.h, p.tab)) { let h = unsafe { GetAncestor(h, GA_PARENT) }; post(h.0 as isize, TELL, (t as usize) << 8 | what as usize, n); } }

#[implement(IMFMediaEngineNotify, IMFMediaSourceExtensionNotify, IMFSourceBufferNotify)] struct Hear(isize, u32);
impl IMFMediaEngineNotify_Impl for Hear_Impl { fn EventNotify(&self, e: u32, _: usize, _: u32) -> Result<()> { post(self.0, EVENT, e as usize, self.1 as isize); Ok(()) } }
impl IMFMediaSourceExtensionNotify_Impl for Hear_Impl { fn OnSourceOpen(&self) { post(self.0, OPEN, 0, self.1 as isize); } fn OnSourceEnded(&self) {} fn OnSourceClose(&self) {} }
impl IMFSourceBufferNotify_Impl for Hear_Impl { fn OnUpdateStart(&self) {} fn OnAbort(&self) {} fn OnError(&self, _: HRESULT) {} fn OnUpdate(&self) {} fn OnUpdateEnd(&self) { post(self.0, PUMP, 0, 0); } }
#[implement(IMFMediaEngineExtension)] struct Give(IMFMediaSourceExtension);
impl IMFMediaEngineExtension_Impl for Give_Impl {
    fn CanPlayType(&self, _: BOOL, _: &BSTR) -> Result<MF_MEDIA_ENGINE_CANPLAY> { Ok(MF_MEDIA_ENGINE_CANPLAY_PROBABLY) }
    fn BeginCreateObject(&self, _: &BSTR, _: Ref<IMFByteStream>, kind: MF_OBJECT_TYPE, cookie: OutRef<IUnknown>, back: Ref<IMFAsyncCallback>, state: Ref<IUnknown>) -> Result<()> { unsafe {
        if kind != MF_OBJECT_MEDIASOURCE { return Err(MF_E_UNEXPECTED.into()); } let _ = cookie.write(None); let back = back.ok()?; let mut r = std::ptr::null_mut();
        MFCreateAsyncResult(std::ptr::null_mut(), back.as_raw(), state.as_ref().map_or(std::ptr::null_mut(), |s| s.as_raw()), &mut r).ok()?; let r = IMFAsyncResult::from_raw(r); r.SetStatus(S_OK)?; back.Invoke(&r) } }
    fn CancelObjectCreation(&self, _: Ref<IUnknown>) -> Result<()> { Ok(()) }
    fn EndCreateObject(&self, _: Ref<IMFAsyncResult>) -> Result<IUnknown> { self.0.cast() }
}
fn bag() -> Result<IMFAttributes> { unsafe { let mut a = std::ptr::null_mut(); MFCreateAttributes(&mut a, 3).ok()?; Ok(IMFAttributes::from_raw(a)) } }
fn now() -> f64 { f(|p| p.engine.clone().map_or(p.from, |e| unsafe { if p.played && !e.IsSeeking().as_bool() { e.GetCurrentTime() } else { p.from } })).unwrap_or(0.0) }
fn say(s: &str) { f(|p| p.said = s.into()); unsafe { let _ = InvalidateRect(f(|p| p.h), None, false); } }
pub fn note(s: &str) { f(|p| p.note = Some((s.into(), Instant::now()))); again(); }
fn again() { if let Some((b, s, v)) = f(|p| (p.bar, p.side, p.vol)) { unsafe { let _ = InvalidateRect(Some(b), None, false); let _ = InvalidateRect(Some(v), None, false); let _ = InvalidateRect(Some(s), None, false); } } }

/// Finds the video and plays it from `at`. Some failures in a row leave it to the page.
fn load(at: f64) {
    stop(); let Some(id) = f(|p| { p.from = at; p.id.clone() }) else { return }; say(if addons::finder().is_some() { "Getting the video\u{2026}" } else { "Getting the player ready. This happens only once\u{2026}" });
    away(move || { if addons::finder().is_none() { addons::get_finder(); } let r = find(&id).or_else(|no| if no { Err(no) } else { find(&id) }).ok(); (id, r) }, move |(id, r)| {
        if f(|p| p.id == id) != Some(true) { return; } let Some(r) = r else { return tell(FAILED, now() as isize) };
        let text = format!("{id}\t{}", r.title); let Some((h, lang)) = f(|p| { p.found = r; (p.h, p.lang.clone()) }) else { return }; unsafe { let _ = SetWindowTextW(h, &HSTRING::from(text)); } tell(NAMED, 0);
        let w = f(|p| p.found.words.iter().position(|w| !lang.is_empty() && w.0 == lang)).flatten(); words(w); if f(|p| p.open) == Some(Some(Side::Options)) { fill(); } watch::lay(); // behind another tab it waits until it is looked at
        if seen() { begin(at); } else { f(|p| p.hold = true); say(""); }
    });
}
/// Whether the tab is the one in front.
fn seen() -> bool { f(|p| (p.h, p.mini.is_some())).is_some_and(|(h, out)| out || unsafe { IsWindowVisible(h).as_bool() }) }
fn stop() { let old = f(|p| { p.turn += 1; TURN.store(p.turn, Ordering::Relaxed); p.heads = [None, None]; p.tracks.clear(); p.mse = None; p.played = false; p.over = false; p.ended = false; p.hold = false; p.stall = None; p.engine.take() }).flatten(); if let Some(e) = old { unsafe { let _ = e.Shutdown(); } } }
fn begin(at: f64) {
    stop(); let Some(((v, a), turn)) = f(|p| { p.got = 0; p.begun = Instant::now(); p.from = at; let v = p.pick().map(|v| v.1.clone()).unwrap_or_default(); ((v, p.found.audio.clone()), p.turn) }) else { return };
    for (i, u) in [v, a].into_iter().enumerate() { away(move || head(&u), move |h| { if f(|p| p.turn) != Some(turn) { return; } let Some(h) = h else { return retry() }; if f(|p| { p.heads[i] = Some(h); p.heads.iter().all(|h| h.is_some()) }) == Some(true) && start().is_err() { tell(FAILED, now() as isize); } }); }
}
/// The addresses stop working after some hours, and now and then at once: look again, but not forever.
fn retry() { let at = now(); if f(|p| { if p.tried.elapsed().as_secs() > 60 { p.tries = 0; } p.tried = Instant::now(); p.tries += 1; p.tries <= 2 }) == Some(true) { load(at); } else { stop(); tell(FAILED, at as isize); } }
fn start() -> Result<()> { unsafe {
    let Some((h, pic, turn, at, heads)) = f(|p| (p.h.0 as isize, p.pic, p.turn, p.from, std::mem::take(&mut p.heads))) else { return Ok(()) };
    let mut tracks = vec![]; let mut length = 0.0; for (i, d) in heads.into_iter().flatten().enumerate() { let (ask, jobs) = channel::<(u32, u64, u64)>(); let mut net = d.net; if i == 0 { length = d.len; }
        std::thread::spawn(move || while let Ok(mut j) = jobs.recv() { while let Ok(n) = jobs.try_recv() { j = n; } let (turn, off, len) = j; let mut b = Vec::with_capacity(PART); let mut done = 0; let hand = |b: Vec<u8>, last: bool| post(h, DATA, i, Box::into_raw(Box::new((turn, Some((b, last))))) as isize);
            let fine = net.pour(off, len, &mut |x| { b.extend_from_slice(x); done += x.len() as u64; let last = done >= len; if b.len() >= PART || last { hand(std::mem::replace(&mut b, Vec::with_capacity(if last { 0 } else { PART + 16384 })), last); } TURN.load(Ordering::Relaxed) == turn }); if !fine { post(h, DATA, i, Box::into_raw(Box::new((turn, None::<(Vec<u8>, bool)>))) as isize); } }); tracks.push(Track { ask, first: piece(&d.segs, at), next: piece(&d.segs, at), segs: d.segs, init: d.init, kind: d.kind, waiting: false, here: Default::default(), part: false, buf: None, cut: 0.0, far: false }); }
    let c: IMFMediaEngineClassFactory = CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_ALL)?; let hear: IMFMediaEngineNotify = Hear(h, turn).into();
    let a = bag()?; a.SetUnknown(&MF_MSE_CALLBACK, &hear.cast::<IMFMediaSourceExtensionNotify>()?)?; let mse = c.cast::<IMFMediaEngineClassFactoryEx>()?.CreateMediaSourceExtension(0, &a)?;
    let a = bag()?; a.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &hear)?; a.SetUnknown(&MF_MEDIA_ENGINE_EXTENSION, &IMFMediaEngineExtension::from(Give(mse.clone())))?; a.SetUINT64(&MF_MEDIA_ENGINE_PLAYBACK_HWND, pic.0 as u64)?; let e = c.CreateInstance(0, &a)?;
    f(|p| { p.tracks = tracks; p.length = length; p.mse = Some(mse); p.engine = Some(e.clone()); }); sound(); e.SetSource(&BSTR::from("feather:film"))?; e.Play() } }
fn opened() { let Some((h, turn, mse, kinds, len)) = f(|p| (p.h.0 as isize, p.turn, p.mse.clone(), p.tracks.iter().map(|t| (t.kind.clone(), t.init.clone())).collect::<Vec<_>>(), p.length)) else { return }; let Some(mse) = mse else { return }; unsafe {
    let _ = mse.SetDuration(len); let hear: IMFSourceBufferNotify = Hear(h, turn).into();
    for (i, (kind, init)) in kinds.iter().enumerate() { match mse.AddSourceBuffer(&BSTR::from(kind), &hear).and_then(|b| b.Append(init).map(|_| b)) { Ok(b) => { f(|p| p.tracks[i].buf = Some(b)); } Err(_) => return tell(FAILED, now() as isize) } }
    if let Some(Some(e)) = f(|p| p.engine.clone()) { let at = f(|p| p.from).unwrap_or(0.0); if at > 0.0 { let _ = e.SetCurrentTime(at); } } } pump(); }
/// So much is handed to the decoder at a time.
const PART: usize = 1 << 18;
/// `Film::turn` for the threads that load: what was asked for in another turn is not needed any more.
static TURN: AtomicU32 = AtomicU32::new(0);
/// Seconds kept ready ahead. More only costs memory.
const AHEAD: f64 = 20.0;
fn pump() {
    let at = now(); let mut broken = false; let end = f(|p| { for t in &mut p.tracks { let Some(b) = &t.buf else { continue }; if unsafe { b.GetUpdating() }.as_bool() { continue; }
            if let Some((d, last)) = t.here.pop_front() { if unsafe { b.Append(&d) }.is_ok() { t.part = !last; if last { t.next += 1; } } else { broken = true; } continue; }
            if t.part { continue; } // the rest of it is on its way
            if at - t.cut > 30.0 { let _ = unsafe { b.Remove(0.0, at - 8.0) }; t.cut = at; t.first = t.first.max(piece(&t.segs, at - 8.0) + 1).min(t.next); continue; } // what was seen
            if t.far && t.next > t.first { t.far = false; if let Some(s) = t.segs.get(t.next).filter(|s| s.at > at + 5.0) { let _ = unsafe { b.Remove(s.at + 0.1, p.length + 1.0) }; continue; } }
            if let Some(s) = t.segs.get(t.next).filter(|s| !t.waiting && s.at < at + if p.played { AHEAD } else { 5.0 }) { t.waiting = true; let _ = t.ask.send((p.turn, s.off, s.len)); } }
        let all = !p.ended && !p.tracks.is_empty() && p.tracks.iter().all(|t| t.next >= t.segs.len() && !t.waiting && t.here.is_empty() && t.buf.as_ref().is_some_and(|b| unsafe { !b.GetUpdating().as_bool() })); if all { p.ended = true; } all.then(|| p.mse.clone()).flatten() }).flatten();
    if broken { return retry(); }
    if let Some(m) = end { unsafe { let _ = m.SetEndOfStream(MF_MSE_ERROR_NOERROR); } }
}
fn seek(t: f64) { f(|p| p.page.end = None); let Some(Some(e)) = f(|p| { let t = t.clamp(0.0, (p.length - 0.5).max(0.0)); p.over = false; p.stall = None; p.from = t;
        // What is here already, or on its way, needs no second trip. Else everything goes, and it starts anew from there.
        if !p.tracks.iter().all(|k| { let i = piece(&k.segs, t); i >= k.first && (i < k.next || i == k.next && (k.waiting || k.part || !k.here.is_empty())) }) { p.turn += 1; TURN.store(p.turn, Ordering::Relaxed); p.ended = false; for k in &mut p.tracks { k.next = piece(&k.segs, t); k.first = k.next; k.waiting = false; k.here.clear(); if std::mem::take(&mut k.part) { if let Some(b) = &k.buf { let _ = unsafe { b.Abort() }; } } k.cut = t; k.far = true; } } p.engine.clone() }) else { return }; let t = f(|p| p.from).unwrap_or(t); unsafe { let _ = e.SetCurrentTime(t); } pump(); again(); }
fn paused() -> bool { f(|p| p.engine.clone()).flatten().is_none_or(|e| unsafe { e.IsPaused().as_bool() }) }
fn toggle() { f(|p| p.page.end = None); if f(|p| p.over) == Some(true) { seek(0.0); if let Some(Some(e)) = f(|p| p.engine.clone()) { let _ = unsafe { e.Play() }; } return again(); } if let Some(Some(e)) = f(|p| p.engine.clone()) { unsafe { let _ = if e.IsPaused().as_bool() || e.IsEnded().as_bool() { e.Play() } else { e.Pause() }; } } again(); }
fn sound() { if let Some(Some((e, v, m, s))) = f(|p| p.engine.clone().map(|e| (e, p.volume, p.silent, p.speed))) { unsafe { let _ = e.SetVolume(v); let _ = e.SetMuted(m); let _ = e.SetDefaultPlaybackRate(s as f64 / 100.0); let _ = e.SetPlaybackRate(s as f64 / 100.0); } } }
fn keep() { if let Some(t) = f(|p| format!("{:.2}\t{}\t{}\t{}\t{}\t{}\t{}", p.volume, p.want, p.lang, if p.lang.is_empty() { &p.last } else { &p.lang }, p.page.auto as u8, p.page.wide as u8, p.spot.map_or(String::new(), |s| format!("{},{},{}", s.0, s.1, s.2)))) { store::replace("film.txt", &t); } }
fn louder(by: f64) { level(f(|p| p.volume).unwrap_or(1.0) + by); keep(); }
fn level(to: f64) { f(|p| { p.volume = to.clamp(0.0, 1.0); p.silent = false; }); sound(); heard_now(!paused()); if f(|p| unsafe { IsWindowVisible(p.vol).as_bool() }) != Some(true) { note(&format!("Volume {:.0} %", f(|p| p.volume * 100.0).unwrap_or(0.0))); } }
fn words(w: Option<usize>) { let u = f(|p| { p.words = w; p.cues.clear(); w.and_then(|w| p.found.words.get(w)).map(|w| w.1.clone()) }).flatten(); subtitle(); if let Some(u) = u { away(move || Net::new(&u).and_then(|mut n| n.ask(None, None)).map(|b| cues(&String::from_utf8_lossy(&b))), move |c| { f(|p| if p.words == w { p.cues = c.unwrap_or_default(); }); subtitle(); }); } }
fn choose(w: Option<usize>) { f(|p| { if !p.lang.is_empty() { p.last = p.lang.clone(); } p.lang = w.and_then(|w| p.found.words.get(w)).map(|w| w.0.clone()).unwrap_or_default(); }); keep(); words(w); fill(); again(); }
fn play(id: &str) { f(|p| { p.loops = false; p.id = id.into(); p.found = Found::default(); p.tries = 0; p.most = u32::MAX; p.rows.clear(); p.cues.clear(); p.open = None; }); load(0.0); watch::reset(); }
fn next(by: isize) -> bool { let id = f(|p| { let i = p.items.iter().position(|x| x.0 == p.id)?; p.items.get(i.checked_add_signed(by)?).map(|x| x.0.clone()) }).flatten(); if let Some(i) = &id { play(i); } id.is_some() }
fn event(e: MF_MEDIA_ENGINE_EVENT) { match e {
    MF_MEDIA_ENGINE_EVENT_PLAYING => { f(|p| { p.played = true; p.stall = None; p.said.clear(); }); place(); }
    MF_MEDIA_ENGINE_EVENT_ERROR => retry(), MF_MEDIA_ENGINE_EVENT_FORMATCHANGE | MF_MEDIA_ENGINE_EVENT_LOADEDMETADATA => { mini::fit(); place(); }
    MF_MEDIA_ENGINE_EVENT_ENDED => if f(|p| { p.over |= p.loops; p.loops }) == Some(true) { toggle(); } else if !next(1) { f(|p| { p.over = true; if p.page.auto { p.page.end = Some(Instant::now()); } }); again(); }, _ => {} }
}
/// Keeps the loudspeaker on the tab right: playing, and muted or not.
fn heard_now(on: bool) { let n = f(|p| { let n = on as u8 | (p.silent as u8) << 1; (std::mem::replace(&mut p.loud, n) != n).then_some(n) }).flatten(); if let Some(n) = n { tell(SOUND, n as isize); } }
/// The state in words, for screen readers.
fn tells(at: f64, still: bool) { let Some((bar, t)) = f(|p| { let t = format!("{} {} of {}, {}p, speed {} %, volume {:.0} %{}", if p.over { "Ended" } else if still { "Paused" } else { "Playing" }, clock(at), clock(p.length), p.pick().map_or(0, |v| v.0), p.speed, p.volume * 100.0, if p.silent { ", muted" } else { "" }); (t != p.told).then(|| { p.told = t.clone(); (p.bar, t) }) }).flatten() else { return }; unsafe { let _ = SetWindowTextW(bar, &HSTRING::from(t)); } }
/// Several times a second: the time, sponsors, subtitles, and whether the net keeps up.
fn tick() {
    watch::tick();
    if f(|p| p.hold) == Some(true) && seen() { begin(f(|p| p.from).unwrap_or(0.0)); }
    let at = now(); let (Some(Some(e)), true) = (f(|p| p.engine.clone()), f(|p| p.played) == Some(true)) else { // not even the first picture after some seconds: a smaller one is here sooner
        if let Some(Some(q)) = f(|p| if p.begun.elapsed().as_secs() >= 4 && !p.tracks.is_empty() { p.slower() } else { None }) { f(|p| p.most = q); begin(at); note(&format!("Slow connection, now {q}p")); fill(); } tells(at, true); return again() }; let (still, ready) = unsafe { (e.IsPaused().as_bool() || e.IsEnded().as_bool(), e.GetReadyState()) }; pump();
    // Windows says it has enough even with nothing there, so the clock has to tell. After a sleep of the PC it starts anew.
    let stands = f(|p| { let t = Instant::now(); if still || at != p.stood.0 || p.stood.2.elapsed().as_secs() >= 2 { p.stood = (at, t, t); } p.stood.2 = t; p.stood.1.elapsed().as_millis() > 700 }) == Some(true);
    if let Some(Some(end)) = f(|p| p.found.sponsor.iter().find(|s| at >= s.0 && at < s.1 - 0.5 && s.1 < p.length + 1.0).map(|s| s.1)) { if !still { seek(end); note("Sponsor skipped"); } }
    if f(|p| p.stall.is_some_and(|s| s.elapsed().as_millis() > 700)) == Some(true) { note("Loading\u{2026}"); } else if f(|p| p.note.as_ref().is_some_and(|n| n.0 == "Loading\u{2026}")) == Some(true) { f(|p| p.note = None); }
    // Waiting for more than a few seconds: this quality is too much for the connection.
    let low = f(|p| { if still || ready >= 3 && !stands { p.stall = None; return None; } let since = p.stood.1; if p.stall.get_or_insert(since).elapsed().as_secs() < 5 { return None; } let now = p.pick()?.0; p.slower().or(p.found.video.iter().map(|v| v.0).filter(|v| *v < now).max()) }).flatten();
    if let Some(q) = low { f(|p| p.most = q); begin(at); note(&format!("Slow connection, now {q}p")); fill(); }
    heard_now(!still); let look = f(|p| p.h).is_some_and(|h| unsafe { !still && seen() && (f(|p| p.mini.is_some()) == Some(true) || !IsIconic(GetAncestor(h, GA_ROOT)).as_bool()) });
    unsafe { let _ = SetThreadExecutionState(if look { ES_CONTINUOUS | ES_DISPLAY_REQUIRED } else { ES_CONTINUOUS }); } tells(at, still); subtitle(); if f(|p| (p.full || p.mini.is_some()) && p.awake && p.moved.elapsed().as_secs() >= 3) == Some(true) { place(); if f(|p| p.full) == Some(true) { unsafe { let mut c = POINT::default(); let _ = GetCursorPos(&mut c); if f(|p| GetAncestor(WindowFromPoint(c), GA_PARENT) == p.h || WindowFromPoint(c) == p.h) == Some(true) { SetCursor(None); } } } } again();
}

// ---- where everything is ----
fn px(n: i32) -> i32 { n * f(|p| p.dpi).unwrap_or(96) / 96 }
fn size(h: HWND) -> (i32, i32) { let mut r = RECT::default(); unsafe { let _ = GetClientRect(h, &mut r); } (r.right, r.bottom) }
/// The shape of the video, width to height.
fn shape() -> (u32, u32) { let (mut x, mut y) = (16u32, 9u32); if let Some(Some(e)) = f(|p| p.engine.clone()) { unsafe { let _ = e.GetVideoAspectRatio(Some(&mut x), Some(&mut y)); let (mut nx, mut ny) = (0, 0); if (x == 0 || y == 0) && e.GetNativeVideoSize(Some(&mut nx), Some(&mut ny)).is_ok() { (x, y) = (nx, ny); } } } if x == 0 || y == 0 { (16, 9) } else { (x, y) } }
/// The picture, its bar and the panel: on the page, over the whole screen, or in the small window.
fn place() {
    let Some((h, pic, bar, side, out, full, open, edit)) = f(|p| { p.awake = !p.full && p.mini.is_none() || p.moved.elapsed().as_secs() < 3 || if p.mini.is_some() { !p.played } else { p.open.is_some() }; (p.h, p.pic, p.bar, p.side, p.mini, p.full, p.open, p.page.edit_now()) }) else { return }; let (w, high) = size(h); let awake = f(|p| p.awake) == Some(true); let b = px(46);
    let v = f(|p| p.page.shown()).unwrap_or_default(); let v = if full { RECT { right: w, bottom: high, ..Default::default() } } else { v }; let page = v; let v = if let Some(m) = out { let (w, high) = size(m); RECT { right: w, bottom: high, ..Default::default() } } else { v }; let (rw, rh) = (v.right - v.left, v.bottom - v.top); let (x, y) = shape();
    let (mut vw, mut vh) = (rw, (rw as i64 * y as i64 / x as i64) as i32); if vh > rh { (vw, vh) = ((rh as i64 * x as i64 / y as i64) as i32, rh); } let on = f(|p| p.played) == Some(true); let by = if full || out.is_some() { v.bottom - b } else { v.bottom };
    unsafe { let quiet = SWP_NOACTIVATE | SWP_NOOWNERZORDER; let was = size(pic); let _ = SetWindowPos(pic, None, v.left + (rw - vw) / 2, v.top + (rh - vh) / 2, vw.max(1), vh.max(1), quiet | SWP_NOZORDER | if on { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW });
        // Windows goes on drawing for the old size and stretches that, unless it is told.
        if size(pic) != was { if let Some(e) = f(|p| p.engine.clone()).flatten().and_then(|e| e.cast::<IMFMediaEngineEx>().ok()) { let _ = e.UpdateVideoStream(None, Some(&RECT { right: vw.max(1), bottom: vh.max(1), ..Default::default() }), None); } }
        let _ = SetWindowPos(bar, Some(HWND_TOP), v.left, by, rw, b, quiet | if awake { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW });
        if let Some((e, r)) = edit { let _ = SetWindowPos(HWND(e as _), None, r.left, r.top, r.right - r.left, r.bottom - r.top, quiet | SWP_NOZORDER); }
        let v = page; let by = if full { high - b } else { v.bottom }; let sw = px(300).min(w); let all = f(|p| p.rows.iter().map(|r| r.high).sum::<i32>()).unwrap_or(0) + title_high() + px(6); let sh = all.min(if open == Some(Side::Options) { (by - v.top.max(0) - px(16)).max(px(200)) } else { high * 2 / 3 }); let (sx, sy) = if open == Some(Side::Options) { (v.right - sw - px(8), by - sh - px(8)) } else { ((w - sw) / 2, (high - sh) / 2) };
        let _ = SetWindowPos(side, Some(HWND_TOP), sx.max(0), sy.max(0), sw, sh, quiet | if open.is_some() { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW }); let _ = InvalidateRect(Some(h), None, false); }
    f(|p| p.cue.clear()); subtitle(); upright(); share::fit();
}
/// The subtitle of this moment, over the picture.
fn subtitle() {
    let at = now(); let Some((sub, t, same, font)) = f(|p| { let t = if p.played { p.cues.iter().rev().find(|c| at >= c.0 && at < c.1).map(|c| c.2.clone()).unwrap_or_default() } else { String::new() }; let same = t == p.cue; p.cue = t.clone(); (p.sub, t, same, p.fonts[4]) }) else { return }; if same && !t.is_empty() { return; }
    unsafe { if t.is_empty() { if IsWindowVisible(sub).as_bool() { let _ = ShowWindow(sub, SW_HIDE); } return; }
        let Some((h, full, awake, v)) = f(|p| (p.mini.unwrap_or(p.h), p.full || p.mini.is_some(), p.awake, p.page.shown())) else { return }; let (w, high) = size(h); let v = if full { RECT { right: w, bottom: high, ..Default::default() } } else { v }; let w = v.right - v.left; let d = GetDC(Some(sub)); let old = SelectObject(d, font.into()); let mut r = RECT { right: w * 4 / 5, ..Default::default() }; let mut s = wide(&t);
        DrawTextW(d, &mut s, &mut r, DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX | DT_CENTER); SelectObject(d, old); ReleaseDC(Some(sub), d); let (bw, bh) = (r.right + px(20), r.bottom + px(8));
        let _ = SetWindowPos(sub, Some(HWND_TOP), v.left + (w - bw) / 2, v.bottom - if full && awake { px(64) } else { px(20) } - bh, bw, bh, SWP_NOACTIVATE | SWP_SHOWWINDOW); let _ = InvalidateRect(Some(sub), None, false); } share::fit();
}
#[derive(Clone, Copy, PartialEq)]
enum At { Play, Next, Line, Level, Sound, Words, Options, Page, Wide, Full, /** Of the small window: to the page, and away with it. */ Home, Shut }
/// The buttons of the bar with their left and right edge. Narrow: the less needed ones go.
fn spots(w: i32) -> Vec<(At, i32, i32)> {
    if f(|p| p.mini.is_some()) == Some(true) { let (a, e) = (px(36), px(6)); return vec![(At::Play, e, e + a), (At::Shut, w - e - a, w - e), (At::Home, w - e - 2 * a, w - e - a), (At::Sound, w - e - 3 * a, w - e - 2 * a), (At::Line, e + a, w - e - 3 * a)]; }
    let mut v = vec![(At::Play, px(6), px(42))]; let l = px(78); v.push((At::Next, px(42), l)); let mut r = w - px(6);
    for (a, need) in [(At::Full, 0), (At::Wide, 520), (At::Page, 480), (At::Options, 0), (At::Words, 440), (At::Level, 600), (At::Sound, 300)] { if w < px(need) { continue; } let wide = px(if a == At::Level { 84 } else { 36 }); v.push((a, r - wide, r)); r -= wide; } v.push((At::Line, l + px(8), r - px(8))); v
}
fn track(l: i32, r: i32) -> (i32, i32) { (l + px(50), r - px(56)) }
/// The line of the volume, with room for its dot at both ends.
fn groove(w: i32) -> Option<(i32, i32)> { spots(w).iter().find(|s| s.0 == At::Level).map(|s| (s.1 + px(8), s.2 - px(12))) }

// ---- drawing ----
fn text(d: HDC, font: HFONT, ink: COLORREF, s: &str, r: &mut RECT, how: DRAW_TEXT_FORMAT) -> i32 { unsafe { SelectObject(d, font.into()); SetTextColor(d, ink); SetBkMode(d, TRANSPARENT); let mut s = wide(s); if s.is_empty() { return 0; } DrawTextW(d, &mut s, r, how | DT_NOPREFIX) } }
fn block(d: HDC, c: COLORREF, l: i32, t: i32, r: i32, b: i32) { unsafe { SetBkColor(d, c); let r = RECT { left: l, top: t, right: r, bottom: b }; let _ = ExtTextOutW(d, 0, 0, ETO_OPAQUE, Some(&r), None, 0, None); } }
fn paint(h: HWND) { unsafe {
    if f(|p| p.h == h) == Some(true) { let mut ps = PAINTSTRUCT::default(); let d = BeginPaint(h, &mut ps); let (w, high) = size(h); watch::paint(d, &ps.rcPaint, w, high); let _ = EndPaint(h, &ps); return; }
    let mut ps = PAINTSTRUCT::default(); let d = BeginPaint(h, &mut ps); let (w, high) = size(h); if w > 0 && high > 0 { let m = CreateCompatibleDC(Some(d)); let b = CreateCompatibleBitmap(d, w, high); let old = SelectObject(m, b.into()); let font = SelectObject(m, GetStockObject(DEFAULT_GUI_FONT));
        let (at, still) = (now(), paused()); let s = f(|p| if h == p.bar { 1 } else if h == p.side { 2 } else if h == p.sub { 3 } else if h == p.vol { 5 } else if p.menu.is_some_and(|m| m.0 == h) { 4 } else { 0 }).unwrap_or(0);
        match s { 1 => draw_bar(m, w, high, at, still), 2 => draw_side(m, w, high), 4 => mini::draw_menu(m, w, high), 5 => draw_level(m, w, high), 3 => { let (a, t) = (px(10), px(4)); f(|p| { block(m, COLORREF(0x141414), 0, 0, w, high); let mut r = RECT { left: a, top: t, right: w - a, bottom: high }; text(m, p.fonts[4], COLORREF(0xe4e4e4), &p.cue, &mut r, DT_WORDBREAK | DT_CENTER); }); }
            _ => { f(|p| { block(m, COLORREF(0), 0, 0, w, high); let mut r = RECT { right: w, bottom: high, ..Default::default() }; text(m, p.fonts[0], COLORREF(0x9a9a9a), &p.said, &mut r, DT_SINGLELINE | DT_CENTER | DT_VCENTER); }); } }
        let _ = BitBlt(d, 0, 0, w, high, Some(m), 0, 0, SRCCOPY); SelectObject(m, font); SelectObject(m, old); let _ = DeleteObject(b.into()); let _ = DeleteDC(m); } let _ = EndPaint(h, &ps); } }
fn dot(d: HDC, ink: COLORREF, x: i32, y: i32, c: i32) { unsafe { let (o, n) = (SelectObject(d, GetStockObject(DC_BRUSH)), SelectObject(d, GetStockObject(NULL_PEN))); SetDCBrushColor(d, ink); let _ = Ellipse(d, x - c, y - c, x + c + 1, y + c + 1); SelectObject(d, o); SelectObject(d, n); } }
fn draw_level(d: HDC, w: i32, high: i32) { let (t, b, q, x) = (px(14), high - px(14), px(2), w / 2); f(|p| { let k = p.look; let y = b - ((b - t) as f64 * if p.silent { 0.0 } else { p.volume }).round() as i32; block(d, k.front, 0, 0, w, high); block(d, k.hot, x - q, t, x + q, b); block(d, k.mark, x - q, y, x + q, b); dot(d, k.mark, x, y, q * 5 / 2); }); }
/// Shows the upright volume while the mouse is on the speaker or on it.
fn upright() {
    let Some((bar, vol)) = f(|p| (p.bar, p.vol)) else { return }; let (w, _) = size(bar); let at = spots(w).into_iter().find(|s| s.0 == At::Sound).filter(|_| groove(w).is_none());
    unsafe { let was = IsWindowVisible(vol).as_bool(); let Some(s) = at.filter(|_| IsWindowVisible(bar).as_bool()) else { if was { let _ = ShowWindow(vol, SW_HIDE); } return }; let (mut c, mut b, mut v) = (POINT::default(), RECT::default(), RECT::default()); let _ = GetCursorPos(&mut c); let _ = GetWindowRect(bar, &mut b); let _ = GetWindowRect(vol, &mut v); let under = WindowFromPoint(c);
        let on = GetCapture() == vol || under == bar && c.x - b.left >= s.1 && c.x - b.left < s.2 || was && under == vol; if !on { if was { let _ = ShowWindow(vol, SW_HIDE); } return; } if was { return; }
        let mut p = [POINT { x: b.left + s.1, y: b.top }]; if let Ok(parent) = GetParent(bar) { let _ = ScreenToClient(parent, &mut p[0]); } let high = px(124).min(p[0].y); if high < px(50) { return; } let _ = SetWindowPos(vol, Some(HWND_TOP), p[0].x, p[0].y - high, s.2 - s.1, high, SWP_NOACTIVATE | SWP_SHOWWINDOW); let _ = InvalidateRect(Some(vol), None, false); }
}
fn draw_bar(d: HDC, w: i32, high: i32, at: f64, still: bool) {
    let all = spots(w); let (dpi, hover) = (px(96), f(|p| p.mouse).unwrap_or((-1, -1))); let q = |n: i32| n * dpi / 96; let loud = groove(w); let line = all.iter().find(|s| s.0 == At::Line).map(|s| track(s.1, s.2)).unwrap_or((0, 0));
    f(|p| { let k = p.look; block(d, k.front, 0, 0, w, high);
        for &(a, l, r) in &all { if matches!(a, At::Line | At::Level) { continue; } let on = match a { At::Options => p.open == Some(Side::Options), At::Words => p.words.is_some(), _ => false }; if hover.0 >= l && hover.0 < r { block(d, k.hot, l + q(2), q(6), r - q(2), high - q(6)); }
            let g = match a { At::Play => if p.over { "\u{E72C}" } else if still { "\u{E768}" } else { "\u{E769}" }, At::Next => "\u{E893}", At::Sound => if p.silent || p.volume == 0.0 { "\u{E74F}" } else if p.volume < 0.5 { "\u{E993}" } else { "\u{E767}" }, At::Words => "\u{E7F0}", At::Wide => "\u{E9A6}", At::Options => "\u{E713}", At::Page => "\u{E774}", At::Home => "\u{EE47}", At::Shut => "\u{E711}", _ => if p.full { "\u{E73F}" } else { "\u{E740}" } };
            let none = a == At::Words && p.found.words.is_empty(); text(d, p.fonts[3], if on { k.mark } else if none { k.hot } else { k.ink }, g, &mut RECT { left: l, top: 0, right: r, bottom: high }, DT_SINGLELINE | DT_CENTER | DT_VCENTER); }
        let dot = |x: i32, c: i32, y: i32| dot(d, k.mark, x, y, c);
        let t = p.drag.unwrap_or(at); let (l, r) = line; let y = high / 2; if let Some((a, b)) = loud { let x = a + ((b - a) as f64 * if p.silent { 0.0 } else { p.volume }).round() as i32; block(d, k.hot, a, y - q(2), b, y + q(2)); block(d, k.mark, a, y - q(2), x, y + q(2)); dot(x, q(5), y); } if r > l { let x = |t: f64| l + ((r - l) as f64 * (t / p.length.max(1.0)).clamp(0.0, 1.0)) as i32; block(d, k.hot, l, y - q(2), r, y + q(2)); for s in &p.found.sponsor { block(d, COLORREF(0x4aa84a), x(s.0), y - q(2), x(s.1), y + q(2)); } block(d, k.mark, l, y - q(2), x(t), y + q(2)); dot(x(t), q(6), y);
            let said = p.note.as_ref().filter(|n| n.1.elapsed().as_secs() < 4).map(|n| n.0.clone()); text(d, p.fonts[1], k.soft, &clock(t), &mut RECT { left: l - q(58), top: 0, right: l - q(10), bottom: high }, DT_SINGLELINE | DT_RIGHT | DT_VCENTER); text(d, p.fonts[1], k.soft, &clock(p.length), &mut RECT { left: r + q(10), top: 0, right: r + q(58), bottom: high }, DT_SINGLELINE | DT_VCENTER);
            if let Some(s) = said { text(d, p.fonts[1], k.ink, &s, &mut RECT { left: l, top: q(2), right: r, bottom: y - q(4) }, DT_SINGLELINE | DT_CENTER | DT_VCENTER | DT_END_ELLIPSIS); } } });
}
fn measure(d: HDC, p: &mut Film, w: i32) { let dpi = p.dpi; let z = |n: i32| n * dpi / 96; for r in p.rows.iter_mut().filter(|r| r.high == 0) { let mut q = RECT { right: (w - z(32 + 22 * r.deep)).max(1), ..Default::default() }; let mut n = 0; if !r.head.is_empty() { n += z(18); } if !r.body.is_empty() { text(d, p.fonts[0], p.look.ink, &r.body, &mut q, DT_CALCRECT | DT_WORDBREAK | DT_EDITCONTROL); n += q.bottom; } r.high = n + z(16); } }
fn title_high() -> i32 { px(44) }
fn draw_side(d: HDC, w: i32, high: i32) {
    let (top, dpi) = (title_high(), px(96)); let q = |n: i32| n * dpi / 96; f(|p| { let k = p.look; block(d, k.field, 0, 0, w, high); let mut y = top - p.scroll;
        measure(d, p, w); for (i, r) in p.rows.iter().enumerate() { let l = q(16 + 22 * r.deep); let wide = w - l - q(16);
            if y + r.high > top && y < high { let click = r.act != Act::None; if click && p.hot == Some(i) { block(d, k.hot, q(6), y, w - q(6), y + r.high); } let mut t = y + q(8); if !r.head.is_empty() { text(d, p.fonts[1], k.soft, &r.head, &mut RECT { left: l, top: t, right: l + wide, bottom: t + q(18) }, DT_SINGLELINE | DT_END_ELLIPSIS); t += q(18); }
                text(d, p.fonts[0], if r.on || r.act == Act::Login { k.mark } else { k.ink }, &r.body, &mut RECT { left: l, top: t, right: l + wide, bottom: y + r.high }, DT_WORDBREAK | DT_EDITCONTROL); }
            y += r.high; }
        block(d, k.front, 0, 0, w, top); let n = match p.open { Some(Side::Save) => "Save to…", Some(Side::Ask) => "Sign in to YouTube", _ => "Options" }; text(d, p.fonts[2], k.ink, n, &mut RECT { left: q(16), top: 0, right: w - q(50), bottom: top }, DT_SINGLELINE | DT_VCENTER); text(d, p.fonts[3], k.soft, "\u{E711}", &mut RECT { left: w - q(44), top: 0, right: w, bottom: top }, DT_SINGLELINE | DT_CENTER | DT_VCENTER); for (l, t, r, b) in [(0, 0, w, 1), (0, high - 1, w, high), (0, 0, 1, high), (w - 1, 0, w, high)] { block(d, k.hot, l, t, r, b); } });
}
/// Puts into the panel what it is open for.
fn fill() {
    f(|p| { let (q, s) = (p.pick().map_or(0, |v| v.0), p.scroll); p.hot = None; let mut v = vec![]; match p.open {
        Some(Side::Options) => { for (i, x) in p.found.video.iter().enumerate() { v.push(Row { on: x.0 == q, ..row(if i == 0 { "Quality" } else { "" }, &format!("{}p", x.0), 0, Act::Quality(x.0)) }); } for (i, x) in [50, 75, 100, 125, 150, 175, 200].into_iter().enumerate() { v.push(Row { on: x == p.speed, ..row(if i == 0 { "Speed" } else { "" }, &if x == 100 { "Normal".into() } else { format!("{}\u{d7}", x as f64 / 100.0) }, 0, Act::Speed(x)) }); }
            if p.found.words.is_empty() { v.push(row("Subtitles", "This video has none", 0, Act::None)); } else { v.push(Row { on: p.words.is_none(), ..row("Subtitles", "Off", 0, Act::Words(None)) }); for (i, x) in p.found.words.iter().enumerate() { v.push(Row { on: p.words == Some(i), ..row("", &x.0, 0, Act::Words(Some(i))) }); } } }
        Some(Side::Save) => for (l, n, on) in &p.page.saves { v.push(Row { on: *on, ..row("", &format!("{}   {n}", if *on { "\u{2713}" } else { "\u{2003}" }), 0, Act::Put(l.clone(), !on)) }); },
        Some(Side::Ask) => { v.push(row("", "Liking, subscribing, saving and commenting need your YouTube account. Sign in once on Google's own page; after that you come back to this video.", 0, Act::None)); v.push(Row { on: true, ..row("", "Sign in", 0, Act::Login) }); v.push(row("", "Not now", 0, Act::Close)); } None => {} } p.rows = v; p.scroll = s; }); roll(0); again();
}
fn roll(by: i32) { let Some(side) = f(|p| p.side) else { return }; let (wide, high) = size(side); let high = high - title_high(); unsafe { let d = GetDC(Some(side)); let old = SelectObject(d, GetStockObject(DEFAULT_GUI_FONT)); f(|p| measure(d, p, wide)); SelectObject(d, old); ReleaseDC(Some(side), d); } f(|p| { let all: i32 = p.rows.iter().map(|r| r.high).sum(); p.scroll = (p.scroll + by).clamp(0, (all - high).max(0)); }); again(); }
fn show(s: Option<Side>) { f(|p| { p.open = if p.open == s { None } else { s }; p.scroll = 0; p.rows.clear(); }); fill(); place(); }

// ---- mouse and keys ----
fn press(a: At) { match a { At::Play => toggle(), At::Next => { watch::forward(); } At::Sound => { f(|p| if p.volume == 0.0 { p.volume = 0.5; p.silent = false; } else { p.silent = !p.silent; }); sound(); heard_now(!paused()); again(); } At::Words => { // the language of last time, else English, else what was said in the video
        let w = f(|p| if p.words.is_some() { None } else { let w = &p.found.words; w.iter().position(|w| w.0 == p.last).or_else(|| w.iter().position(|w| w.0.starts_with("English"))).or_else(|| w.iter().position(|w| w.0.ends_with("(automatic)"))).or((!w.is_empty()).then_some(0)) }).flatten(); choose(w); }
    At::Wide => { f(|p| { p.page.wide = !p.page.wide; p.page.scroll = 0; }); keep(); watch::lay(); } At::Options => show(Some(Side::Options)), At::Page => tell(PAGE, now() as isize), At::Full => tell(WHOLE, 2), At::Home => mini::home(), At::Shut => { if !paused() { toggle(); } mini::back(); } At::Line | At::Level => {} } }
fn act(a: Act) { match a { Act::None => {} Act::Close => show(None), Act::Play(i) => { f(|p| if !p.items.iter().any(|x| x.0 == i) { p.list.clear(); p.items.clear(); }); play(&i); } Act::Words(w) => choose(w), Act::Speed(s) => { f(|p| p.speed = s); sound(); fill(); }
    Act::Quality(q) => { let at = now(); f(|p| { p.want = q; p.most = u32::MAX; }); keep(); begin(at); fill(); } Act::Link(u) => if let Some(h) = f(|p| p.h) { send(unsafe { GetAncestor(h, GA_ROOT) }, 1, &u); }, a => watch::act(a) } }
fn key(k: u32) { unsafe { let down = |k: VIRTUAL_KEY| GetKeyState(k.0 as i32) < 0; let v = VIRTUAL_KEY(k as u16); let pass = || tell(KEY, k as isize | (down(VK_CONTROL) as isize | (down(VK_SHIFT) as isize) << 1 | (down(VK_MENU) as isize) << 2) << 16);
    if v == VK_F4 && down(VK_MENU) { if let Some(h) = f(|p| p.h) { post(GetAncestor(h, GA_ROOT).0 as isize, WM_CLOSE, 0, 0); } return; } if down(VK_CONTROL) || down(VK_MENU) { return pass(); } let at = now(); match v {
    VK_SPACE | VK_K | VK_MEDIA_PLAY_PAUSE => toggle(), VK_LEFT => seek(at - 5.0), VK_RIGHT => seek(at + 5.0), VK_J => seek(at - 10.0), VK_L => seek(at + 10.0), VK_UP => louder(0.05), VK_DOWN => louder(-0.05), VK_M => press(At::Sound), VK_C => press(At::Words), VK_F => press(At::Full),
    VK_T => press(At::Wide), VK_I => mini::swap(), VK_PRIOR => watch::roll(-px(500)), VK_NEXT => watch::roll(px(500)), VK_N if down(VK_SHIFT) => { watch::forward(); } VK_P if down(VK_SHIFT) => { next(-1); } VK_ESCAPE => if share::shut() {} else if f(|p| p.full) == Some(true) { tell(WHOLE, 0) } else if f(|p| p.open.is_some()) == Some(true) { show(None) } else { f(|p| { p.page.end = None; p.note = None; }); }, VK_HOME => seek(0.0),
    _ if (0x30..=0x39).contains(&k) => { let l = f(|p| p.length).unwrap_or(0.0); seek(l * (k - 0x30) as f64 / 10.0) } _ => pass() } } }
fn line_at(h: HWND, x: i32) -> Option<f64> { let (w, _) = size(h); let (l, r) = spots(w).iter().find(|s| s.0 == At::Line).map(|s| track(s.1, s.2))?; (r > l).then(|| f(|p| p.length * ((x - l) as f64 / (r - l) as f64).clamp(0.0, 1.0))).flatten() }
fn pull(h: HWND, x: i32, y: i32) { if f(|p| p.vol) == Some(h) { let (t, b) = (px(14), size(h).1 - px(14)); return level(((b - y) as f64 / (b - t).max(1) as f64 * 100.0).round() / 100.0); } if let Some((l, r)) = groove(size(h).0) { level(((x - l) as f64 / (r - l) as f64 * 100.0).round() / 100.0); } }
/// The line of the panel under the mouse. True: another one than before.
fn point(y: i32) -> bool { let top = title_high(); f(|p| { let mut at = top - p.scroll; let new = p.rows.iter().position(|r| { at += r.high; y > top && y < at && y >= at - r.high }); std::mem::replace(&mut p.hot, new) != new }) == Some(true) }
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT { unsafe {
    let (x, y) = ((l.0 & 0xffff) as i16 as i32, (l.0 >> 16 & 0xffff) as i16 as i32); let Some((root, bar, side, pic, sub)) = f(|p| (p.h, p.bar, p.side, p.pic, p.sub)) else { return DefWindowProcW(h, m, w, l) };
    if let Some(r) = mini::proc(h, m, w, l).or_else(|| share::proc(h, m, l)) { return r; }
    match m {
        WM_RBUTTONUP if h == root && watch::in_video(x, y) => mini::menu(),
        WM_NCHITTEST if h == pic || h == sub => return LRESULT(HTTRANSPARENT as isize), WM_ERASEBKGND => return LRESULT(1), WM_PAINT => paint(h), WM_MOUSEACTIVATE => { let _ = SetFocus(Some(root)); return LRESULT(MA_ACTIVATE as isize); }
        WM_DESTROY if h == root => PostQuitMessage(0), WM_SIZE if h == root => { f(|p| for r in &mut p.rows { r.high = 0; }); watch::lay(); }
        DATA => { let d = *Box::from_raw(l.0 as *mut (u32, Option<(Vec<u8>, bool)>)); let bad = f(|p| { if d.0 != p.turn { return false; } let Some(t) = p.tracks.get_mut(w.0) else { return false }; match d.1 { Some(x) => { p.got += x.0.len() as u64; if x.1 { t.waiting = false; } t.here.push_back(x); false } None => true } }); if bad == Some(true) { retry(); } else { pump(); } }
        OPEN => if f(|p| p.mse.is_some() && p.tracks.iter().all(|t| t.buf.is_none())) == Some(true) { opened(); }, PUMP => pump(), EVENT => if f(|p| p.engine.is_some()) == Some(true) { event(MF_MEDIA_ENGINE_EVENT(w.0 as i32)); }, DO => (*Box::from_raw(l.0 as *mut Job))(),
        WM_TIMER if w.0 == 2 => watch::step(), WM_TIMER => { tick(); static BEAT: AtomicU32 = AtomicU32::new(1); let n = BEAT.fetch_add(1, Ordering::Relaxed); if n % 80 == 32 { let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX); } // what starting needed goes back
            if !IsWindow(Some(GetAncestor(root, GA_PARENT))).as_bool() { PostQuitMessage(0); } }
        WM_DPICHANGED_AFTERPARENT if h == root => { f(|p| { let d = GetDpiForWindow(h) as i32; if d != p.dpi { p.dpi = d; for o in std::mem::replace(&mut p.fonts, fonts(&p.name, p.size, d)) { let _ = DeleteObject(o.into()); } for r in &mut p.rows { r.high = 0; } } }); watch::pen(None); watch::lay(); }
        WM_COPYDATA if h == root => { let d = &*(l.0 as *const COPYDATASTRUCT); if !d.lpData.is_null() { let s = String::from_utf16_lossy(std::slice::from_raw_parts(d.lpData as *const u16, d.cbData as usize / 2)); if d.dwData == 2 { watch::lent(s); } else if d.dwData == 3 { watch::find(s.trim_end_matches('\0')); } else if let Some(k) = colours_of(&s) { f(|p| p.look = k); again(); let _ = InvalidateRect(Some(root), None, false); } } return LRESULT(1); }
        MUTE => { f(|p| p.silent = w.0 != 0); sound(); heard_now(!paused()); again(); } MINI => mini::swap(), FULL => if { if w.0 != 0 { mini::back(); } f(|p| std::mem::replace(&mut p.full, w.0 != 0) != (w.0 != 0)) } == Some(true) { f(|p| { p.moved = Instant::now(); p.open = None; }); if w.0 != 0 { watch::pen(None); } watch::lay(); let _ = InvalidateRect(Some(root), None, false); },
        WM_KEYDOWN | WM_SYSKEYDOWN => key(w.0 as u32), WM_XBUTTONUP => tell(TRAVEL, if (w.0 >> 16) & 0xffff == 1 { -1 } else { 1 }),
        WM_MOUSEWHEEL => { let n = (w.0 >> 16) as i16 as i32; let mut p = POINT { x, y }; let _ = ScreenToClient(root, &mut p); let mut r = RECT::default(); let _ = GetWindowRect(side, &mut r); if IsWindowVisible(side).as_bool() && PtInRect(&r, POINT { x, y }).as_bool() { roll(-n * px(90) / 120); } else if { let vol = f(|p| p.vol).unwrap_or_default(); let over = |h: HWND| { let mut r = RECT::default(); let _ = GetWindowRect(h, &mut r); IsWindowVisible(h).as_bool() && PtInRect(&r, POINT { x, y }).as_bool() }; f(|p| p.full) == Some(true) || over(bar) || over(vol) } { louder(n as f64 / 2400.0); } else { watch::roll(-n * px(120) / 120); } }
        WM_MOUSEMOVE => { let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 }; let _ = TrackMouseEvent(&mut t);
            let mut c = POINT::default(); let _ = GetCursorPos(&mut c); static LAST: std::sync::Mutex<(i32, i32)> = std::sync::Mutex::new((0, 0)); let fresh = LAST.lock().is_ok_and(|mut l| std::mem::replace(&mut *l, (c.x, c.y)) != (c.x, c.y)); if fresh { if f(|p| { p.moved = Instant::now(); !p.awake }) == Some(true) { place(); } }
            if h != root { upright(); } if h != root && w.0 & 1 != 0 && f(|p| p.pull) == Some(true) { pull(h, x, y); }
            if h == bar { let t = if f(|p| p.drag.is_some()) == Some(true) { line_at(h, x) } else { None }; f(|p| { p.mouse = (x, y); if t.is_some() { p.drag = t; } }); again(); }
            if h == side { if point(y) { again(); } } if h == root && !watch::drag(y) { watch::hover(x, y); } }
        WM_MOUSELEAVE => { f(|p| { p.mouse = (-1, -1); p.hot = None; }); upright(); if h == root { watch::cool(); } again(); }
        WM_SETCURSOR if f(|p| p.full && !p.awake) == Some(true) => { SetCursor(None); return LRESULT(1); }
        WM_SETCURSOR if h == root && w.0 == root.0 as usize && watch::hot() => { SetCursor(LoadCursorW(None, IDC_HAND).ok()); return LRESULT(1); }
        WM_CTLCOLOREDIT => if let Some(k) = f(|p| p.look) { let d = HDC(w.0 as _); SetTextColor(d, k.ink); SetBkColor(d, k.field); SetDCBrushColor(d, k.field); return LRESULT(GetStockObject(DC_BRUSH).0 as isize); }, WM_MBUTTONUP if h == root => watch::press(x, y, true),
        WM_LBUTTONDOWN => { let out = f(|p| p.mini.is_some()) == Some(true); if h == root || !out { let _ = SetFocus(Some(root)); } if h == root { if f(|p| p.open.is_some()) == Some(true) { show(None); } else if watch::in_video(x, y) { if out { mini::back(); } else { toggle(); } } else { watch::press(x, y, GetKeyState(VK_CONTROL.0 as i32) < 0); } } else if h == bar { let (ww, _) = size(h); if let Some(s) = spots(ww).into_iter().find(|s| x >= s.1 && x < s.2) { if s.0 == At::Line { let t = line_at(h, x); f(|p| p.drag = t); SetCapture(h); again(); } else if s.0 == At::Level { f(|p| p.pull = true); SetCapture(h); pull(h, x, y); } else { press(s.0); } } } else if h == f(|p| p.vol).unwrap_or_default() { f(|p| p.pull = true); SetCapture(h); pull(h, x, y); }
            else if h == side { let (ww, _) = size(h); point(y); if y < title_high() { if x > ww - px(44) { show(None); } } else if let Some(a) = f(|p| p.hot.and_then(|i| p.rows.get(i)).map(|r| r.act.clone())).flatten() { act(a); } } }
        WM_LBUTTONDBLCLK if h == root && watch::in_video(x, y) => { if f(|p| p.came.elapsed().as_millis() > 600) == Some(true) { toggle(); tell(WHOLE, 2); } } WM_LBUTTONDBLCLK => { SendMessageW(h, WM_LBUTTONDOWN, Some(w), Some(l)); }
        WM_LBUTTONUP if h == root => { watch::drop_it(); } WM_LBUTTONUP if h == bar || f(|p| p.vol) == Some(h) => { if f(|p| std::mem::take(&mut p.pull)) == Some(true) { let _ = ReleaseCapture(); keep(); upright(); } if let Some(Some(t)) = f(|p| p.drag.take()) { let _ = ReleaseCapture(); seek(t); } }
        _ => return DefWindowProcW(h, m, w, l) } LRESULT(0) } }
fn fonts(name: &str, size: i32, dpi: i32) -> [HFONT; 7] {
    // Windows' variable font looks spaced out here, and its bold is a made-up one. The plain one has a real half-bold.
    let plain = name.starts_with("Segoe UI"); let (name, strong) = if plain { ("Segoe UI", "Segoe UI Semibold") } else { (name, name) }; let bold = if plain { 400 } else { 700 };
    let make = |s: i32, heavy: i32, n: &str| unsafe { CreateFontW(-s * dpi / 96, 0, 0, 0, heavy, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, FONT_QUALITY(6), 0, &HSTRING::from(n)) }; [make(size, 400, name), make(size - 2, 400, name), make(size + 1, bold, strong), make(15, 400, "Segoe Fluent Icons"), make(22, 400, name), make(size + 6, bold, strong), make(size, bold, strong)]
}
fn colours_of(s: &str) -> Option<Look> { let c: Vec<COLORREF> = s.split(',').filter_map(|c| c.parse().ok().map(COLORREF)).collect(); let &[back, front, field, ink, soft, hot, mark] = c.as_slice() else { return None }; Some(Look { back, front, field, ink, soft, hot, mark }) }
/// `--film window tab video playlist second colours size font`
pub fn run(a: &[String]) -> Option<()> { unsafe {
    let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2); CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().ok()?; let parent = HWND(a.first()?.parse::<isize>().ok()? as _); if !IsWindow(Some(parent)).as_bool() { return None; }
    // The browser may end without a word; its player must not stay behind.
    let mut owner = 0; GetWindowThreadProcessId(parent, Some(&mut owner)); let owner = OpenProcess(PROCESS_SYNCHRONIZE, false, owner).ok()?.0 as isize; std::thread::spawn(move || { WaitForSingleObject(HANDLE(owner as _), INFINITE); std::process::exit(0); });
    let look = colours_of(a.get(5)?)?; let dpi = GetDpiForWindow(parent) as i32; let old = store::read("film.txt"); let old: Vec<&str> = old.trim().split('\t').collect();
    let me: HINSTANCE = GetModuleHandleW(None).ok()?.into(); RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: me, lpszClassName: w!("FeatherFilm"), hCursor: LoadCursorW(None, IDC_ARROW).ok()?, style: CS_DBLCLKS, ..Default::default() });
    let make = |p: HWND| CreateWindowExW(WS_EX_NOPARENTNOTIFY, w!("FeatherFilm"), PCWSTR::null(), WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS, 0, 0, 10, 10, Some(p), None, Some(me), None).ok(); let h = make(parent)?; let (pic, bar, side, sub, vol) = (make(h)?, make(h)?, make(h)?, make(h)?, make(h)?);
    let list = a.get(3)?.clone(); let id = a.get(2)?.clone(); F.set(Some(Film { tab: a.get(1)?.parse().ok()?, h, pic, bar, side, sub, share: None, vol, look, dpi, fonts: fonts(a.get(7)?, a.get(6)?.parse().ok()?, dpi), id: id.clone(), items: vec![], found: Found::default(), want: old.get(1).and_then(|q| q.parse().ok()).unwrap_or(1080), most: u32::MAX, hold: false, told: String::new(), name: a.get(7)?.clone(), size: a.get(6)?.parse().ok()?, from: 0.0, said: String::new(), turn: 0, heads: [None, None],
        engine: None, mse: None, tracks: vec![], length: 0.0, ended: false, played: false, over: false, tries: 0, tried: Instant::now(), stall: None, volume: old.first().and_then(|v| v.parse().ok()).unwrap_or(1.0f64).clamp(0.0, 1.0), silent: false, speed: 100, words: None, cues: vec![], cue: String::new(), lang: old.get(2).unwrap_or(&"").to_string(), last: old.get(3).unwrap_or(&"").to_string(), note: None,
        open: None, rows: vec![], scroll: 0, hot: None, page: watch::Page::new(old.get(4) != Some(&"0"), old.get(5) == Some(&"1")), list: list.clone(), born: Instant::now(), lends: a.get(8).is_some_and(|l| l == "1"), full: false, moved: Instant::now(), mouse: (-1, -1), awake: true, drag: None, pull: false, loud: 0, got: 0, begun: Instant::now(), loops: false, mini: None, spot: old.get(6).and_then(|s| { let v: Vec<i32> = s.split(',').filter_map(|n| n.parse().ok()).collect(); let &[x, y, w] = v.as_slice() else { return None }; Some((x, y, w)) }), held: None, came: Instant::now(), menu: None, stood: (0.0, Instant::now(), Instant::now()) }));
    tell(READY, h.0 as isize); // some editions of Windows come without the media parts
    if LoadLibraryExW(w!("mfplat.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).is_err() || MFStartup(MF_VERSION, MFSTARTUP_LITE).is_err() { tell(FAILED, 0); return None; } load(a.get(4)?.parse().ok()?); SetTimer(Some(h), 1, 250, None);
    watch::lay();
    let mut m = MSG::default(); while GetMessageW(&mut m, None, 0, 0).as_bool() { if watch::typed(&m) { continue; } let _ = TranslateMessage(&m); DispatchMessageW(&m); } stop(); Some(())
} }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn addresses() {
        assert_eq!(video("https://www.youtube.com/watch?v=9bZkp7q19f0&t=1m5s"), Some(("9bZkp7q19f0".into(), "".into(), 65))); assert_eq!(video("https://m.youtube.com/watch?list=PLab-_1&v=9bZkp7q19f0&app=m&t=90#x"), Some(("9bZkp7q19f0".into(), "PLab-_1".into(), 90)));
        for u in ["https://www.youtube.com/", "https://www.youtube.com/shorts/9bZkp7q19f0", "https://evil.com/watch?v=9bZkp7q19f0", "https://www.youtube.com/watch?v=--exec%20abc", "http://www.youtube.com/watch?v=9bZkp7q19f0"] { assert_eq!(video(u), None, "{u}"); }
    }
    #[test]
    fn json_and_words() {
        let d = J::read(r#" {"a":[1,-2.5,true,null,{"b":"x\n\"\u0160\ud83d\ude00"}],"c":{"b":"y"}} "#).unwrap(); assert_eq!(d.first("b").str(), "x\n\"\u{160}\u{1f600}"); assert_eq!(d.get("a").list().len(), 5); let mut v = vec![]; d.all("b", &mut v); assert_eq!(v.len(), 2);
        for bad in ["", "{", "[1,", "{\"a\" 1}", "\"\\u12", "\"abc"] { assert_eq!(J::read(bad), None, "{bad}"); } assert_eq!(J::read(&"[".repeat(5000)), None);
        let c = cues("WEBVTT\nKind: captions\n\n00:00:01.500 --> 00:00:03.000 align:start\n \nso<00:00:12.759><c> in</c>\n\n00:00:03.000 --> 00:00:03.010\nso in\n\n01:00:04.000 --> 01:00:05.000\nTom &amp; I\nx"); assert_eq!(c, [(1.5, 3.0, "so in".into()), (3604.0, 3605.0, "Tom & I\nx".into())]);
    }
    #[test]
    fn pieces() {
        let mut b = vec![0, 0, 0, 8]; b.extend(b"ftyp"); b.extend([0, 0, 0, 56]); b.extend(b"sidx"); b.extend([0u8; 4]); for n in [1u32, 1000, 0, 0, 2, 500, 2000, 0, 700, 3000, 0] { b.extend(n.to_be_bytes()); }
        let (n, s, len) = index(&b).unwrap(); assert_eq!((n, s.len(), len), (8, 2, 5.0)); assert_eq!((s[0].off, s[0].len, s[1].off, s[1].at), (64, 500, 564, 2.0)); assert_eq!((piece(&s, 0.0), piece(&s, 2.5), piece(&s, 99.0)), (0, 1, 1)); assert!(index(&b[..30]).is_none());
    }
}
