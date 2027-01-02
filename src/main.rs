#![cfg_attr(not(test), windows_subsystem = "windows")]
//! Feather: a small browser. This program is only the frame around the page: plain Win32, no toolkit.
mod addons;
mod backup;
mod bubble;
mod engine; mod film;
mod icon;
mod import;
mod pages;
mod panel;
mod photo;
mod settings;
mod store;
mod vault;

use engine::{Opener, View};
use panel::{ask, card, list_proc, popup, tell};
use std::{cell::RefCell, collections::HashMap, sync::atomic::{AtomicBool, AtomicI32, Ordering}, time::Instant};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::{core::*, Win32::{Foundation::*, Graphics::{Dwm::*, Gdi::*}, System::{Com::*, DataExchange::COPYDATASTRUCT, LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW}, ProcessStatus::EmptyWorkingSet, SystemInformation::GetLocalTime, Registry::*, Threading::GetCurrentProcess}, UI::{Controls::{*, Dialogs::*}, HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*}}};

pub const HOME: &str = "about:blank";
/// The questions of the first start.
const WELCOME: &str = "web:welcome";
const TABS: i32 = 42;
const BAR: i32 = 46;
const SHELF: i32 = 34;
const WM_LATER: u32 = WM_APP + 1;

pub struct Place { pub url: String, pub x: i32, pub y: i32, pub storage: String }
impl Clone for Place { fn clone(&self) -> Self { Place { url: self.url.clone(), x: self.x, y: self.y, storage: self.storage.clone() } } }
pub struct Tab {
    pub id: u64, pub url: String, pub title: String, pub view: Option<View>, pub waking: bool, pub seen: Instant, pub place: Option<Place>, pub trail: store::Trail,
    pub loading: bool, pub audio: bool, pub muted: bool, pub capture: bool, pub stay: bool, pub pin: bool, /** Chosen with Ctrl, to close several at once. */ pub picked: bool, pub icon: Option<icon::Icon>, pub opener: Option<Opener>, pub tried: bool, pub retry: bool, /** The unencrypted address for which the encrypted one is being tried. */ pub up: Option<String>, /** How often that happened before a page came, as two sites can lead to each other forever. */ pub hops: u8,
    /// Opened by a site, so an empty address is its page and not our start page.
    pub site: bool, pub broken: Option<String>, /** The small player, when it shows a video instead of a page. */ pub film: Option<film::Player>, /** The video whose real page was asked for. */ pub page: Option<String>, pub away: Option<Instant>, pub plain: Option<Instant>, /** Opened again after a sleep and there. */ pub back: bool, pub dialogs: u32, pub script: String, pub finder: Option<ICoreWebView2Find>, who: Option<(String, String)>, sent: Option<(String, String, String, Instant)>, /** The frame that login was in, if not in the page itself. */ within: Option<ICoreWebView2Frame2>,
}
impl Tab {
    fn new(id: u64, url: &str, title: &str, slept: bool) -> Tab { Tab { id, url: url.into(), title: title.into(), view: None, waking: false, seen: Instant::now(), place: None, trail: store::Trail { slept, ..Default::default() }, loading: false, audio: false, muted: false, capture: false, stay: false, pin: false, picked: false, icon: None, opener: None, tried: false, retry: false, up: None, hops: 0, site: false, broken: None, film: None, page: None, away: None, plain: None, back: false, dialogs: 0, script: String::new(), finder: None, who: None, sent: None, within: None } }
    /// The start page, which needs no engine.
    pub fn home(&self) -> bool { self.url == HOME && !self.site }
}
pub struct Down { pub id: u64, pub path: String, pub url: String, pub size: i64, /** 0 running, 1 done, 2 failed, 3 cancelled, 4 paused, 5 goes on by itself soon. */ pub state: u8, op: Option<ICoreWebView2DownloadOperation>, tab: u64, tries: u32, /** Whole size, bytes a second, and what that was measured from. */ all: i64, speed: f64, was: i64, at: Instant, /** How far it was at the last cut. */ cut: i64, /** Which of the engine's objects for it this is. */ turn: u32, /** The ones before it: letting go of them early silences the new one. */ past: Vec<ICoreWebView2DownloadOperation>, /** When it was done, in Windows' own count; 0 = not known. */ end: u64 }
impl Down { /** Not over yet, so its tab must stay awake. */ pub fn open(&self) -> bool { [0, 4, 5].contains(&self.state) && self.op.is_some() } /** All here; the engine still checks it, or (`end` is 2 then) waits for a yes to a file it does not know. */ pub fn full(&self) -> bool { self.state == 0 && self.all > 0 && self.size >= self.all } /** `state` for the Downloads page, where these two look different: 7 checked, 8 waiting for a yes. */ pub fn look(&self) -> u8 { if !self.full() { self.state } else if self.end > 1 { 8 } else { 7 } } }
/// Work that must not run inside an engine callback.
pub enum Later { Close(u64), Crashed(u64), Lost, Set(u64, String), Do(Box<dyn FnOnce()>) }

#[derive(Clone, Copy, PartialEq, Debug, Default)]
enum Hit { #[default] None, Tab(usize), Shut(usize), Sound(usize), New, Back, Forward, Reload, Star, Menu, Down, Retry, Fresh, /** A bookmark under the address, and the way to those that do not fit. */ Mark(usize), More, Min, Max, Exit, Address }

pub struct App {
    /// The windows that are not at work right now; see `Win`.
    others: Vec<Win>, dpi: i32, /** Counts the windows, for their order. */ nth: u32, /** Came from a tab that was dragged out. */ torn: bool, pub cover: Option<photo::Cover>, /** Tabs of the first window, closed while others stay open: they come back with it. */ kept: Vec<(String, String, bool)>,
    pub hwnd: HWND, edit: HWND, list: HWND, /** The bookmark its page shows next, and whether to edit it. */ pub amend: (String, bool), pub tabs: Vec<Tab>, at: usize, next: u64, /** The tab chosen last, where Ctrl+Shift+click starts. */ mark: u64, /** Sites without encryption the user opened anyway, until Feather closes. */ pub loose: std::collections::HashSet<String>, /** The bookmarks under the address: page, icon and the width of the name at 96 dpi. */ shelf: Vec<(store::Page, Option<icon::Icon>, i32)>, closed: Vec<(String, String)>,
    pub env: Option<ICoreWebView2Environment>, pub starting: bool, pub extended: bool, pub adding: u32, pub held: Vec<(View, String)>, pub bubble: Option<bubble::Bubble>, getting: bool, more: bool, pub zoom: HashMap<String, f64>, pub trouble: Option<String>, pub dirty: bool, pub hidden: bool, pub typing: bool,
    hot: Hit, drag: Option<usize>, scroll: i32, later: Vec<(HWND, Later)>, full: Option<(WINDOWPLACEMENT, WINDOW_STYLE)>, starred: bool,
    font: HFONT, icons: HFONT, small: HFONT, small_icons: HFONT, /** Name and details in the list of downloads. */ row: HFONT, note: HFONT, box_brush: HBRUSH, pub look: Look, hints: Vec<(String, String)>, roll: i32, pick: Option<usize>, past: Vec<(store::Page, u32)>, trimmed: bool,
    pub private: bool, pub prefs: settings::Prefs, pub key: String, pub sent: Option<(String, Instant)>, high: i32, big: HFONT, mid: HFONT, glass: HFONT, head: HFONT,
    pub menu: Option<panel::Menu>, pub cards: Vec<panel::Card>, pub offer: Option<panel::Offer>, pub tip: String, pub tipper: HWND, pub said: Option<Instant>, pub sites: HashMap<String, Option<icon::Icon>>, pub downs: Vec<Down>, /** Pages of closed tabs, unseen: a download ends with the page it came from, and nobody is told. */ pub loads: Vec<(u64, View)>, skip: bool,
    finding: bool, term: String, pub found: (i32, i32), proven: Option<Instant>, wish: Option<Box<dyn FnOnce()>>, clip: Option<(Instant, u32)>, soon: Vec<(Instant, HWND, Box<dyn FnOnce()>)>, paper: Option<(i32, i32, Vec<u8>)>, sizing: bool, veil: Option<Veil>, shut: bool, again: Option<Again>, fresh: Option<String>,
}
impl App { pub fn current(&self) -> &Tab { &self.tabs[self.at] } /** The start page is showing. */ pub fn home(&self) -> bool { self.current().home() } fn broken(&self) -> bool { self.current().broken.is_some() }
    /// The tabs of every window.
    pub fn all(&self) -> impl Iterator<Item = &Tab> { self.tabs.iter().chain(self.others.iter().flat_map(|w| &w.tabs)) }
    pub fn all_mut(&mut self) -> impl Iterator<Item = &mut Tab> { self.tabs.iter_mut().chain(self.others.iter_mut().flat_map(|w| &mut w.tabs)) } }

/// What each window has for itself. The one at work has it in `App`, so the rest of the code knows only one window.
macro_rules! each_window { ($($f:ident: $t:ty),* $(,)?) => {
    #[derive(Default)] struct Win { $($f: $t),* }
    fn swap(a: &mut App, w: &mut Win) { $(std::mem::swap(&mut a.$f, &mut w.$f);)* DPI.store(a.dpi, Ordering::Relaxed); }
} }
each_window! { hwnd: HWND, edit: HWND, list: HWND, tabs: Vec<Tab>, at: usize, dpi: i32, nth: u32, torn: bool, cover: Option<photo::Cover>, bubble: Option<bubble::Bubble>, hidden: bool, typing: bool, hot: Hit, drag: Option<usize>, scroll: i32, full: Option<(WINDOWPLACEMENT, WINDOW_STYLE)>, starred: bool,
    font: HFONT, icons: HFONT, small: HFONT, small_icons: HFONT, row: HFONT, note: HFONT, big: HFONT, mid: HFONT, glass: HFONT, head: HFONT, hints: Vec<(String, String)>, roll: i32, pick: Option<usize>, past: Vec<(store::Page, u32)>, trimmed: bool, high: i32,
    menu: Option<panel::Menu>, cards: Vec<panel::Card>, offer: Option<panel::Offer>, tip: String, tipper: HWND, said: Option<Instant>, sites: HashMap<String, Option<icon::Icon>>, skip: bool, finding: bool, term: String, found: (i32, i32), paper: Option<(i32, i32, Vec<u8>)>, sizing: bool, veil: Option<Veil>, shut: bool }
fn activate(h: HWND) -> bool { app(|a| { if a.hwnd == h { return true; } let Some(i) = a.others.iter().position(|w| w.hwnd == h) else { return false }; let mut w = a.others.swap_remove(i); swap(a, &mut w); a.others.push(w); true }) }
/// While this lives, its window is the one at work; then the one before it is again.
pub struct At(HWND);
impl Drop for At { fn drop(&mut self) { activate(self.0); } }
/// Goes to the window `h` is or belongs to. None: it is not one of ours, or not ready yet.
pub fn enter(h: HWND) -> Option<At> {
    let was = APP.with(|a| a.try_borrow().ok().and_then(|a| a.as_ref().map(|a| a.hwnd)))?; if was == h { return Some(At(was)); }
    activate(unsafe { GetAncestor(h, GA_ROOTOWNER) }).then_some(At(was))
}
/// Goes to the window that has this tab.
pub fn of_tab(id: u64) -> Option<At> { enter(app(|a| if a.tabs.iter().any(|t| t.id == id) { Some(a.hwnd) } else { a.others.iter().find(|w| w.tabs.iter().any(|t| t.id == id)).map(|w| w.hwnd) })?) }
/// Brings the tab and its window to the front.
fn in_front(id: u64) { later(Later::Do(Box::new(move || { let _w = of_tab(id); let Some((h, i)) = app(|a| a.tabs.iter().position(|t| t.id == id).map(|i| (a.hwnd, i))) else { return }; select(i); unsafe { if IsIconic(h).as_bool() { let _ = ShowWindow(h, SW_RESTORE); } let _ = SetForegroundWindow(h); } }))); }
fn each(f: impl Fn()) { for h in app(|a| [a.hwnd].into_iter().chain(a.others.iter().map(|w| w.hwnd)).collect::<Vec<_>>()) { let _w = enter(h); f(); } }

#[derive(Clone, Copy)]
pub struct Look { pub back: COLORREF, pub front: COLORREF, pub field: COLORREF, pub ink: COLORREF, pub soft: COLORREF, pub hot: COLORREF, pub mark: COLORREF }
impl Look { pub fn dark(&self) -> bool { self.ink.0 & 255 > self.back.0 & 255 } }
pub const fn rgb(c: u32) -> COLORREF { COLORREF((c & 0xff) << 16 | c & 0xff00 | c >> 16) }

thread_local! { static APP: RefCell<Option<App>> = const { RefCell::new(None) }; }
static DPI: AtomicI32 = AtomicI32::new(96);
/// The one way to the state. Nothing that can send a window message or call the engine belongs inside `f`.
pub fn app<R>(f: impl FnOnce(&mut App) -> R) -> R { APP.with(|a| f(a.borrow_mut().as_mut().expect("started"))) }
pub fn px(v: i32) -> i32 { v * DPI.load(Ordering::Relaxed) / 96 }
fn wide(s: &str) -> Vec<u16> { s.encode_utf16().collect() }
pub fn redraw() { let h = app(|a| a.hwnd); let mut r = RECT::default(); unsafe { let _ = GetClientRect(h, &mut r); r.bottom = px(TABS + BAR + SHELF); let _ = InvalidateRect(Some(h), if app(|a| a.current().view.is_some() && !a.home() && !a.broken()) { Some(&r) } else { None }, false); } }
pub fn later(l: Later) { let h = app(|a| { a.later.push((a.hwnd, l)); a.hwnd }); unsafe { let _ = PostMessageW(Some(h), WM_LATER, WPARAM(0), LPARAM(0)); } }

// ---- tabs ----
pub fn new_tab(url: &str, after: Option<u64>, show: bool, opener: Option<Opener>) -> u64 {
    let (id, i) = app(|a| {
        a.next += 1; let id = a.next;
        let i = after.and_then(|p| a.tabs.iter().position(|t| t.id == p)).map_or(a.tabs.len(), |i| i + 1).max(pins(a));
        a.tabs.insert(i, Tab { site: opener.is_some(), opener, ..Tab::new(id, url, "", false) });
        if i <= a.at && a.tabs.len() > 1 { a.at += 1; } a.dirty = true; (id, i)
    });
    if show { select(i); } else { engine::wake(id); redraw(); }
    id
}
/// The page shown before; it covers the one of tab `to` until that has painted, so nothing blinks.
struct Veil { view: View, to: u64, close: bool, shot: std::rc::Rc<std::cell::Cell<bool>> }
/// While its picture is still being taken the page keeps one row of the window; unseen pages cannot be pictured.
fn lift(v: Veil) {
    if v.close { shut(&v.view); engine::quit_if_unused(); return; }
    if app(|a| a.current().view.as_ref().is_some_and(|n| n.ctl == v.view.ctl)) { return; }
    if v.shot.get() { let mut r = RECT::default(); unsafe { let _ = GetClientRect(app(|a| a.hwnd), &mut r); let _ = v.view.ctl.SetBounds(RECT { left: 0, top: r.bottom - 1, right: r.right, bottom: r.bottom * 2 - 1 - app(|a| head(a)) }); } } else { show(&v.view, false); }
}
pub fn unveil(id: u64) { let _w = of_tab(id); if let Some(v) = app(|a| a.veil.take_if(|v| v.to == id)) { lift(v); } }
fn select(i: usize) { select_from(i, None) }
fn select_from(i: usize, closed: Option<View>) {
    hide_list(); photo::hide(None); if let Some(v) = app(|a| a.veil.take()) { lift(v); }
    let Some((old, from, id)) = app(|a| { if i >= a.tabs.len() { return None; } let from = a.tabs.get(a.at).map(|t| t.url.clone()).unwrap_or_default(); let old = a.tabs.get_mut(a.at).and_then(|t| { t.seen = Instant::now(); t.view.clone() }); a.at = i; for t in &mut a.tabs { t.picked = false; } a.mark = a.tabs[i].id; a.tabs[i].seen = Instant::now(); a.dirty = true; a.typing = false; Some((old, from, a.tabs[i].id)) }) else { return }; let close = closed.is_some(); let old = closed.or(old);
    let ready = engine::view(id); let empty = app(|a| a.home() || a.hidden); // an empty tab needs no engine
    film::put(); if !empty { cover(id); }
    if let Some(v) = old.filter(|v| close || ready.as_ref().is_none_or(|n| n.ctl != v.ctl)) {
        let shot = std::rc::Rc::new(std::cell::Cell::new(!close && !from.is_empty())); let v = Veil { view: v, to: id, close, shot: shot.clone() };
        if shot.get() { let w = v.view.clone(); photo::take(&v.view, &from, move || {
            shot.set(false); if app(|a| a.home() && a.current().id == id) { photo::hide(Some(id)); unveil(id); }
            if app(|a| a.current().view.as_ref().is_none_or(|n| n.ctl != w.ctl) && a.veil.as_ref().is_none_or(|x| x.view.ctl != w.ctl)) { show(&w, false); }
        }); }
        if empty { layout(); let over = v.shot.get() && app(|a| !a.hidden && a.full.is_none()) && front().is_some_and(|b| photo::lay(id, b)); redraw(); unsafe { let _ = UpdateWindow(app(|a| a.hwnd)); }
            if over { unsafe { let _ = SetWindowPos(app(|a| a.edit), Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); } app(|a| a.veil = Some(v)); } else { show(&v.view, false); lift(v); } }
        else { if close { unsafe { let _ = v.view.web.cast::<ICoreWebView2_8>().and_then(|w| w.SetIsMuted(true)); } } app(|a| a.veil = Some(v)); later_in(if ready.is_some() { 90 } else { 1500 }, move || unveil(id)); }
    }
    if let Some(v) = &ready { engine::painted(v); }
    if let Some(v) = ready { show(&v, true); layout(); if !empty { unsafe { let _ = v.ctl.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC); } } } else { layout(); if !empty { film::focus(); engine::wake(id); } }
    app(|a| a.typing = false); address(); redraw(); if app(|a| a.home() && a.full.is_none()) { focus_address(); }
}
fn show(v: &View, on: bool) { unsafe {
    let _ = v.ctl.SetIsVisible(on);
    if let Ok(w) = v.web.cast::<ICoreWebView2_19>() { let _ = w.SetMemoryUsageTargetLevel(if on { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL } else { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW }); }
} }
/// A tab that was put away shows its picture until its page is there again.
fn cover(id: u64) {
    let Some(url) = app(|a| a.tabs.iter().find(|t| t.id == id && t.trail.slept && !t.back && t.broken.is_none() && t.film.is_none()).map(|t| t.url.clone())) else { return };
    if photo::show(id, &url) { later_in(6000, move || photo::hide(Some(id))); }
}
/// The page has come far enough to take over from its picture.
pub fn uncover(id: u64, wait: u32) { let _w = of_tab(id); if photo::covers(id) { later_in(wait, move || photo::hide(Some(id))); } }
/// Pictures the page before the window goes away, so it is there at once when it comes back.
fn pictured(then: impl FnOnce() + 'static) { match app(|a| { let t = a.current(); t.view.clone().filter(|_| !a.hidden && !t.home() && t.broken.is_none()).map(|v| (v, t.url.clone())) }) { Some((v, url)) => photo::take(&v, &url, then), None => then() } }
/// Ends the page of a closed tab, or only hides it while it still downloads.
fn shut(v: &View) { if app(|a| a.loads.iter().any(|h| h.1.ctl == v.ctl)) { show(v, false); } else { unsafe { let _ = v.ctl.Close(); } } }
/// Ends the hidden pages whose downloads are over.
fn free_loads() { let over = app(|a| { let busy: Vec<u64> = a.downs.iter().filter(|d| d.open()).map(|d| d.tab).collect(); a.loads.extract_if(.., |h| !busy.contains(&h.0)).collect::<Vec<_>>() }); if over.is_empty() { return; } for (_, v) in &over { unsafe { let _ = v.ctl.Close(); } } engine::quit_if_unused(); }
/// Ctrl+click adds a tab or takes it out again; with Shift everything from the last chosen one up to here. Pinned tabs are left out, as Ctrl+W does not close them.
fn mark_tab(i: usize, upto: bool) {
    app(|a| { let at = a.at; let from = a.tabs.iter().position(|t| t.id == a.mark).unwrap_or(at); let r = if upto { from.min(i)..=from.max(i) } else { i..=i };
        for k in r { let t = &mut a.tabs[k]; t.picked = !t.pin && k != at && (upto || !t.picked); } a.mark = a.tabs[i].id; }); redraw();
}
/// What Ctrl+W closes: the chosen tabs, then the one in front, so that none of them comes to the front in between.
fn doomed(a: &App) -> Vec<u64> { a.tabs.iter().filter(|t| t.picked).chain(Some(a.current()).filter(|t| !t.pin)).map(|t| t.id).collect() }
fn close(i: usize) {
    let Some((t, last, was)) = app(|a| { if i >= a.tabs.len() { return None; } let was = a.at == i; let last = a.tabs.len() == 1; if last { return Some((None, true, was)); }
        let t = a.tabs.remove(i); if t.url != HOME && t.url != WELCOME { a.closed.push((t.url.clone(), t.title.clone())); if a.closed.len() > 30 { a.closed.remove(0); } } if a.at > i || a.at >= a.tabs.len() { a.at -= 1; } a.dirty = true; Some((Some(t), false, was)) }) else { return };
    if last { unsafe { let _ = PostMessageW(Some(app(|a| a.hwnd)), WM_CLOSE, WPARAM(0), LPARAM(0)); } return; }
    if let Some((id, v)) = t.as_ref().and_then(|t| Some((t.id, t.view.clone()?))) { app(|a| if a.downs.iter().any(|d| d.open() && d.tab == id) { a.loads.push((id, v)); }); }
    let gone = t.and_then(|t| t.view); if was { fullscreen(false); let at = app(|a| a.at); select_from(at, gone); } else if let Some(v) = gone { shut(&v); }
    engine::quit_if_unused(); photo::tidy(false); redraw();
}
fn reopen() { if let Some((u, _)) = app(|a| a.closed.pop()) { new_tab(&u, None, true, None); } }
fn go(url: &str) { let id = app(|a| { a.typing = false; a.current().id }); hide_list(); engine::go(id, url); address(); if let Some(v) = engine::view(id) { unsafe { let _ = v.ctl.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC); } } redraw(); }
fn reload(hard: bool) {
    let (id, busy, url) = app(|a| (a.current().id, a.current().loading, a.current().url.clone()));
    film::end(id); let Some(v) = engine::view(id) else { return engine::wake(id) };
    unsafe { let _ = if url.starts_with("web:") { engine::go(id, &url); Ok(()) } else if busy && !hard { v.web.Stop() } else { v.web.Reload() }; }
}

// ---- layout and painting ----
pub fn layout() {
    paper(); film::put();
    let (h, edit, view, full, home) = app(|a| (a.hwnd, a.edit, a.current().view.clone(), a.full.is_some(), a.home()));
    let mut r = RECT::default(); unsafe { let _ = GetClientRect(h, &mut r); }
    let top = if full { 0 } else { app(|a| head(a)) };
    if let Some(v) = view { unsafe { let _ = v.ctl.SetBounds(RECT { left: 0, top, right: r.right, bottom: r.bottom.max(top) }); let _ = v.ctl.SetIsVisible(!home && !app(|a| a.hidden || a.broken())); } }
    let (b, line, font) = app(|a| { a.high = r.bottom; (field(a, r.right), px(a.prefs.size + if home { 11 } else { 7 }), if home { a.mid } else { a.font }) }); let (left, right) = if home { (px(56), px(24)) } else { (px(if app(|a| warned(a)) { 98 } else { 18 }), px(if app(|a| a.finding) { 118 } else { 42 })) };
    unsafe { if SendMessageW(edit, WM_GETFONT, None, None).0 != font.0 as isize { SendMessageW(edit, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1))); }
        let _ = SetWindowPos(edit, None, b.left + left, (b.top + b.bottom - line) / 2, (b.right - b.left - left - right).max(0), line, SWP_NOZORDER | SWP_NOACTIVATE); let _ = ShowWindow(edit, if full { SW_HIDE } else { SW_SHOWNA }); }
}
/// The user's picture for the start page, kept only while that page shows.
fn paper() {
    let mut r = RECT::default(); unsafe { let _ = GetClientRect(app(|a| a.hwnd), &mut r); } let (w, h) = (r.right, r.bottom - px(TABS + BAR));
    let Some(file) = app(|a| { if !a.home() || a.private || a.hidden || a.prefs.picture.is_empty() { a.paper = None; return None; } (w > 0 && h > 0 && a.paper.as_ref().is_none_or(|p| !a.sizing && (p.0, p.1) != (w, h))).then(|| a.prefs.picture.clone()) }) else { return };
    let mut bits = icon::picture(&store::home().join(file), w, h).unwrap_or_default(); for b in &mut bits { *b = (*b as u32 * 175 >> 8) as u8; } // darker, so the greeting reads well
    app(|a| a.paper = Some((w, h, bits)));
}
/// Where the address is typed: in the bar, or in the middle of the start page.
fn field(a: &App, w: i32) -> RECT {
    if !a.home() { return place(Hit::Address, w); }
    let half = px(320).min(w / 2 - px(24)).max(px(80)); let y = (px(TABS + BAR) + (a.high - px(TABS + BAR)) * 42 / 100).max(px(TABS + BAR + 70)); RECT { left: w / 2 - half, top: y - px(27), right: w / 2 + half, bottom: y + px(27) }
}
/// Whether the downloads button shows: once something was downloaded in this session.
/// Counts how often the list under the address box was filled.
pub static LISTED: AtomicI32 = AtomicI32::new(0);
static DOWN: AtomicBool = AtomicBool::new(false);
fn edge(w: i32) -> i32 { (w - px(if DOWN.load(Ordering::Relaxed) { 92 } else { 52 })).max(px(140)) }
/// The news of an update, on the start page under the tabs. In a low window it moves up, clear of the greeting.
fn fresh_box(a: &App, w: i32) -> RECT { let half = px(130).min(w / 2 - px(50)); let top = px(if shelf(a, w).is_empty() { 70 } else { TABS + BAR + SHELF + 8 }).min(field(a, w).top - px(88) - px(36)).max(px(TABS + 2)); RECT { left: w / 2 - half, top, right: w / 2 + half, bottom: top + px(36) } }
fn retry_box(a: &App, w: i32) -> RECT { let y = px(TABS + BAR) + (a.high - px(TABS + BAR)) * 42 / 100 + px(50); RECT { left: w / 2 - px(62), top: y, right: w / 2 + px(62), bottom: y + px(40) } }
/// Pinned tabs come first, small and always in sight; the others share the room behind them.
fn pins(a: &App) -> usize { a.tabs.iter().take_while(|t| t.pin).count() }
const PINNED: i32 = 44;
fn pinned_width(a: &App) -> i32 { px(PINNED) * pins(a) as i32 }
fn tab_width(a: &App, w: i32) -> i32 { ((w - px(46 * 3 + 40 + 60) - pinned_width(a)) / (a.tabs.len() - pins(a)).max(1) as i32).clamp(px(44), px(220)) }
fn place(hit: Hit, w: i32) -> RECT {
    let at = |x: i32, y: i32, ww: i32, h: i32| RECT { left: x, top: y, right: x + ww, bottom: y + h };
    let bar = |x: i32| at(x, px(TABS + 5), px(36), px(36));
    match hit {
        Hit::Exit => at(w - px(46), 0, px(46), px(TABS - 8)), Hit::Max => at(w - px(92), 0, px(46), px(TABS - 8)), Hit::Min => at(w - px(138), 0, px(46), px(TABS - 8)),
        Hit::Back => bar(px(8)), Hit::Forward => bar(px(46)), Hit::Reload => bar(px(84)), Hit::Menu => bar(w - px(44)), Hit::Down => bar(w - px(84)), Hit::Star => at(edge(w) - px(37), px(TABS + 7), px(32), px(32)),
        Hit::Address => RECT { left: px(128), top: px(TABS + 5), right: edge(w), bottom: px(TABS + 41) }, _ => RECT::default(),
    }
}
fn tab_box(a: &App, i: usize, w: i32) -> RECT { let n = pins(a); let (t, x) = if i < n { (px(PINNED), px(8) + px(PINNED) * i as i32) } else { let t = tab_width(a, w); (t, px(8) + pinned_width(a) + t * (i - n) as i32 - a.scroll) }; RECT { left: x, top: px(6), right: x + t - px(4), bottom: px(TABS - 2) } }
fn new_box(a: &App, w: i32) -> RECT { let x = (tab_box(a, a.tabs.len(), w).left).min(w - px(46 * 3 + 40)).max(px(6)); RECT { left: x, top: px(7), right: x + px(34), bottom: px(TABS - 3) } }
fn inside(r: &RECT, x: i32, y: i32) -> bool { x >= r.left && x < r.right && y >= r.top && y < r.bottom }
/// Whether the address says that this page came without encryption.
fn warned(a: &App) -> bool { !a.home() && !a.finding && store::exposed(&a.current().url) }
/// Where a page begins: under the tabs, the address and, if the user wants them always, the bookmarks.
pub fn head(a: &App) -> i32 { px(TABS + BAR) + if a.prefs.marks == 2 && !a.shelf.is_empty() { px(SHELF) } else { 0 } }
/// The places of the bookmarks that fit. When some do not, the last place is for the button to all of them.
fn shelf(a: &App, w: i32) -> Vec<RECT> {
    let mut v = vec![]; if a.prefs.marks == 0 || a.prefs.marks == 1 && !a.home() { return v; } let (mut x, top) = (px(8), px(TABS + BAR) + px(2));
    for (i, s) in a.shelf.iter().enumerate() { let t = px(if s.0.title.is_empty() { 34 } else { (s.2 + 40).min(180) }); if x + t > w - px(if i + 1 == a.shelf.len() { 8 } else { 44 }) { v.push(RECT { left: x, top, right: x + px(32), bottom: top + px(28) }); break; } v.push(RECT { left: x, top, right: x + t, bottom: top + px(28) }); x += t + px(2); } v
}
/// Reads the bookmarks for the row under the address; needed after every change of them.
fn shelve() {
    let new = if app(|a| a.prefs.marks) == 0 { vec![] } else { let (font, dpi) = app(|a| (a.font, a.dpi)); let (db, own) = (import::Icons::open(), store::own_icons());
        // A folder stands where its first bookmark is. It has no address.
        let (kept, mut had) = (store::folders(), std::collections::HashSet::new());
        store::bookmarks().into_iter().filter_map(|p| match kept.get(&p.url) { Some(f) => had.insert(f.clone()).then(|| store::Page { url: String::new(), title: f.clone() }), None => Some(p) }).take(60).map(|p| { let i = own.get(&p.url).cloned().or_else(|| if p.url.is_empty() { None } else { db.of(&panel::host(&p.url)) }).and_then(|i| import::picture(&i)); let n = panel::width(mark_name(&p), font) * 96 / dpi.max(1) + 2; (p, i, n) }).collect() };
    app(|a| a.shelf = new);
}
/// Whether a place holds a bookmark and not the button to the others.
fn named(r: &RECT) -> bool { r.right - r.left > px(32) }
fn mark_name(p: &store::Page) -> &str { if p.title.is_empty() { &p.url } else { &p.title } }
fn shelved() { shelve(); each(|| { layout(); redraw(); }); }
fn hit(a: &App, x: i32, y: i32, w: i32) -> Hit {
    for h in [Hit::Exit, Hit::Max, Hit::Min, Hit::Back, Hit::Forward, Hit::Reload, Hit::Star, Hit::Down, Hit::Menu] { if inside(&place(h, w), x, y) && !(h == Hit::Star && (a.home() || a.finding)) && !(h == Hit::Down && !DOWN.load(Ordering::Relaxed)) { return h; } }
    if a.broken() && inside(&retry_box(a, w), x, y) { return Hit::Retry; }
    if a.home() && a.fresh.is_some() && inside(&fresh_box(a, w), x, y) { return Hit::Fresh; }
    if inside(&field(a, w), x, y) { return Hit::Address; }
    if let Some((i, r)) = shelf(a, w).iter().enumerate().find(|r| inside(r.1, x, y)) { return if named(r) { Hit::Mark(i) } else { Hit::More }; }
    if inside(&new_box(a, w), x, y) { return Hit::New; }
    if x >= new_box(a, w).left { return Hit::None; }
    for i in 0..a.tabs.len() { let r = tab_box(a, i, w); if inside(&r, x, y) {
        if a.tabs[i].pin { return Hit::Tab(i); }
        let wide = r.right - r.left > px(80);
        return if x >= r.right - px(28) && (wide || i == a.at) { Hit::Shut(i) } else if a.tabs[i].audio | a.tabs[i].muted && wide && x >= r.right - px(50) { Hit::Sound(i) } else { Hit::Tab(i) };
    } }
    Hit::None
}
fn keep_in_sight(a: &mut App, w: i32) {
    let (n, t, room) = (pins(a), tab_width(a, w), w - px(46 * 3 + 40 + 60) - pinned_width(a)); let all = t * (a.tabs.len() - n) as i32; if a.at < n { a.scroll = a.scroll.min((all - room).max(0)); return; } let x = t * (a.at - n) as i32;
    a.scroll = a.scroll.clamp((x + t - room).max(0), x).min((all - room).max(0)).max(0);
}
fn fill(d: HDC, r: &RECT, c: COLORREF) { unsafe { SetBkColor(d, c); let _ = ExtTextOutW(d, 0, 0, ETO_OPAQUE, Some(r), None, 0, None); } }
fn text(d: HDC, r: RECT, s: &str, c: COLORREF, f: HFONT, how: DRAW_TEXT_FORMAT) { let mut r = r; let mut s = wide(s); if s.is_empty() { return; } unsafe { SelectObject(d, f.into()); SetTextColor(d, c); SetBkMode(d, TRANSPARENT); DrawTextW(d, &mut s, &mut r, how | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS); } }
fn shown_title(t: &Tab) -> &str { if t.home() { "New tab" } else if t.url == HOME && t.title.is_empty() { "Loading…" } else if t.title.is_empty() { t.url.split("://").last().unwrap_or("") } else { &t.title } }

/// A picture in memory that also knows how to draw smooth round corners, which GDI does not.
struct Canvas { dc: HDC, bmp: HBITMAP, old: HGDIOBJ, bits: *mut u32, w: i32, h: i32 }
impl Canvas {
    fn new(to: HDC, w: i32, h: i32) -> Option<Canvas> { unsafe {
        let i = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut bits = std::ptr::null_mut(); let bmp = CreateDIBSection(Some(to), &i, DIB_RGB_COLORS, &mut bits, None, 0).ok()?; let dc = CreateCompatibleDC(Some(to)); let old = SelectObject(dc, bmp.into()); Some(Canvas { dc, bmp, old, bits: bits as _, w, h })
    } }
    /// A picture as big as `r`, with round corners.
    fn picture(&self, r: &RECT, radius: i32, from: &[u32]) { let _ = unsafe { GdiFlush() }; let (w, h) = (r.right - r.left, r.bottom - r.top); if from.len() != (w * h) as usize { return; } let rad = radius.min(w / 2).min(h / 2).max(0) as f32;
        for y in r.top.max(0)..r.bottom.min(self.h) { for x in r.left.max(0)..r.right.min(self.w) { let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5); let dx = fx - fx.clamp(r.left as f32 + rad, r.right as f32 - rad); let dy = fy - fy.clamp(r.top as f32 + rad, r.bottom as f32 - rad); let cover = if dx == 0.0 || dy == 0.0 { 256 } else { ((rad - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0) * 256.0) as u32 };
            let (p, c) = (unsafe { &mut *self.bits.add((y * self.w + x) as usize) }, from[((y - r.top) * w + x - r.left) as usize]); let mix = |i: u32| ((*p >> (8 * i) & 255) * (256 - cover) + (c >> (8 * i) & 255) * cover) >> 8; *p = mix(0) | mix(1) << 8 | mix(2) << 16; } } }
    fn round(&self, r: &RECT, radius: i32, c: COLORREF) {
        let _ = unsafe { GdiFlush() }; let ink = [c.0 >> 16 & 255, c.0 >> 8 & 255, c.0 & 255]; let rad = radius.min((r.right - r.left) / 2).min((r.bottom - r.top) / 2).max(0) as f32; // blue, green, red
        for y in r.top.max(0)..r.bottom.min(self.h) { for x in r.left.max(0)..r.right.min(self.w) {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5); let dx = fx - fx.clamp(r.left as f32 + rad, r.right as f32 - rad); let dy = fy - fy.clamp(r.top as f32 + rad, r.bottom as f32 - rad);
            let cover = if dx == 0.0 || dy == 0.0 { 256 } else { ((rad - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0) * 256.0) as u32 };
            // Inside the picture: both loops are cut to its size.
            let p = unsafe { &mut *self.bits.add((y * self.w + x) as usize) }; let mix = |i: usize| ((*p >> (8 * i) & 255) * (256 - cover) + ink[i] * cover) >> 8; *p = mix(0) | mix(1) << 8 | mix(2) << 16;
        } }
    }
}
impl Drop for Canvas { fn drop(&mut self) { unsafe { SelectObject(self.dc, self.old); let _ = DeleteObject(self.bmp.into()); let _ = DeleteDC(self.dc); } } }
fn grow(r: &RECT, by: i32) -> RECT { RECT { left: r.left - by, top: r.top - by, right: r.right + by, bottom: r.bottom + by } }

/// For the start page and the first start, by the hour on this PC's clock.
fn greeting(hour: u16) -> &'static str { match hour { 5..=11 => "Good morning", 12..=17 => "Good afternoon", _ => "Good evening" } }
pub fn hello() -> &'static str { greeting(unsafe { GetLocalTime() }.wHour) }
#[cfg(test)]
mod tests { #[test] fn waits() { assert_eq!([1, 2, 6, 7, 900].map(super::wait), [2, 5, 60, 60, 60]); }
    #[test] fn greets() { for h in 0..24 { assert_eq!(super::greeting(h), if h < 5 || h > 17 { "Good evening" } else if h < 12 { "Good morning" } else { "Good afternoon" }, "{h}"); } } }
fn paint(h: HWND) { unsafe { let mut p = PAINTSTRUCT::default(); draw(h, BeginPaint(h, &mut p)); let _ = EndPaint(h, &p); } }
/// The start page as a picture, to lay over the old page while that one is still being pictured.
fn front() -> Option<HBITMAP> { unsafe {
    let h = app(|a| a.hwnd); let mut r = RECT::default(); GetClientRect(h, &mut r).ok()?; let top = app(|a| head(a)); let d = GetDC(Some(h)); let c = Canvas::new(d, r.right, r.bottom - top); ReleaseDC(Some(h), d); let c = c?;
    let _ = SetViewportOrgEx(c.dc, 0, -top, None); draw(h, c.dc); SelectObject(c.dc, c.old); let _ = DeleteDC(c.dc); let b = c.bmp; std::mem::forget(c); Some(b)
} }
fn draw(h: HWND, to: HDC) { unsafe {
    let mut r = RECT::default(); let _ = GetClientRect(h, &mut r); let w = r.right; let top = app(|a| head(a));
    app(|a| {
        let k = a.look; let empty = a.home() || a.current().view.is_none() || a.broken();
        let high = if (a.home() || a.broken()) && a.full.is_none() { r.bottom } else { top };
        if a.full.is_none() && w > 0 && high > 0 { if let Some(cv) = Canvas::new(to, w, high) {
            keep_in_sight(a, w); let d = cv.dc; fill(d, &RECT { left: 0, top: 0, right: w, bottom: high }, k.back);
            if let Some((pw, ph, bits)) = a.paper.as_ref().filter(|p| a.home() && !p.2.is_empty()) { let i = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: *pw, biHeight: -*ph, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() }; StretchDIBits(d, 0, top, w, high - top, 0, 0, *pw, *ph, Some(bits.as_ptr() as _), &i, DIB_RGB_COLORS, SRCCOPY); }
            let n = pins(a); for i in (n..a.tabs.len()).chain(0..n) { // pinned ones last: the others scroll away under them
                if i == 0 && n > 0 { fill(d, &RECT { left: 0, top: 0, right: px(6) + pinned_width(a), bottom: px(TABS) }, k.back); }
                let r = tab_box(a, i, w); if r.right < 0 || r.left > w - px(150) { continue; }
                let t = &a.tabs[i]; let on = i == a.at; let awake = t.view.is_some() || t.waking || t.home(); let over = matches!(a.hot, Hit::Tab(n) | Hit::Shut(n) | Hit::Sound(n) if n == i);
                if on || over || t.picked { cv.round(&r, px(10), if on { k.front } else { k.hot }); }
                if t.picked || on && a.tabs.iter().any(|t| t.picked) && !t.pin { fill(d, &RECT { left: r.left + px(10), top: r.bottom - px(2), right: r.right - px(10), bottom: r.bottom }, k.mark); }
                let wide = r.right - r.left > px(80); let ix = r.left + px(11); let iy = (r.top + r.bottom - px(16)) / 2;
                if on && !wide && !t.pin {} // no room: only its cross
                else if t.loading { text(d, RECT { left: ix, top: r.top, right: ix + px(18), bottom: r.bottom }, "\u{E895}", k.mark, a.icons, DT_LEFT); }
                else if let Some(i) = &t.icon { icon::draw(d, i, ix, iy); }
                else { let c = shown_title(t).chars().find(|c| c.is_alphanumeric()).unwrap_or('•').to_uppercase().to_string(); let q = RECT { left: ix, top: iy, right: ix + px(16), bottom: iy + px(16) }; cv.round(&q, px(5), if on { k.back } else { k.hot }); text(d, q, &c, k.soft, a.small, DT_CENTER); }
                let mut right = r.right - px(8);
                if !t.pin && (wide || on) { let x = RECT { left: r.right - px(30), top: r.top, right: r.right - px(6), bottom: r.bottom }; if a.hot == Hit::Shut(i) { cv.round(&RECT { top: (r.top + r.bottom) / 2 - px(12), bottom: (r.top + r.bottom) / 2 + px(12), ..x }, px(8), if on { k.hot } else { k.back }); } text(d, x, "\u{E8BB}", if a.hot == Hit::Shut(i) { k.ink } else { k.soft }, a.small_icons, DT_CENTER); right = x.left; }
                if wide && (t.audio || t.muted) { let x = RECT { left: right - px(22), top: r.top, right, bottom: r.bottom }; text(d, x, if t.muted { "\u{E74F}" } else { "\u{E767}" }, k.mark, a.icons, DT_CENTER); right = x.left; }
                if wide { text(d, RECT { left: ix + px(25), top: r.top, right, bottom: r.bottom }, shown_title(t), if awake { k.ink } else { k.soft }, a.font, DT_LEFT); }
            }
            fill(d, &RECT { left: new_box(a, w).left, top: 0, right: w, bottom: px(TABS) }, k.back);
            let zoomed = IsZoomed(h).as_bool(); let c = a.current(); let fwd = c.trail.step(1).is_some(); let back = c.trail.step(-1).is_some();
            let f = field(a, w); let radius = (f.bottom - f.top) / 2; if a.typing { cv.round(&f, radius, k.mark); cv.round(&grow(&f, -px(2)), radius, k.front); } else { cv.round(&f, radius, k.front); }
            for (b, g, live) in [(Hit::New, "\u{E710}", true), (Hit::Back, "\u{E72B}", back), (Hit::Forward, "\u{E72A}", fwd), (Hit::Reload, if c.loading { "\u{E711}" } else { "\u{E72C}" }, !a.home()), (Hit::Star, if a.starred { "\u{E735}" } else { "\u{E734}" }, true), (Hit::Down, "\u{E896}", true), (Hit::Menu, "\u{E700}", true),
                (Hit::Min, "\u{E921}", true), (Hit::Max, if zoomed { "\u{E923}" } else { "\u{E922}" }, true), (Hit::Exit, "\u{E8BB}", true)] {
                if (b == Hit::Star && (a.home() || a.finding)) || (b == Hit::Down && !DOWN.load(Ordering::Relaxed)) { continue; }
                let q = if b == Hit::New { new_box(a, w) } else { place(b, w) }; let over = a.hot == b && live; let frame = matches!(b, Hit::Min | Hit::Max | Hit::Exit);
                if over { if frame { fill(d, &q, if b == Hit::Exit { rgb(0xc42b1c) } else { k.hot }); } else { cv.round(&q, px(if b == Hit::Star { 16 } else { 10 }), k.hot); } }
                text(d, q, g, if !live { k.hot } else if over && b == Hit::Exit { rgb(0xffffff) } else if (b == Hit::Star && a.starred) || (b == Hit::Down && a.downs.iter().any(|d| d.state == 0 || d.state == 5)) { k.mark } else { k.ink }, if frame { a.small_icons } else { a.icons }, DT_CENTER);
            }
            if warned(a) { text(d, RECT { left: f.left + px(18), right: f.left + px(96), ..f }, "Not secure", rgb(0xe5534b), a.small, DT_LEFT); }
            if a.finding { text(d, RECT { left: f.right - px(110), right: f.right - px(18), ..f }, &if a.term.is_empty() { String::new() } else { format!("{} / {}", a.found.0, a.found.1) }, k.soft, a.font, DT_RIGHT); }
            if let Some(why) = &c.broken { let q = retry_box(a, w); text(d, RECT { left: 0, top: q.top - px(130), right: w, bottom: q.top - px(70) }, if c.up.is_some() { "This site is not secure" } else if c.retry { "Trying again…" } else { "This page did not open" }, k.ink, a.big, DT_CENTER); text(d, RECT { left: px(20), top: q.top - px(62), right: w - px(20), bottom: q.top - px(30) }, why, k.soft, a.font, DT_CENTER); cv.round(&q, px(20), k.mark); text(d, q, if c.up.is_some() { "Open anyway" } else { "Try again" }, panel::on(k.mark), a.font, DT_CENTER); }
            for (i, q) in shelf(a, w).iter().enumerate() { let on = named(q); if a.hot == if on { Hit::Mark(i) } else { Hit::More } { cv.round(q, px(8), k.hot); } if !on { text(d, *q, "\u{E712}", k.soft, a.icons, DT_CENTER); continue; }
                let (p, icon, _) = &a.shelf[i]; let (ix, iy) = (q.left + px(8), (q.top + q.bottom - px(16)) / 2); if p.url.is_empty() { text(d, RECT { left: q.left, right: q.left + px(32), ..*q }, "\u{E8B7}", k.soft, a.icons, DT_CENTER); } else if let Some(i) = icon { icon::draw(d, i, ix, iy); } else { let c = if p.title.is_empty() { panel::host(&p.url).trim_start_matches("www.").to_string() } else { p.title.clone() }.chars().find(|c| c.is_alphanumeric()).unwrap_or('•').to_uppercase().to_string(); let b = RECT { left: ix, top: iy, right: ix + px(16), bottom: iy + px(16) }; cv.round(&b, px(5), k.front); text(d, b, &c, k.soft, a.small, DT_CENTER); }
                if !p.title.is_empty() { text(d, RECT { left: ix + px(22), right: q.right - px(6), ..*q }, &p.title, k.ink, a.font, DT_LEFT); } }
            if a.home() {
                let hello = if a.private { "Private window" } else { greeting(GetLocalTime().wHour) };
                text(d, RECT { left: 0, top: f.top - px(84), right: w, bottom: f.top - px(24) }, hello, k.ink, a.big, DT_CENTER);
                text(d, RECT { left: f.left + px(18), top: f.top, right: f.left + px(50), bottom: f.bottom }, "\u{E721}", k.soft, a.glass, DT_LEFT);
                if let Some(v) = &a.fresh { let q = fresh_box(a, w); cv.round(&q, px(18), if a.hot == Hit::Fresh { k.hot } else { k.front }); text(d, q, &format!("Feather {v} is ready!"), k.ink, a.font, DT_CENTER); }
                let note = a.trouble.as_deref().or(a.private.then_some("History, cookies and logins are forgotten when it closes.")); if let Some(n) = note { text(d, RECT { left: px(20), top: f.bottom + px(16), right: w - px(20), bottom: f.bottom + px(46) }, n, k.soft, a.font, DT_CENTER); }
            }
            let _ = BitBlt(to, 0, 0, w, high, Some(d), 0, 0, SRCCOPY);
        } }
        if empty && !(a.full.is_none() && (a.home() || a.broken())) {
            let q = RECT { top: if a.full.is_some() { 0 } else { top }, ..r }; fill(to, &q, k.back); if let Some(t) = a.trouble.as_deref() { text(to, q, t, k.ink, a.font, DT_CENTER); }
        }
    });
} }
// ---- address box ----
/// Shows the current address, unless something is being typed.
pub fn address() {
    let (edit, typing, url) = app(|a| (a.edit, a.typing, a.current().url.clone()));
    layout();
    let star = store::bookmarks().iter().any(|b| b.url == url); app(|a| a.starred = star);
    if !typing { unsafe { let _ = SetWindowTextW(edit, &HSTRING::from(if url == HOME { "" } else { &url })); } }
}
fn focus_address() { let past = store::history(); let e = app(|a| { a.typing = true; a.past = past; a.edit }); unsafe { let _ = SetFocus(Some(e)); SendMessageW(e, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1))); } }
fn typed(e: HWND) -> String { unsafe { let mut b = vec![0u16; GetWindowTextLengthW(e) as usize + 1]; let n = GetWindowTextW(e, &mut b); String::from_utf16_lossy(&b[..n as usize]) } }
fn hide_list() { let l = app(|a| { a.hints.clear(); a.sites.clear(); a.offer = None; a.pick = None; a.list }); unsafe { let _ = ShowWindow(l, SW_HIDE); } }
fn suggest() {
    let (e, h) = app(|a| (a.edit, a.hwnd)); let s = typed(e); let (n, new) = app(|a| { a.offer = None; let marks = a.prefs.hint_marks;
        a.hints = if s.is_empty() { if marks { store::bookmarks().into_iter().map(|p| (p.url, p.title)).collect() } else { vec![] } } else { store::suggest(&s, &a.past) }; a.pick = None; let mut new: Vec<String> = a.hints.iter().map(|x| panel::host(&x.0)).filter(|x| !a.sites.contains_key(x)).collect(); new.dedup(); (a.hints.len(), new) });
    if n == 0 { return hide_list(); }
    if !new.is_empty() { let db = import::Icons::open(); let got: Vec<_> = new.into_iter().map(|x| { let i = db.of(&x).and_then(|i| import::picture(&i)); (x, i) }).collect(); app(|a| a.sites.extend(got)); }
    unsafe { let mut r = RECT::default(); let _ = GetClientRect(h, &mut r); let b = app(|a| field(a, r.right)); let mut p = POINT { x: b.left, y: b.bottom + px(6) }; let _ = ClientToScreen(h, &mut p); panel::show_list(p, b.right - b.left); }
}
/// A click on the empty box of the start page lists the bookmarks.
fn marks() { if app(|a| a.home() && a.hints.is_empty() && !a.finding) && typed(app(|a| a.edit)).is_empty() { suggest(); } }
fn pick(by: isize) {
    let Some((e, l, s)) = app(|a| { let n = a.hints.len() as isize; if n == 0 { return None; } let i = (a.pick.map_or(if by > 0 { -1 } else { n }, |p| p as isize) + by).rem_euclid(n); a.pick = Some(i as usize); Some((a.edit, a.list, a.hints[i as usize].0.clone())) }) else { return };
    unsafe { let _ = SetWindowTextW(e, &HSTRING::from(s)); SendMessageW(e, EM_SETSEL, Some(WPARAM(i32::MAX as usize)), Some(LPARAM(i32::MAX as isize))); panel::reveal(l); }
}
// Windows clears only the height of the letters when it draws by itself; the tails of the hint would stay.
fn wipe(h: HWND) { unsafe { if GetWindowTextLengthW(h) < 2 { let _ = InvalidateRect(Some(h), None, true); } } }
unsafe extern "system" fn edit_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    let _w = enter(h);
    match m {
        WM_SETFOCUS => { app(|a| { a.typing = true; a.past = if a.prefs.hint_past { store::history() } else { vec![] }; if a.prefs.hint_marks { let had: std::collections::HashSet<String> = a.past.iter().map(|p| p.0.url.clone()).collect(); a.past.extend(store::bookmarks().into_iter().filter(|b| !had.contains(&b.url)).map(|b| (b, 3))); } }); let r = DefSubclassProc(h, m, w, l); wipe(h); redraw(); return r; }
        WM_KILLFOCUS => { app(|a| { a.typing = false; a.past = vec![]; }); find_stop(); hide_list(); let r = DefSubclassProc(h, m, w, l); address(); wipe(h); redraw(); return r; }
        WM_LBUTTONDOWN if GetFocus() != h => { focus_address(); marks(); return LRESULT(0); } // the first click selects everything
        WM_PAINT if GetWindowTextLengthW(h) == 0 => { // the hint; Windows' own is too faint on dark colours
            let r = DefSubclassProc(h, m, w, l); let d = GetDC(Some(h)); let mut b = RECT::default(); let _ = GetClientRect(h, &mut b); let (k, f) = app(|a| (a.look, if a.home() { a.mid } else { a.font }));
            text(d, RECT { left: px(3), ..b }, if app(|a| a.finding) { "Find on this page" } else { "Search or type an address" }, k.soft, f, DT_LEFT); ReleaseDC(Some(h), d); return r;
        }
        EM_SETSEL | WM_LBUTTONDOWN => { let r = DefSubclassProc(h, m, w, l); wipe(h); if m == WM_LBUTTONDOWN { marks(); } return r; }
        WM_MOUSEWHEEL if app(|a| !a.hints.is_empty()) => return SendMessageW(app(|a| a.list), m, Some(w), Some(l)),
        WM_CHAR if matches!(w.0, 13 | 27 | 1 | 9) => return LRESULT(0),
        WM_KEYDOWN => {
            let key = VIRTUAL_KEY(w.0 as u16);
            if app(|a| a.finding) { let id = app(|a| a.current().id); match key { VK_RETURN | VK_F3 | VK_DOWN | VK_UP => { engine::find_step(id, key == VK_UP || GetKeyState(VK_SHIFT.0 as i32) < 0); return LRESULT(0); } _ => {} } }
            match key {
                VK_RETURN => { let s = typed(h); if !s.trim().is_empty() {
                    let ctrl = GetKeyState(VK_CONTROL.0 as i32) < 0; let s = if ctrl && !s.contains(['.', ' ', '/']) { format!("www.{}.com", s.trim()) } else { s };
                    let url = store::to_url(&s); if GetKeyState(VK_MENU.0 as i32) < 0 { new_tab(&url, None, true, None); } else { go(&url); } } return LRESULT(0); }
                VK_ESCAPE => { let open = app(|a| !a.hints.is_empty()); if open { hide_list(); } else { app(|a| a.typing = false); address(); film::focus(); let id = app(|a| a.current().id); if let Some(v) = engine::view(id) { let _ = v.ctl.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC); } } return LRESULT(0); }
                VK_DOWN | VK_UP => { pick(if key == VK_DOWN { 1 } else { -1 }); return LRESULT(0); }
                VK_A if GetKeyState(VK_CONTROL.0 as i32) < 0 => { SendMessageW(h, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1))); return LRESULT(0); }
                _ => {}
            }
        }
        _ => {}
    }
    DefSubclassProc(h, m, w, l)
}
/// The address box searches the page while `finding`.
fn find_start() { if app(|a| a.home() || a.broken()) { return; } let e = app(|a| { a.finding = true; a.found = (0, 0); a.term.clone() }); focus_address(); unsafe { let b = app(|a| a.edit); let _ = SetWindowTextW(b, &HSTRING::from(&e)); SendMessageW(b, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1))); } hide_list(); layout(); redraw(); }
fn find_stop() { if app(|a| std::mem::take(&mut a.finding)) { let id = app(|a| a.current().id); engine::find(id, ""); layout(); } }

// ---- logins ----
/// What login.js reports: a field was clicked, a name was typed, a login was sent.
pub fn login_said(id: u64, site: String, frame: Option<ICoreWebView2Frame2>, w: &[String]) {
    let at = |i: usize| w.get(i).map_or("", |s| &**s);
    match at(0) {
        "ask" if app(|a| a.current().id == id && !a.typing && a.menu.is_none()) => {
            let Some(all) = vault::load() else { return }; let kind = at(1); let mut rows: Vec<(char, String, u64)> = if kind == "n" { vec![] } else { vault::of(&all, &site).into_iter().map(|l| ('l', l.user.clone(), l.id)).collect() }; rows.truncate(8);
            if kind == "n" { rows.push(('n', String::new(), 0)); } else if rows.is_empty() && kind == "u" && frame.is_none() { for l in all.iter().rev().filter(|l| l.user.contains('@') && l.user.contains('.')) { if rows.len() < 4 && !rows.iter().any(|r| r.1 == l.user) { rows.push(('e', l.user.clone(), 0)); } } }
            if rows.is_empty() { return hide_offer(id); } rows.push(('m', String::new(), 0)); let n = |i: usize| at(i).parse::<i32>().unwrap_or(0).clamp(-20_000, 20_000); // A frame does not know where it is, so it tells the way from the mouse to its field.
            let p = if frame.is_some() { let mut c = POINT::default(); unsafe { let _ = GetCursorPos(&mut c); } POINT { x: c.x + n(2), y: c.y + n(3) + px(5) } } else { in_page(POINT { x: n(2), y: n(3) + px(5) }) };
            app(|a| { a.hints.clear(); a.pick = None; a.offer = Some(panel::Offer { tab: id, site, frame, rows }); }); panel::show_list(p, n(4).clamp(px(260), px(420)));
        }
        "hide" => hide_offer(id), "user" => { app(|a| if let Some(t) = a.tabs.iter_mut().find(|t| t.id == id) { t.who = Some((site, at(1).into())) }); }
        "login" if !at(2).is_empty() => app(|a| if let Some(t) = a.tabs.iter_mut().find(|t| t.id == id) { let user = if at(1).is_empty() { t.who.as_ref().filter(|w| w.0 == site).map_or(String::new(), |w| w.1.clone()) } else { at(1).into() }; t.sent = Some((site, user, at(2).into(), Instant::now())); t.within = frame; }), _ => {}
    }
}
pub fn hide_offer(id: u64) { if app(|a| a.offer.as_ref().is_some_and(|o| o.tab == id)) { hide_list(); } }
/// A place in the page, on the screen.
pub fn in_page(p: POINT) -> POINT { let mut p = POINT { x: p.x, y: p.y + app(|a| if a.full.is_some() { 0 } else { head(a) }) }; unsafe { let _ = ClientToScreen(app(|a| a.hwnd), &mut p); } p }
fn take_offer(i: usize) {
    let Some(o) = app(|a| a.offer.take()) else { return }; hide_list(); let Some((kind, name, which)) = o.rows.get(i).cloned() else { return }; if kind == 'm' { return own("web:passwords"); }
    let (user, pass) = match kind { 'l' => match vault::load().and_then(|all| all.into_iter().find(|l| l.id == which)) { Some(l) => (l.user, l.pass), None => return }, 'n' => (String::new(), vault::invent()), _ => (name, String::new()) };
    engine::run_on(o.tab, &o.site, o.frame.as_ref(), &format!("window[Symbol.for('wl')]?.fill('{kind}',{},{})", engine::quote(&user), engine::quote(&pass)), |_| {});
}
fn tab_within(id: u64) -> Option<ICoreWebView2Frame2> { app(|a| a.tabs.iter().find(|t| t.id == id).and_then(|t| t.within.clone())) }
/// Offers to keep a login once its form is gone, which is the sign that it worked.
fn check_logins() {
    let all: Vec<_> = app(|a| { let off = a.private || !a.prefs.offer; a.tabs.iter_mut().filter_map(|t| { if off || t.sent.as_ref().is_some_and(|s| s.3.elapsed().as_secs() > 60) { t.sent = None; } t.sent.as_ref().filter(|s| s.3.elapsed().as_millis() > 1200).map(|s| (t.id, s.3)) }).collect() });
    for (id, when) in all { let Some(v) = engine::view(id) else { continue }; let done = webview2_com::ExecuteScriptCompletedHandler::create(Box::new(move |_, s| { let _w = of_tab(id); if s != "true" { if let Some(x) = app(|a| a.tabs.iter_mut().find(|t| t.id == id).and_then(|t| if t.sent.as_ref().is_some_and(|x| x.3 == when) { t.sent.take() } else { None })) { later(Later::Do(Box::new(move || offer_save(x.0, x.1, x.2)))); } } Ok(()) }));
        let ask = w!("!!window[Symbol.for('wl')]?.waiting()"); unsafe { let _ = match tab_within(id) { Some(f) => f.ExecuteScript(ask, &done), None => v.web.ExecuteScript(ask, &done) }; } }
}
fn offer_save(site: String, user: String, pass: String) {
    if store::read("never.txt").lines().any(|l| l == site) { return; } let Some(all) = vault::load() else { return }; let here = vault::of(&all, &site); if here.iter().any(|l| l.pass == pass && (l.user == user || user.is_empty())) { return; }
    let user = if user.is_empty() && here.len() == 1 { here[0].user.clone() } else { user }; let old = here.iter().any(|l| l.user == user); let who = panel::host(&site);
    let r = card(&if old { format!("New password for {who}?") } else { format!("Remember your login for {who}?") }, "Feather keeps it on this PC and offers it next time.", &[("Name or email", &user, false), ("Password", &pass, true)], if old { &["Update", "Not now"] } else { &["Save", "Not now", "Never here"] }, true);
    match r { Some((0, s)) if !s[1].is_empty() => match vault::change(|all| vault::put(all, &site, &s[0], &s[1])) { Ok(()) => panel::tip("Password saved", true), Err(e) => tell(e) }, Some((2, _)) => store::replace("never.txt", &(store::read("never.txt") + &site + "\n")), _ => {} }
}
const WM_PROVEN: u32 = WM_APP + 2;
const WM_UPDATE: u32 = WM_APP + 3;
/// Runs `f` after Windows Hello said it is the user; asks again after five minutes. Without Hello on this PC there is nothing to ask.
fn guarded(f: Box<dyn FnOnce()>) {
    if std::env::var_os("FEATHER_DATA").is_some() || app(|a| a.proven.is_some_and(|t| t.elapsed().as_secs() < 300)) { return f(); } // tests must not put Windows' prompt on the screen
    let h = app(|a| { a.wish = Some(f); a.hwnd.0 as isize });
    std::thread::spawn(move || { let ok = (|| -> Result<bool> { unsafe {
        use windows::{Security::Credentials::UI::*, Win32::System::WinRT::IUserConsentVerifierInterop}; let _ = CoInitializeEx(None, COINIT_MULTITHREADED); if UserConsentVerifier::CheckAvailabilityAsync()?.join()? != UserConsentVerifierAvailability::Available { return Ok(true); }
        let i = factory::<UserConsentVerifier, IUserConsentVerifierInterop>()?; let r: windows_future::IAsyncOperation<UserConsentVerificationResult> = i.RequestVerificationForWindowAsync(HWND(h as _), &HSTRING::from("Show your saved passwords in Feather"))?; Ok(r.join()? == UserConsentVerificationResult::Verified)
    } })().unwrap_or(false); unsafe { let _ = PostMessageW(Some(HWND(h as _)), WM_PROVEN, WPARAM(ok as usize), LPARAM(0)); } });
}
/// Copies text; a secret stays out of Windows' clipboard history and goes away after a minute.
fn copy(s: &str, secret: bool) { unsafe {
    use windows::Win32::System::{DataExchange::*, Memory::*}; if OpenClipboard(Some(app(|a| a.hwnd))).is_err() { return; } let _ = EmptyClipboard();
    let put = |kind: u32, b: &[u16]| if let Ok(m) = GlobalAlloc(GMEM_MOVEABLE, b.len() * 2) { let p = GlobalLock(m) as *mut u16; if !p.is_null() { std::ptr::copy_nonoverlapping(b.as_ptr(), p, b.len()); let _ = GlobalUnlock(m); let _ = SetClipboardData(kind, Some(HANDLE(m.0))); } };
    let mut t = wide(s); t.push(0); put(13, &t); if secret { put(RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing")), &[0, 0]); } let _ = CloseClipboard(); let n = GetClipboardSequenceNumber(); app(|a| a.clip = secret.then(|| (Instant::now(), n)));
} panel::tip(if secret { "Password copied, for one minute" } else { "Copied" }, true); }

// ---- downloads ----
fn save_downs() { if app(|a| a.private) { return; } let s = app(|a| { let n = a.downs.len().saturating_sub(300); a.downs[n..].iter().map(|d| format!("{}\t{}\t{}\t{}\t{}\t{}\n", d.id, d.state, d.size, d.path, d.url.chars().take(2000).collect::<String>(), d.end)).collect::<String>() }); store::replace("downloads.txt", &s); }
fn load_downs() -> Vec<Down> { store::read("downloads.txt").lines().filter_map(|l| { let p: Vec<&str> = l.split('\t').collect(); (p.len() >= 5).then(|| Some(Down { id: p[0].parse().ok()?, state: match p[1] { "0" | "4" | "5" => 2, s => s.parse().ok()? }, size: p[2].parse().ok()?, path: p[3].into(), url: p[4].into(), op: None, tab: 0, tries: 0, all: 0, speed: 0.0, was: 0, at: Instant::now(), cut: 0, turn: 0, past: vec![], end: p.get(5).and_then(|t| t.parse().ok()).unwrap_or(0) })).flatten() }).collect() }
pub fn down_new(op: &ICoreWebView2DownloadOperation, path: String, url: String, tab: u64) -> (u64, u32) {
    // After a cut the engine announces the same download once more, as a new object; the old one never speaks again.
    let cut = |o: &ICoreWebView2DownloadOperation| { let (mut s, mut why) = (COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED, COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NONE); unsafe { let _ = o.State(&mut s); let _ = o.InterruptReason(&mut why); } s == COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS && why != COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NONE };
    if let Some(id) = app(|a| a.downs.iter_mut().find(|d| d.tab == tab && d.url == url && d.open() && d.op.as_ref().is_some_and(cut)).map(|d| { d.past.extend(d.op.replace(op.clone())); d.state = 0; d.turn += 1; (d.id, d.turn) })) { return id; }
    let id = app(|a| { let id = a.downs.last().map_or(1, |d| d.id + 1); a.downs.push(Down { id, path: path.clone(), url: url.replace(['\t', '\n'], ""), size: 0, state: 0, op: Some(op.clone()), tab, tries: 0, all: 0, speed: 0.0, was: 0, at: Instant::now(), cut: 0, turn: 0, past: vec![], end: 0 }); id }); DOWN.store(true, Ordering::Relaxed);
    later(Later::Do(Box::new(move || { save_downs(); each(|| { layout(); redraw(); }); bubble::show(true); }))); (id, 0)
}
fn name_of(p: &str) -> &str { p.rsplit(['\\', '/']).next().unwrap_or(p) }
/// `state`: as in Down, or 6: like 5, but only a few times.
/// Where a download belongs: one that goes on keeps the name it began with.
pub fn down_path(id: u64) -> String { app(|a| a.downs.iter().find(|d| d.id == id).map(|d| d.path.clone())).unwrap_or_default() }
/// Whether the events of that turn still count: a later one took its place otherwise.
pub fn down_is(id: u64, turn: u32) -> bool { app(|a| a.downs.iter().any(|d| d.id == id && d.turn == turn && d.op.is_some())) }
pub fn down_state(id: u64, state: u8, size: i64) { later(Later::Do(Box::new(move || {
    let Some((path, state, tries)) = app(|a| a.downs.iter_mut().find(|d| d.id == id).map(|d| {
        if state != 0 { if size > d.cut { d.tries = 0; } d.cut = size; } d.size = size; // further than at the last cut: the waits start short again
        let state = match state { 5 | 6 if d.state == 3 => 3, 6 if d.tries >= 5 => 4, 5 | 6 => 5, s => s }; if !(d.state == 3 && state != 1) { d.state = state; } if d.state == 5 { d.tries += 1; } if d.state == 1 { d.end = bubble::now(); }
        if !d.open() { d.op = None; d.past.clear(); } (d.path.clone(), d.state, d.tries) })) else { return };
    if state != 0 { let t = app(|a| a.downs.iter().find(|d| d.id == id).map_or(0, |d| d.tab)); engine::ask_keep(t, false); }
    free_loads(); save_downs(); each(redraw); if state == 1 || state == 2 || (state == 5 && tries == 1) { bubble::show(true); } else { bubble::refresh(); }
    // Over a video in full screen only a line of text.
    if app(|a| a.full.is_some()) && state == 1 { panel::tip(&format!("Downloaded {}", name_of(&path)), true); }
    match state { 5 => { later_in(wait(tries) * 1000, move || go_on(id)); } _ => {} }
}))); }
/// The last byte is in. Checking a big file takes seconds; one that is still not done after that waits for an answer.
pub fn down_full(id: u64, all: i64) { later(Later::Do(Box::new(move || { if app(|a| a.downs.iter_mut().find(|d| d.id == id && d.state == 0 && d.end == 0).map(|d| { d.size = all; d.all = all; d.end = 1; })).is_some() { later_in(12_000, move || if app(|a| a.downs.iter_mut().find(|d| d.id == id && d.full()).map(|d| d.end = 2)).is_some() { bubble::show(false); }); } }))); }
fn wait(tries: u32) -> u32 { [2, 5, 10, 20, 40, 60][tries.clamp(1, 6) as usize - 1] }
fn go_on(id: u64) { if let Some(o) = app(|a| a.downs.iter().find(|d| d.id == id && d.state == 5).and_then(|d| Some((d.op.clone()?, d.size)))) { if unsafe { o.0.Resume() }.is_err() { down_state(id, 6, o.1); } } }
fn down_do(what: &str, id: u64) {
    let Some((path, url, op)) = app(|a| a.downs.iter().find(|d| d.id == id).map(|d| (d.path.clone(), d.url.clone(), d.op.clone()))) else { return }; let set = |s: u8| app(|a| if let Some(d) = a.downs.iter_mut().find(|d| d.id == id) { d.state = s }); let open = |f: &HSTRING, p: PCWSTR| unsafe { ShellExecuteW(Some(app(|a| a.hwnd)), w!("open"), f, p, None, SW_SHOWNORMAL); };
    unsafe { match what {
        "dl-open" => if std::path::Path::new(&path).exists() { open(&HSTRING::from(&path), PCWSTR::null()) }, "dl-show" => { let p = HSTRING::from(format!("/select,\"{path}\"")); open(&HSTRING::from("explorer.exe"), PCWSTR(p.as_ptr())) }
        "dl-stop" => { set(3); if let Some(o) = op { let _ = o.Cancel(); } app(|a| if let Some(d) = a.downs.iter_mut().find(|d| d.id == id) { d.op = None; }); } "dl-pause" => if let Some(o) = op { if o.Pause().is_ok() { set(4) } }, "dl-go" => if let Some(o) = op { if o.Resume().is_ok() { set(0) } },
        "dl-keep" => { let t = app(|a| a.downs.iter().find(|d| d.id == id).map_or(0, |d| d.tab));
            if let Some(v) = app(|a| a.loads.iter().position(|h| h.0 == t).map(|i| a.loads.remove(i).1)) { let h = app(|a| a.hwnd); let _ = v.ctl.SetParentWindow(h); let url = url.clone(); app(|a| a.tabs.push(Tab { view: Some(v), ..Tab::new(t, &url, "", false) })); } // its closed tab comes back
            let _w = of_tab(t); if let Some(i) = app(|a| a.tabs.iter().position(|x| x.id == t)) { select(i); } later_in(300, move || engine::ask_keep(t, true)); } // the box only shows over its own tab
        "dl-again" => { app(|a| a.downs.retain(|d| d.id != id)); go_quiet(&url); } _ => { app(|a| a.downs.retain(|d| d.id != id || d.open())); } } } free_loads(); save_downs(); redraw();
}
/// Fetches a file again without leaving the list.
fn go_quiet(url: &str) { if url.starts_with("http") { new_tab(url, None, true, None); } }
/// Another program a site wants to open. Only with the user's yes, and never the kinds that reach into Windows itself.
pub fn launch(uri: &str, from: &str) {
    let kind = uri.split(':').next().unwrap_or("").to_lowercase(); if kind.is_empty() || ["file", "javascript", "vbscript", "data", "shell", "res", "mk", "hcp", "disk", "afp", "ie.http", "ms-help", "ms-msdt", "ms-officecmd", "search", "search-ms", "ms-search", "ms-cxh", "ms-cxh-full", "local", "nntp", "view-source"].contains(&&*kind) { return; }
    let mut b = [0u16; 260]; let mut n = b.len() as u32; let known = unsafe { AssocQueryStringW(ASSOCF_IS_PROTOCOL, ASSOCSTR_FRIENDLYAPPNAME, &HSTRING::from(&kind), None, Some(PWSTR(b.as_mut_ptr())), &mut n) }.is_ok(); if !known { return tell("No program on this PC opens this kind of link."); } let app_name = String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(0)]);
    let site = vault::site(from); let line = site.as_ref().map(|s| format!("{s} {kind}")); if !line.as_ref().is_some_and(|l| store::read("opens.txt").lines().any(|x| x == l)) {
        match card(&format!("Open {app_name}?"), &format!("{} wants to open another program on this PC.", site.as_ref().map_or("This page".into(), |s| panel::host(s))), &[], if line.is_some() { &["Open", "Cancel", "Always here"] } else { &["Open", "Cancel"] }, false) { Some((0, _)) => {} Some((2, _)) => store::replace("opens.txt", &(store::read("opens.txt") + &line.unwrap_or_default() + "\n")), _ => return } }
    unsafe { ShellExecuteW(Some(app(|a| a.hwnd)), w!("open"), &HSTRING::from(uri), None, None, SW_SHOWNORMAL); }
}
/// Runs something a little later.
pub fn later_in(ms: u32, f: impl FnOnce() + 'static) { app(|a| a.soon.push((Instant::now() + std::time::Duration::from_millis(ms as u64), a.hwnd, Box::new(f)))); next_timer(); }
/// One timer serves all waiting work; it always rings for the earliest.
fn next_timer() { let (h, next) = app(|a| (a.hwnd, a.soon.iter().map(|s| s.0).min())); unsafe { match next { Some(t) => { SetTimer(Some(h), 2, t.saturating_duration_since(Instant::now()).as_millis() as u32 + 1, None); } None => { let _ = KillTimer(Some(h), 2); } } } }
/// One of our own pages: the tab that shows it already, or a new one.
fn own(url: &str) { match app(|a| a.tabs.iter().position(|t| t.url == url)) { Some(i) => { let id = app(|a| a.tabs[i].id); select(i); if engine::view(id).is_some() { engine::go(id, url); } } None => { new_tab(url, None, true, None); } } }

// ---- commands ----
/// True when the key was ours. `own`: pressed in our own window, not in the page.
pub fn shortcut(key: u32, own: bool) -> bool {
    let down = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) < 0 }; let (ctrl, shift, alt) = film::held().unwrap_or_else(|| (down(VK_CONTROL), down(VK_SHIFT), down(VK_MENU)));
    let (n, at, id) = app(|a| (a.tabs.len(), a.at, a.current().id)); let k = VIRTUAL_KEY(key as u16); if panel::menu_key(k) { return true; }
    if !own && app(|a| a.offer.is_some()) { match k { VK_ESCAPE => { hide_list(); return true; } VK_RETURN => if let Some(i) = app(|a| a.pick) { take_offer(i); return true; }, VK_DOWN | VK_UP => { let l = app(|a| { let n = a.offer.as_ref().map_or(1, |o| o.rows.len()); a.pick = Some(match a.pick { None => if k == VK_DOWN { 0 } else { n - 1 }, Some(p) => (p + if k == VK_DOWN { 1 } else { n - 1 }) % n }); a.list }); unsafe { let _ = InvalidateRect(Some(l), None, false); } return true; } _ => {} } }
    match (k, ctrl, shift, alt) {
        (VK_T, true, false, false) | (VK_N, true, false, false) => { new_tab(HOME, None, true, None); }
        (VK_T, true, true, false) => reopen(),
        (VK_N, true, true, false) => private(),
        (VK_O, true, true, false) => crate::own("web:bookmarks"),
        (VK_F, true, false, false) => find_start(),
        (VK_W, true, false, false) | (VK_F4, true, false, false) => for id in app(|a| doomed(a)) { later(Later::Close(id)) },
        (VK_TAB, true, _, false) | (VK_NEXT, true, false, false) | (VK_PRIOR, true, false, false) => { let back = shift || k == VK_PRIOR; select(if back { (at + n - 1) % n } else { (at + 1) % n }) }
        (VK_0, true, false, false) | (VK_NUMPAD0, true, false, false) => engine::zoom_back(id),
        (_, true, false, false) if (0x31..=0x39).contains(&key) => select(if key == 0x39 { n - 1 } else { (key - 0x31) as usize }),
        (VK_L, true, false, false) | (VK_D, false, false, true) | (VK_F6, false, _, false) => focus_address(),
        (VK_D, true, false, false) => star(),
        (VK_H, true, false, false) => crate::own("web:history"),
        (VK_J, true, false, false) => crate::own("web:downloads"),
        (VK_LEFT, false, false, true) => engine::travel(id, -1),
        (VK_RIGHT, false, false, true) => engine::travel(id, 1),
        (VK_F5, _, _, false) | (VK_R, true, _, false) if own => reload(true),
        (VK_F11, false, false, false) => { let f = app(|a| a.full.is_some()); fullscreen(!f) }
        _ => return false,
    }
    true
}
fn add_marks(b: Vec<store::Page>) -> usize { let n = store::add_bookmarks(b); shelved(); n }
fn star() { let (u, t) = app(|a| (a.current().url.clone(), a.current().title.clone())); if u != HOME { let t = if t.trim().is_empty() { panel::host(&u) } else { t }; let on = store::toggle_bookmark(&u, &t); app(|a| a.starred = on); shelved(); } }
fn mute(i: usize) { if let Some((id, on)) = app(|a| a.tabs.get(i).map(|t| (t.id, !t.muted))) { film::mute(id, on); } if let Some((v, on)) = app(|a| a.tabs.get_mut(i).map(|t| { t.muted = !t.muted; (t.view.clone(), t.muted) })) { if let Some(w) = v.and_then(|v| v.web.cast::<ICoreWebView2_8>().ok()) { unsafe { let _ = w.SetIsMuted(on); } } redraw(); } }
pub fn fullscreen(on: bool) {
    let (h, was) = app(|a| (a.hwnd, a.full.is_some())); if on == was { return; }
    unsafe { if on {
        let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() }; let _ = GetWindowPlacement(h, &mut p); let s = WINDOW_STYLE(GetWindowLongPtrW(h, GWL_STYLE) as u32);
        app(|a| a.full = Some((p, s))); let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() }; let _ = GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m);
        SetWindowLongPtrW(h, GWL_STYLE, (s & !(WS_CAPTION | WS_THICKFRAME | WS_MAXIMIZE)).0 as isize); let r = m.rcMonitor; let _ = SetWindowPos(h, Some(HWND_TOP), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_FRAMECHANGED);
    } else if let Some((p, s)) = app(|a| a.full.take()) { SetWindowLongPtrW(h, GWL_STYLE, s.0 as isize); let _ = SetWindowPlacement(h, &p); let _ = SetWindowPos(h, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED); } }
    layout(); redraw();
}
fn menu() {
    engine::spare(); // for the page that is likely picked
    let h = app(|a| a.hwnd); let mut r = RECT::default(); unsafe { let _ = GetClientRect(h, &mut r); } let b = place(Hit::Menu, r.right); let mut p = POINT { x: b.right - px(320), y: b.bottom + px(4) }; unsafe { let _ = ClientToScreen(h, &mut p); }
    let it = |i: usize, s: &str| (i, s.to_string()); let page = app(|a| !a.home());
    let mut all = vec![it(1, "\u{E710}New tab\tCtrl+T"), it(2, "\u{E7A7}Reopen closed tab\tCtrl+Shift+T"), it(12, "\u{E727}New private window\tCtrl+Shift+N"), it(0, ""), it(3, "\u{E734}Bookmarks\tCtrl+Shift+O"), it(4, "\u{E81C}History\tCtrl+H"), it(5, "\u{E896}Downloads\tCtrl+J"), it(14, "\u{E8D7}Passwords"), it(0, ""),
        it(if page { 6 } else { 0 }, "\u{E721}Find on page\tCtrl+F"), it(if page { 15 } else { 0 }, "\u{E8A7}Video in a small window"), it(if page { 7 } else { 0 }, "\u{E749}Print\tCtrl+P"), it(if page { 8 } else { 0 }, "\u{E943}Developer tools\tF12"), it(0, ""), it(13, "\u{E713}Settings"), it(0, ""), (0, format!("\u{E950}Memory in use\t{} MB", engine::memory()))]; if let Some(v) = app(|a| a.fresh.clone()) { all.insert(0, (16, format!("\u{E777}Update to {v}"))); }
    let c = popup(&all, p);
    let id = app(|a| a.current().id); let v = engine::view(id);
    match c {
        1 => { new_tab(HOME, None, true, None); } 2 => reopen(), 3 => own("web:bookmarks"), 4 => own("web:history"), 5 => own("web:downloads"), 12 => private(), 13 => own("web:settings"), 14 => own("web:passwords"), 6 => find_start(), 15 => engine::small_video(id), 16 => again(Again::Update),
        7 => if let Some(w) = v.and_then(|v| v.web.cast::<ICoreWebView2_16>().ok()) { unsafe { let _ = w.ShowPrintUI(COREWEBVIEW2_PRINT_DIALOG_KIND_BROWSER); } },
        8 => if let Some(v) = v { unsafe { let _ = v.web.OpenDevToolsWindow(); } }, _ => {}
    }
}
fn clear_data() {
    if !ask("Clear browsing data?", "Deletes history, cookies and saved site data. This signs you out of every site in this browser. Bookmarks and passwords stay.", "Clear", "Cancel") { return; } store::clear_history(); app(|a| a.zoom.clear()); store::replace("zoom.txt", ""); let id = app(|a| a.current().id);
    if let Some(p) = engine::view(id).and_then(|v| v.web.cast::<ICoreWebView2_13>().ok()).and_then(|w| unsafe { w.Profile() }.ok()).and_then(|p| p.cast::<ICoreWebView2Profile2>().ok()) { unsafe { let _ = p.ClearBrowsingData(COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_SITE | COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE | COREWEBVIEW2_BROWSING_DATA_KINDS_BROWSING_HISTORY | COREWEBVIEW2_BROWSING_DATA_KINDS_DOWNLOAD_HISTORY, None); } } panel::tip("Cleared", true);
}
fn private() { if let Ok(me) = std::env::current_exe() { let _ = std::process::Command::new(me).arg("--private").spawn(); } }
fn choose(kind: PCWSTR) -> Option<std::path::PathBuf> { let h = app(|a| a.hwnd); let mut b = [0u16; 2048]; unsafe { let mut o = OPENFILENAMEW { lStructSize: size_of::<OPENFILENAMEW>() as u32, hwndOwner: h, lpstrFilter: kind, lpstrFile: PWSTR(b.as_mut_ptr()), nMaxFile: b.len() as u32, Flags: OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_HIDEREADONLY, ..Default::default() }; GetOpenFileNameW(&mut o).as_bool().then(|| String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(0)]).into()) } }
fn import_passwords() {
    let Some(file) = choose(w!("Password file (*.csv)\0*.csv\0")) else { return };
    let Some(list) = std::fs::read_to_string(&file).ok().and_then(|t| import::logins(&t)).filter(|l| !l.is_empty()) else { return tell("No passwords were found in that file. It has to be the .csv file a browser or password manager exports.") };
    let all = list.len(); match vault::add(list) {
        Err(e) => tell(e),
        Ok(new) => if ask(&format!("{new} passwords added"), &format!("{} were already here.\n\nThe file you imported holds all of them in plain text, readable by anyone who opens it. Delete it now?\n\n{}", all - new, file.display()), "Delete the file", "Keep it") && std::fs::remove_file(&file).is_err() { tell("The file could not be deleted. Please delete it yourself.") }
    }
    if app(|a| a.current().url == "web:passwords") { own("web:passwords"); }
}
fn save_as(name: &str, kinds: PCWSTR, end: PCWSTR) -> Option<std::path::PathBuf> {
    let h = app(|a| a.hwnd); let mut b = [0u16; 2048]; for (to, c) in b.iter_mut().zip(name.encode_utf16()) { *to = c; }
    let mut o = OPENFILENAMEW { lStructSize: size_of::<OPENFILENAMEW>() as u32, hwndOwner: h, lpstrFilter: kinds, lpstrDefExt: end, lpstrFile: PWSTR(b.as_mut_ptr()), nMaxFile: b.len() as u32, Flags: OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_HIDEREADONLY, ..Default::default() };
    if !unsafe { GetSaveFileNameW(&mut o) }.as_bool() { return None; } Some(std::path::PathBuf::from(String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(0)])))
}
fn export_bookmarks() {
    let all = store::bookmarks(); let Some(file) = save_as("Feather bookmarks.html", w!("Bookmark file (*.html)\0*.html\0"), w!("html")) else { return };
    match std::fs::write(&file, store::as_html(&all)) { Ok(()) => tell(&format!("{} bookmarks exported to\n{}", all.len(), file.display())), Err(e) => tell(&format!("The file could not be saved: {e}")) }
}
fn export_passwords() {
    if !ask("Export all passwords?", "Anyone who opens the file can read every password in it. Keep it on a USB stick or another safe place, not in Downloads or a cloud folder.", "Export", "Cancel") { return; }
    let Some(file) = save_as("Feather passwords.csv", w!("Password file (*.csv)\0*.csv\0"), w!("csv")) else { return };
    let Some(all) = vault::load() else { return tell(vault::LOCKED) };
    match std::fs::write(&file, import::as_csv(&all)) { Ok(()) => tell(&format!("{} passwords exported to\n{}", all.len(), file.display())), Err(e) => tell(&format!("The file could not be saved: {e}")) }
}
/// Hands text to our own page in that tab, if it still shows it.
fn hand(id: u64, page: &str, s: &str) { if app(|a| a.all().any(|t| t.id == id && t.url == page)) { if let Some(v) = engine::view(id) { unsafe { let _ = v.web.PostWebMessageAsString(&HSTRING::from(s)); } } } }
fn password(id: u64, k: &str, v: &str) {
    let find = |v: &str| v.parse::<u64>().ok().and_then(|n| vault::load()?.into_iter().find(|l| l.id == n)); let page = "web:passwords"; let out = |r: std::result::Result<(), &'static str>| match r { Ok(()) => engine::go(id, page), Err(e) => tell(e) };
    match k {
        "pw-make" => hand(id, page, &format!("pw\x1fmake\x1f0\x1f{}", vault::invent())), "pw-user" => if let Some(l) = find(v) { copy(&l.user, false) },
        "pw-show" | "pw-edit" => if let Some(l) = find(v) { let why = k[3..].to_string(); guarded(Box::new(move || hand(id, page, &format!("pw\x1f{why}\x1f{}\x1f{}", l.id, l.pass)))) }, "pw-copy" => if let Some(l) = find(v) { guarded(Box::new(move || copy(&l.pass, true))) },
        "pw-del" => if let Some(l) = find(v) { if ask("Delete this login?", &format!("{}\n{}", panel::host(&l.site), l.user), "Delete", "Cancel") { out(vault::change(|all| all.retain(|x| x.id != l.id))) } },
        _ => { let p: Vec<&str> = v.split('\x1f').collect(); if p.len() != 4 { return; } let Some(site) = vault::site(&if p[1].contains("://") { p[1].to_string() } else { format!("https://{}", p[1]) }).filter(|_| !p[3].is_empty()) else { return tell("That is not a site address.") };
            out(vault::change(|all| if let Some(l) = p[0].parse().ok().and_then(|n: u64| all.iter_mut().find(|l| l.id == n)) { l.site = site; l.user = p[2].into(); l.pass = p[3].into(); } else { vault::put(all, &site, p[2], p[3]) })) }
    }
}
/// Copies the user's picture into our folder and takes the colours from it.
fn new_picture(id: u64) {
    let Some(from) = choose(w!("Pictures\0*.jpg;*.jpeg;*.png;*.webp;*.bmp;*.gif;*.tif;*.tiff;*.heic;*.avif\0")) else { return }; let Some(small) = icon::picture(&from, 96, 96) else { return tell("This file could not be read as a picture.") };
    let end: String = from.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default().chars().filter(char::is_ascii_alphanumeric).collect(); let name = format!("start.{end}"); let old = app(|a| a.prefs.picture.clone()); if std::fs::copy(&from, store::home().join(&name)).is_err() { return tell("The picture could not be copied."); } if !old.is_empty() && old != name { let _ = std::fs::remove_file(store::home().join(old)); }
    each(|| app(|a| a.paper = None)); let p = app(|a| { a.prefs.tint = icon::main_colour(&small); a.prefs.set("picture", &name); a.prefs.set("theme", "Picture"); a.prefs.accent = None; a.prefs.clone() }); p.save(); apply(); again_here(id);
}
/// Our page once more, with what changed.
fn again_here(id: u64) { if let Some(u) = app(|a| a.tabs.iter().find(|t| t.id == id).map(|t| t.url.clone())) { engine::go(id, &u); } }
fn set(id: u64, what: &str) {
    let (k, v) = what.split_once('=').unwrap_or((what, ""));
    match k {
        "google" => { new_tab("https://passwords.google.com/options", None, true, None); } "passwords" => import_passwords(), "passwords-out" => guarded(Box::new(export_passwords)), "go" if v.starts_with("web:") => engine::go(id, v), "clear" => clear_data(), "default" => default_browser(), "folder" => unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(store::home().as_path()), None, None, SW_SHOW); },
        "b-save" => { let p: Vec<&str> = v.split('\x1f').collect(); if p.len() != 5 { return; } match store::change_bookmark(p[0], p[1], p[2], p[3], p[4]) { Err(e) => tell(e), Ok(u) => { app(|a| a.amend = (u, false)); shelved(); address(); engine::go(id, "web:bookmarks"); } } }
        "h-del" => store::forget(v), "h-clear" => if ask("Clear history?", "Forgets every page you visited. Logins, bookmarks and passwords stay.", "Clear", "Cancel") { store::clear_history(); engine::go(id, "web:history"); }, "b-del" => { if store::bookmarks().iter().any(|b| b.url == v) { store::toggle_bookmark(v, ""); shelved(); } }
        "never-del" => store::replace("never.txt", &store::read("never.txt").lines().filter(|l| *l != v).map(|l| format!("{l}\n")).collect::<String>()), "pic" => new_picture(id), "pic-off" => { each(|| app(|a| a.paper = None)); let p = app(|a| { let old = std::mem::take(&mut a.prefs.picture); a.prefs.set("picture", ""); let _ = std::fs::remove_file(store::home().join(old)); a.prefs.clone() }); p.save(); apply(); again_here(id); }
        "dl-ask" => { bubble::measure(); let s: String = app(|a| a.downs.iter().map(|d| format!("{}\t{}\t{}\t{}\t{}\n", d.id, d.size, d.all, d.look(), d.speed as i64)).collect()); hand(id, "web:downloads", &format!("dl\x1f{s}")); }
        "dl-folder" => { let p = app(|a| a.downs.last().map(|d| d.path.clone())).and_then(|p| std::path::Path::new(&p).parent().map(|p| p.to_path_buf())).or_else(|| std::env::var_os("USERPROFILE").map(|p| std::path::PathBuf::from(p).join("Downloads"))); if let Some(p) = p { unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(p.as_path()), None, None, SW_SHOW); } } } "dl-clear" => { app(|a| a.downs.retain(Down::open)); save_downs(); engine::go(id, "web:downloads"); }
        k if k.starts_with("dl-") => if let Ok(n) = v.parse() { down_do(k, n) }, k if k.starts_with("pw-") => password(id, k, v),
        "bookmarks" => if let Some(f) = choose(w!("Bookmark file (*.html)\0*.html;*.htm\0")) { let n = add_marks(import::bookmark_file(&String::from_utf8_lossy(&std::fs::read(f).unwrap_or_default()))); tell(&format!("{n} new bookmarks added.")); },
        "firefox" => match import::firefox() { Some((b, h)) => { import::firefox_icons(); let (b, h) = (add_marks(b), store::add_history(h)); tell(&format!("From Firefox: {b} new bookmarks and {h} new history entries.")); } None => tell("No Firefox data could be read on this PC.") },
        "other" => match import::chromium(v) { Some((b, h)) => { let (b, h) = (add_marks(b), store::add_history(h)); tell(&format!("From {v}: {b} new bookmarks and {h} new history entries.")); } None => tell(&format!("No {v} data could be read on this PC.")) },
        "bookmarks-out" => export_bookmarks(),
        "backup-folder" => { let _ = std::fs::create_dir_all(backup::folder()); unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(backup::folder().as_path()), None, None, SW_SHOWNORMAL); } }
        "restore" => if ask("Restore this backup?", &format!("Bookmarks, history, tabs, settings and passwords go back to how they were on {v}. Feather restarts. What you have now is kept as \u{201c}{}\u{201d}.", backup::BEFORE), "Restore", "Cancel") { again(Again::Restore(v.into())); },
        "feather-update" => { panel::tip("Checking\u{2026}", true); look_for_update(true); }
        "setup" => app(|a| { a.prefs.set(k, v); a.prefs.save(); }),
        "setup-done" => { app(|a| { a.prefs.setup = 0; a.prefs.save(); }); new_tab(HOME, None, true, None); later(Later::Close(id)); }
        "addons" => addon_news(),
        "film" => { app(|a| { a.prefs.set(k, v); a.prefs.save(); }); if v == "1" { get_addons(); } }
        "btroblox" => { app(|a| { a.prefs.btroblox = true; a.prefs.save(); }); get_addons(); if app(|a| a.current().url != WELCOME) { panel::tip("Adding BTRoblox\u{2026}", true); } addon_news(); }
        "feather-install" => again(Again::Update),
        "open" if v.starts_with("chrome-extension://") => { new_tab(v, None, true, None); }
        "update" => { addons::update_soon(); tell("Checking in the background. New versions are used the next time the engine starts."); }
        _ => { let p = app(|a| { a.prefs.set(k, v); if k == "tint" { a.prefs.set("theme", "Picture"); a.prefs.accent = None; } a.prefs.clone() }); p.save(); apply(); let css = app(|a| pages::css(&a.look, &a.prefs.font)); for page in ["web:settings", WELCOME] { hand(id, page, &format!("css\x1f{css}")); } }
    }
}
/// Fetches the add-ons now and puts them in without a restart.
fn get_addons() {
    if app(|a| { a.more = a.getting; std::mem::replace(&mut a.getting, true) }) { return; }
    let h = app(|a| a.hwnd).0 as isize; addons::update_now(move || unsafe { let _ = PostMessageW(Some(HWND(h as _)), WM_UPDATE, WPARAM(10), LPARAM(0)); });
}
fn addon_news() { let s = addons::states(app(|a| a.getting || a.adding > 0)); for id in app(|a| a.all().map(|t| t.id).collect::<Vec<_>>()) { hand(id, WELCOME, &format!("add\x1f{s}")); } }
pub fn addon_in(name: &str) { if name == "BTRoblox" && !app(|a| a.all().any(|t| t.url == WELCOME)) { panel::tip("BTRoblox is added", true); } addon_news(); }
fn apply() {
    store::ENGINE.store(app(|a| a.prefs.search), Ordering::Relaxed); store::PLAIN.store(app(|a| a.prefs.plain), Ordering::Relaxed); each(|| { look(); fonts(); shelve(); layout();
    for v in app(|a| a.tabs.iter().filter_map(|t| t.view.clone().map(|v| (t.id, v))).collect::<Vec<_>>()) { engine::dress(v.0, &v.1.web); } film::dress(); redraw(); });
}
/// The bookmarks of a folder, under its name in the row.
fn open_folder(i: usize) {
    let Some((h, name)) = app(|a| a.shelf.get(i).map(|s| (a.hwnd, s.0.title.clone()))) else { return }; let mut r = RECT::default(); unsafe { let _ = GetClientRect(h, &mut r); } let Some(q) = app(|a| shelf(a, r.right).get(i).copied()) else { return }; let mut p = POINT { x: q.left, y: q.bottom + px(4) }; unsafe { let _ = ClientToScreen(h, &mut p); }
    let kept = store::folders(); let all: Vec<store::Page> = store::bookmarks().into_iter().filter(|b| kept.get(&b.url) == Some(&name)).collect(); let mut rows: Vec<(usize, String)> = all.iter().take(20).enumerate().map(|(n, b)| (n + 1, format!("\u{E774}{}", mark_name(b).chars().take(48).collect::<String>().replace('\t', " ")))).collect(); if all.len() > 20 { rows.push((99, "\u{E712}All bookmarks".into())); }
    match popup(&rows, p) { 0 => {} 99 => own("web:bookmarks"), n => if unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0 { new_tab(&all[n - 1].url, None, false, None); } else { go(&all[n - 1].url); } }
}
/// Asks for the name of a folder.
fn folder_name(title: &str, old: &str, yes: &str) -> Option<String> { card(title, "", &[("Name", old, false)], &[yes, "Cancel"], false).filter(|c| c.0 == 0).map(|c| c.1[0].trim().to_string()).filter(|n| !n.is_empty()) }
fn folder_menu(name: &str, p: POINT) {
    match popup(&[(1, "\u{E8AC}Rename".into()), (2, "\u{E711}Take the folder apart".into())], p) { 1 => if let Some(n) = folder_name("Rename the folder", name, "Rename") { store::name_folder(name, &n); shelved(); }, 2 => { store::name_folder(name, ""); shelved(); } _ => {} }
}
/// Puts a bookmark into a folder that is there or a new one.
fn file_mark(u: &str, p: POINT) {
    let kept = store::folders(); let mut names: Vec<String> = kept.values().cloned().collect(); names.sort(); names.dedup(); names.truncate(20); let now = kept.get(u); let mut rows: Vec<(usize, String)> = names.iter().enumerate().filter(|n| Some(n.1) != now).map(|(i, n)| (i + 10, format!("\u{E8B7}{n}"))).collect(); rows.push((1, "\u{E8F4}New folder".into())); if now.is_some() { rows.push((2, "\u{E711}Out of its folder".into())); }
    match popup(&rows, p) { 1 => if let Some(n) = folder_name("New folder", "", "Create") { store::put_in(u, &n); }, 2 => store::put_in(u, ""), i if i >= 10 => store::put_in(u, &names[i - 10]), _ => return } shelved();
}
fn mark_menu(i: usize) {
    let Some((u, t)) = app(|a| a.shelf.get(i).map(|s| (s.0.url.clone(), s.0.title.clone()))) else { return }; let mut p = POINT::default(); unsafe { let _ = GetCursorPos(&mut p); } if u.is_empty() { return folder_menu(&t, p); }
    match popup(&[(1, "\u{E8A7}Open in a new tab".into()), (3, "\u{E70F}Edit".into()), (4, "\u{E8B7}Put in a folder".into()), (2, "\u{E711}Remove bookmark".into())], p) { 3 => { app(|a| a.amend = (u, true)); own("web:bookmarks"); } 1 => { new_tab(&u, None, false, None); } 4 => file_mark(&u, p), 2 => { store::toggle_bookmark(&u, &t); app(|a| if a.current().url == u { a.starred = false; }); shelved(); } _ => {} }
}
fn tab_menu(i: usize) {
    let Some((id, url, muted, stay, pin, n)) = app(|a| a.tabs.get(i).map(|t| (t.id, t.url.clone(), t.muted, t.stay, t.pin, a.tabs.len()))) else { return }; let mut p = POINT::default(); unsafe { let _ = GetCursorPos(&mut p); }
    let c = popup(&[(6, if pin { "\u{E77A}Unpin" } else { "\u{E718}Pin" }.into()), (1, "\u{E8C8}Duplicate".into()), (2, if muted { "\u{E767}Unmute" } else { "\u{E74F}Mute" }.into()), (3, if stay { "\u{E708}Let it be put away" } else { "\u{E706}Keep awake" }.into()), (0, String::new()), (4, "\u{E711}Close".into()), (if n > 1 { 5 } else { 0 }, "Close the others".into())], p);
    match c { 6 => pin_tab(id), 1 => { new_tab(&url, Some(id), true, None); } 2 => mute(i), 3 => { app(|a| if let Some(t) = a.tabs.iter_mut().find(|t| t.id == id) { t.stay = !stay }); } 4 => close(i), 5 => { select(i); for k in (0..n).rev() { if app(|a| a.tabs.get(k).is_some_and(|t| t.id != id && !t.pin)) { close(k); } } } _ => {} }
}
/// Pins or unpins: the tab moves to the border between the two kinds.
fn pin_tab(id: u64) { app(|a| { let Some(i) = a.tabs.iter().position(|t| t.id == id) else { return }; let cur = a.current().id; let mut t = a.tabs.remove(i); t.pin = !t.pin; let n = pins(a); a.tabs.insert(n, t); a.at = a.tabs.iter().position(|t| t.id == cur).unwrap_or(0); a.dirty = true; }); redraw();
}
/// Tells Windows this is a browser, then opens the page where the user picks it. Windows lets no program do that itself.
/// Whether Windows opens web links with Feather.
pub fn is_default() -> bool { let mut b = [0u16; 64]; let mut n = 128; unsafe { RegGetValueW(HKEY_CURRENT_USER, w!(r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice"), w!("ProgId"), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as _), Some(&mut n)) }.is_ok() && String::from_utf16_lossy(&b).starts_with("FeatherURL\0") }
/// What to do once the window has closed, before Feather starts again.
enum Again { Update, Restore(String) }
fn again(what: Again) { let h = app(|a| { a.again = Some(what); a.hwnd }); unsafe { let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)); } }
fn look_for_update(asked: bool) { let h = app(|a| a.hwnd).0 as isize; addons::look(move |r| unsafe { let _ = PostMessageW(Some(HWND(h as _)), WM_UPDATE, WPARAM(r as usize), LPARAM(asked as isize)); }); }
fn default_browser() { unsafe {
    let exe = std::env::current_exe().unwrap_or_default(); let exe = exe.to_string_lossy();
    let put = |key: &str, name: &str, v: &str| { let b: Vec<u16> = v.encode_utf16().chain([0]).collect(); let _ = RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), REG_SZ.0, Some(b.as_ptr() as _), (b.len() * 2) as u32); };
    let c = r"Software\Clients\StartMenuInternet\Feather"; put(c, "", "Feather"); put(&format!(r"{c}\shell\open\command"), "", &format!("\"{exe}\"")); put(&format!(r"{c}\DefaultIcon"), "", &format!("{exe},0"));
    let k = format!(r"{c}\Capabilities"); put(&k, "ApplicationName", "Feather"); put(&k, "ApplicationDescription", "Small browser"); for s in ["http", "https"] { put(&format!(r"{k}\URLAssociations"), s, "FeatherURL"); } for s in [".htm", ".html"] { put(&format!(r"{k}\FileAssociations"), s, "FeatherURL"); }
    put(r"Software\Classes\FeatherURL", "", "Feather"); put(r"Software\Classes\FeatherURL", "URL Protocol", ""); put(r"Software\Classes\FeatherURL\shell\open\command", "", &format!("\"{exe}\" \"%1\"")); put(r"Software\RegisteredApplications", "Feather", &k);
    SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None); ShellExecuteW(None, w!("open"), w!("ms-settings:defaultapps?registeredAppUser=Feather"), None, None, SW_SHOW);
} }

// ---- window ----
/// All windows' tabs in one row, pinned ones first: the next start has one window again.
fn save() {
    if app(|a| a.private) { return; }
    let Some((tabs, at)) = app(|a| std::mem::take(&mut a.dirty).then(|| {
        let mut w: Vec<(u32, &Vec<Tab>)> = a.others.iter().map(|w| (w.nth, &w.tabs)).chain([(a.nth, &a.tabs)]).collect(); w.sort_by_key(|w| w.0); let cur = a.current().id;
        let mut all: Vec<_> = a.kept.iter().map(|k| (0, k.0.clone(), k.1.clone(), k.2)).chain(w.into_iter().flat_map(|w| w.1).map(|t| (t.id, t.url.clone(), t.title.clone(), t.pin))).collect(); all.sort_by_key(|t| !t.3); let at = all.iter().position(|t| t.0 == cur).unwrap_or(0); (all, at) })) else { return };
    store::save_session(tabs.iter().map(|t| (&*t.1, &*t.2, t.3)), at);
}
fn look() { unsafe {
    let (mut v, mut n) = (1u32, 4u32); let _ = RegGetValueW(HKEY_CURRENT_USER, w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"), w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut n));
    let (h, old, dark) = app(|a| {
        let name = if a.prefs.theme != "Like Windows" { &*a.prefs.theme } else if v == 0 { "Dark" } else { "Light" };
        a.look = if name == "Picture" { settings::look_of(a.prefs.tint) } else { settings::THEMES.iter().find(|t| t.0 == name).unwrap_or(&settings::THEMES[0]).1 }; a.look = settings::dressed(a.look, a.prefs.accent, a.prefs.bright.get(&a.prefs.theme).copied().unwrap_or(0));
        (a.hwnd, std::mem::replace(&mut a.box_brush, CreateSolidBrush(a.look.front)), a.look.dark()) }); let _ = DeleteObject(old.into());
    // Dark menus: Windows has this only as numbered, unnamed functions.
    if let Ok(t) = LoadLibraryW(w!("uxtheme.dll")) { if let (Some(mode), Some(flush)) = (GetProcAddress(t, PCSTR(135 as _)), GetProcAddress(t, PCSTR(136 as _))) { let mode: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(mode); let flush: unsafe extern "system" fn() = std::mem::transmute(flush); mode(if dark { 2 } else { 3 }); flush(); } }
    let dark = BOOL::from(dark); let _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark as *const _ as _, 4); let _ = InvalidateRect(Some(h), None, true); let l = app(|a| a.list); panel::soften(l); let t = app(|a| a.tipper); if !t.is_invalid() { panel::soften(t); }
} }
fn fonts() { unsafe {
    let make = |s: i32, n: PCWSTR| CreateFontW(-px(s), 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, FONT_QUALITY(6), 0, n);
    let (e, old) = app(|a| { let (name, size) = (HSTRING::from(&a.prefs.font), a.prefs.size); let old = [a.font, a.icons, a.small, a.small_icons, a.row, a.note, a.big, a.mid, a.glass, a.head]; let head = HSTRING::from("Segoe UI Variable Display Semib"); a.head = make(18, PCWSTR(head.as_ptr())); a.big = make(34, w!("Segoe UI Variable Display")); a.mid = make(size + 3, PCWSTR(name.as_ptr())); a.glass = make(19, w!("Segoe Fluent Icons")); a.font = make(size, PCWSTR(name.as_ptr())); a.row = make(size - 2, PCWSTR(name.as_ptr())); a.note = make(size - 3, PCWSTR(name.as_ptr())); a.small = make(10, w!("Segoe UI Semibold")); a.icons = make(14, w!("Segoe Fluent Icons")); a.small_icons = make(10, w!("Segoe Fluent Icons")); ((a.edit, a.font), old) });
    SendMessageW(e.0, WM_SETFONT, Some(WPARAM(e.1.0 as usize)), Some(LPARAM(1))); for f in old { let _ = DeleteObject(f.into()); }
} }
/// Window hidden or minimized: the engine may go too. Coming back wakes the tab that was open.
fn hidden(on: bool) {
    let was = app(|a| std::mem::replace(&mut a.hidden, on)); if was == on { return; }
    let id = app(|a| { a.trimmed = false; let at = a.at; a.tabs[at].seen = Instant::now(); a.current().id });
    match engine::view(id) { Some(v) => show(&v, !on), None => if !on && !app(|a| a.home()) { cover(id); engine::wake(id) } }
}
fn run_later() {
    // One at a time: a question waits inside, and the rest must go on meanwhile.
    if let Some((h, l)) = app(|a| if a.later.is_empty() { None } else { Some(a.later.remove(0)) }) { let _w = match &l { Later::Close(id) | Later::Set(id, _) => of_tab(*id), _ => enter(h) }; match l {
        Later::Do(f) => f(),
        Later::Close(id) => { if let Some(i) = app(|a| a.tabs.iter().position(|t| t.id == id)) { close(i); } }
        Later::Set(id, what) => set(id, &what),
        Later::Crashed(id) => { if let Some(v) = engine::view(id) { unsafe { let _ = v.web.Reload(); } } }
        Later::Lost => { app(|a| for d in a.downs.iter_mut().filter(|d| d.open()) { d.state = 2; d.op = None; }); let _loads = app(|a| std::mem::take(&mut a.loads)); let gone = app(|a| { let e = a.env.take(); let v: Vec<_> = a.all_mut().map(|t| { t.waking = false; t.trail.slept = true; t.finder = None; t.script.clear(); t.view.take() }).collect(); (e, v) }); drop(gone); each(|| { let (id, off) = app(|a| (a.current().id, a.hidden)); if !off { engine::wake(id); } redraw(); }); }
    } }
}
unsafe extern "system" fn window_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let Some(_w) = enter(h) else { return DefWindowProcW(h, m, w, l) };
    let (x, y) = (l.0 as i16 as i32, (l.0 >> 16) as i16 as i32); let mut c = RECT::default(); let _ = GetClientRect(h, &mut c);
    match m {
        WM_NCCALCSIZE if w.0 == 1 => { // our own title bar: only its height goes, the sides stay so the window can be resized
            if app(|a| a.full.is_some()) { return LRESULT(0); }
            let r = &mut *(l.0 as *mut RECT); let top = r.top; let o = DefWindowProcW(h, m, w, l);
            r.top = top + if IsZoomed(h).as_bool() { let d = GetDpiForWindow(h); GetSystemMetricsForDpi(SM_CYFRAME, d) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, d) } else { 0 }; return o;
        }
        WM_NCHITTEST => { let o = DefWindowProcW(h, m, w, l); if o.0 != HTCLIENT as isize || app(|a| a.full.is_some()) { return o; }
            let mut p = POINT { x, y }; let _ = ScreenToClient(h, &mut p); if p.y < px(5) && !IsZoomed(h).as_bool() && p.x < c.right - px(138) { return LRESULT(HTTOP as isize); }
            return LRESULT(if p.y < px(TABS) && app(|a| hit(a, p.x, p.y, c.right)) == Hit::None { HTCAPTION } else { HTCLIENT } as isize); }
        WM_PAINT => { paint(h); return LRESULT(0); }
        WM_ERASEBKGND => return LRESULT(1),
        WM_SIZE => { hidden(w.0 == SIZE_MINIMIZED as usize); if w.0 != SIZE_MINIMIZED as usize { layout(); hide_list(); bubble::hide(); panel::place_cards(); panel::tip("", true); let _ = InvalidateRect(Some(h), None, false); } return LRESULT(0); }
        WM_ENTERSIZEMOVE => { app(|a| a.sizing = true); }
        WM_EXITSIZEMOVE => { app(|a| a.sizing = false); layout(); redraw(); }
        WM_MOVE => { hide_list(); bubble::hide(); panel::place_cards(); panel::tip("", true); let v = app(|a| a.current().view.clone()); if let Some(v) = v { let _ = v.ctl.NotifyParentWindowPositionChanged(); } }
        WM_SETFOCUS => { if app(|a| a.home() && a.full.is_none()) { focus_address(); return LRESULT(0); } if film::focus() { return LRESULT(0); } let v = app(|a| a.current().view.clone()); if let Some(v) = v { let _ = v.ctl.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC); } return LRESULT(0); }
        WM_MOUSEMOVE => {
            let far = px(24); if app(|a| a.drag.is_some()) && (x < -far || x > c.right + far || y < -far || y > px(TABS) + far) { tear(); return LRESULT(0); }
            let now = app(|a| { let n = hit(a, x, y, c.right); let mut moved = false;
                if let Some(from) = a.drag { let n = pins(a); let to = if from < n { (x - px(6)).div_euclid(px(PINNED)).clamp(0, n as i32 - 1) as usize } else { n + ((x - px(6) - pinned_width(a) + a.scroll) / tab_width(a, c.right)).clamp(0, (a.tabs.len() - n) as i32 - 1) as usize }; if to != from { let tab = a.tabs.remove(from); a.tabs.insert(to, tab); a.at = to; a.drag = Some(to); a.dirty = true; moved = true; } }
                let c = n != a.hot || moved; a.hot = n; c });
            if now { if let Hit::Tab(i) = app(|a| a.hot) { let id = app(|a| a.tabs[i].id); later_in(80, move || if app(|a| matches!(a.hot, Hit::Tab(i) if a.tabs.get(i).is_some_and(|t| t.id == id && !t.home() && t.view.is_none()))) { app(|a| if let Some(t) = a.tabs.iter_mut().find(|t| t.id == id) { t.seen = Instant::now(); }); engine::wake(id); }); }
                redraw(); let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 }; let _ = TrackMouseEvent(&mut t); }
            return LRESULT(0);
        }
        WM_MOUSELEAVE => { app(|a| a.hot = Hit::None); redraw(); return LRESULT(0); }
        WM_LBUTTONDOWN => { match app(|a| hit(a, x, y, c.right)) { Hit::Tab(i) if w.0 & 8 != 0 => mark_tab(i, w.0 & 4 != 0), Hit::Tab(i) => { select(i); app(|a| a.drag = Some(i)); SetCapture(h); } Hit::Address => { if !app(|a| a.finding) { focus_address(); marks(); } } Hit::Menu => app(|a| a.skip = a.menu.is_some()), _ => {} } return LRESULT(0); }
        WM_LBUTTONUP => {
            if app(|a| a.drag.take()).is_some() { let _ = ReleaseCapture(); return LRESULT(0); }
            let id = app(|a| a.current().id);
            match app(|a| hit(a, x, y, c.right)) {
                Hit::Shut(i) => close(i), Hit::Sound(i) => mute(i), Hit::New => { new_tab(HOME, None, true, None); } Hit::Back => engine::travel(id, -1), Hit::Forward => engine::travel(id, 1), Hit::Reload => reload(false), Hit::Star => star(), Hit::Mark(i) => { let u = app(|a| a.shelf[i].0.url.clone()); if u.is_empty() { open_folder(i); } else if w.0 & 8 != 0 { new_tab(&u, None, false, None); } else { go(&u); } } Hit::More => own("web:bookmarks"), Hit::Down => bubble::toggle(), Hit::Retry => if let Some(u) = app(|a| { let at = a.at; let u = a.tabs[at].up.take()?; a.tabs[at].broken = None; a.loose.insert(panel::host(&u)); Some(u) }) { go(&u); } else { reload(true) }, Hit::Fresh => again(Again::Update), Hit::Menu => if !app(|a| std::mem::take(&mut a.skip)) { menu() },
                Hit::Min => pictured(move || { let _ = ShowWindow(h, SW_MINIMIZE); }), Hit::Max => { let _ = ShowWindow(h, if IsZoomed(h).as_bool() { SW_RESTORE } else { SW_MAXIMIZE }); } Hit::Exit => { let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)); } _ => {}
            }
            return LRESULT(0);
        }
        WM_CAPTURECHANGED => { app(|a| a.drag = None); }
        WM_MBUTTONUP => { if let Hit::Tab(i) | Hit::Shut(i) | Hit::Sound(i) = app(|a| hit(a, x, y, c.right)) { if !app(|a| a.tabs[i].pin) { close(i); } } else if let Hit::Mark(i) = app(|a| hit(a, x, y, c.right)) { let u = app(|a| a.shelf[i].0.url.clone()); if !u.is_empty() { new_tab(&u, None, false, None); } } return LRESULT(0); }
        WM_RBUTTONUP => { if let Hit::Tab(i) | Hit::Shut(i) | Hit::Sound(i) = app(|a| hit(a, x, y, c.right)) { tab_menu(i); } else if let Hit::Mark(i) = app(|a| hit(a, x, y, c.right)) { mark_menu(i); } return LRESULT(0); }
        WM_MOUSEWHEEL => { let (n, at) = app(|a| (a.tabs.len(), a.at)); let up = (w.0 >> 16) as i16 > 0; if up && at > 0 { select(at - 1) } else if !up && at + 1 < n { select(at + 1) } return LRESULT(0); }
        WM_COMMAND if (w.0 >> 16) as u32 == EN_CHANGE => { let e = app(|a| a.edit); if GetWindowTextLengthW(e) < 2 { let _ = InvalidateRect(Some(e), None, true); } if app(|a| a.finding) { let s = typed(e); let id = app(|a| { a.term = s.clone(); a.current().id }); engine::find(id, &s); return LRESULT(0); } let now = typed(e); if app(|a| a.typing && !a.pick.and_then(|i| a.hints.get(i)).is_some_and(|h| h.0 == now)) { if GetWindowTextLengthW(app(|a| a.edit)) == 0 { hide_list(); } else { suggest(); } let id = app(|a| a.current().id); engine::wake(id); } // the engine is up by the time the address is typed
            return LRESULT(0); }
        WM_CTLCOLOREDIT => { let (k, b) = app(|a| (a.look, a.box_brush)); let d = HDC(w.0 as _); SetTextColor(d, k.ink); SetBkColor(d, k.front); return LRESULT(b.0 as isize); }
        WM_TIMER if w.0 == 2 => { let now = Instant::now(); let due = app(|a| { let (due, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut a.soon).into_iter().partition(|s| s.0 <= now); a.soon = rest; due }); next_timer(); for f in due { let _w = enter(f.1); (f.2)(); } return LRESULT(0); }
        WM_PROVEN => { let f = app(|a| { if w.0 == 1 { a.proven = Some(Instant::now()); } a.wish.take() }); if w.0 == 1 { if let Some(f) = f { f(); } } return LRESULT(0); }
        WM_TIMER => {
            let off = app(|a| a.hidden); engine::rest(off); save(); check_logins(); if app(|a| a.said.is_some_and(|t| t.elapsed().as_secs() >= 4)) { app(|a| a.said = None); panel::tip("", false); }
            if let Some((_, n)) = app(|a| a.clip.take_if(|c| c.0.elapsed().as_secs() >= 60)) { use windows::Win32::System::DataExchange::*; if GetClipboardSequenceNumber() == n && OpenClipboard(Some(h)).is_ok() { let _ = EmptyClipboard(); let _ = CloseClipboard(); } }
            // Minimized with the engine gone: hand this program's own unused memory back too.
            if app(|a| { let t = off && a.env.is_none() && !a.trimmed; a.trimmed |= t; t }) { let _ = EmptyWorkingSet(GetCurrentProcess()); }
            return LRESULT(0);
        }
        WM_UPDATE if w.0 == 10 => { app(|a| a.getting = false); addons::put_in_place(true); engine::take_in(); if app(|a| std::mem::take(&mut a.more)) { get_addons(); } addon_news(); return LRESULT(0); }
        WM_UPDATE => {
            app(|a| a.fresh = addons::ready()); redraw(); if l.0 == 0 { return LRESULT(0); } let id = app(|a| a.current().id); if app(|a| a.current().url == "web:settings") { engine::go(id, "web:settings"); }
            match (w.0, app(|a| a.fresh.clone())) { (0, Some(v)) => if ask(&format!("Feather {v} is ready"), "Update now? Feather restarts and your tabs come back.", "Update now", "Later") { again(Again::Update); }, (1, _) => tell("You have the newest version."), (3, _) => tell("Feather has no download page yet, so there is nothing to check."), _ => tell("Could not check for updates. Is the internet working?") } return LRESULT(0);
        }
        WM_LATER => { run_later(); return LRESULT(0); }
        film::TELL => { film::heard(w.0, l.0); return LRESULT(0); }
        WM_COPYDATA => { let d = &*(l.0 as *const COPYDATASTRUCT); let s = if d.lpData.is_null() { vec![] } else { std::slice::from_raw_parts(d.lpData as *const u16, d.cbData as usize / 2).to_vec() }; if d.dwData == 3 || d.dwData == 4 { film::told(d.dwData, &String::from_utf16_lossy(&s)); return LRESULT(1); } if IsIconic(h).as_bool() { let _ = ShowWindow(h, SW_RESTORE); } let _ = SetForegroundWindow(h); let u = String::from_utf16_lossy(&s); let kept = if u.is_empty() { app(|a| std::mem::take(&mut a.kept)) } else { vec![] };
            if !kept.is_empty() { let (tabs, at) = app(|a| { let mut v: Vec<Tab> = kept.into_iter().map(|k| { a.next += 1; Tab { pin: k.2, ..Tab::new(a.next, &k.0, &k.1, true) } }).collect(); a.next += 1; v.push(Tab::new(a.next, HOME, "", false)); let n = v.len() - 1; (v, n) }); open_window(|| tabs, at, None); return LRESULT(1); }
            new_tab(&if u.is_empty() { HOME.to_string() } else { store::to_url(&u) }, None, true, None); return LRESULT(1); }
        WM_SETTINGCHANGE => look(),
        WM_DPICHANGED => { app(|a| a.dpi = (w.0 & 0xffff) as i32); DPI.store((w.0 & 0xffff) as i32, Ordering::Relaxed); fonts(); let r = &*(l.0 as *const RECT); let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE); layout(); return LRESULT(0); }
        WM_SYSCOMMAND if w.0 as u32 & 0xFFF0 == SC_MINIMIZE => { pictured(move || { let _ = ShowWindow(h, SW_MINIMIZE); }); return LRESULT(0); }
        WM_CLOSE => {
            if !app(|a| std::mem::take(&mut a.shut)) { pictured(move || { app(|a| a.shut = true); let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)); }); return LRESULT(0); }
            let last = app(|a| a.others.is_empty() || a.again.is_some());
            if app(|a| a.downs.iter().any(|d| d.open() && (last || a.tabs.iter().any(|t| t.id == d.tab)))) && !ask(if last { "Close Feather?" } else { "Close this window?" }, "A download is still running. Closing stops it.", "Close anyway", "Keep it open") { app(|a| a.again = None); return LRESULT(0); }
            fullscreen(false); if last { app(|a| a.dirty = true); save(); }
            for o in app(|a| if last { a.others.iter().map(|w| w.hwnd).collect() } else { vec![] }) { let _w = enter(o); leave(); } leave(); return LRESULT(0);
        }
        WM_ENDSESSION if w.0 != 0 => { app(|a| a.dirty = true); save(); if !app(|a| a.private) { let t = GetLocalTime(); backup::save(&format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay)); } }
        WM_DESTROY => { if app(|a| a.others.is_empty()) { PostQuitMessage(0); } return LRESULT(0); }
        _ => {}
    }
    DefWindowProcW(h, m, w, l)
}

// ---- more windows ----
/// The frame, its address box and the list under that.
fn frame(class: PCWSTR) -> Result<(HWND, HWND, HWND)> { unsafe {
    let me: HINSTANCE = GetModuleHandleW(None)?.into();
    let h = CreateWindowExW(WINDOW_EX_STYLE(0), class, w!("Feather"), WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, CW_USEDEFAULT, CW_USEDEFAULT, 1280, 860, None, None, Some(me), None)?;
    let edit = CreateWindowExW(WINDOW_EX_STYLE(0), w!("EDIT"), None, WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_AUTOHSCROLL as u32), 0, 0, 10, 10, Some(h), None, Some(me), None)?;
    Ok((h, edit, CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, w!("FeatherList"), None, WS_POPUP, 0, 0, 10, 10, Some(h), None, Some(me), None)?))
} }
/// Where the browser was last time, and whether it filled the screen.
fn last_place() -> Option<(RECT, bool)> {
    let s = std::fs::read_to_string(store::home().join("window.txt")).ok()?; let n: Vec<i32> = s.split_whitespace().filter_map(|n| n.parse().ok()).collect();
    (n.len() == 5 && n[2] - n[0] > 300 && n[3] - n[1] > 200 && !unsafe { MonitorFromPoint(POINT { x: n[0] + 60, y: n[1] + 10 }, MONITOR_DEFAULTTONULL) }.is_invalid()).then(|| (RECT { left: n[0], top: n[1], right: n[2], bottom: n[3] }, n[4] == 1))
}
/// Another window, with these tabs. `at`: a tab was dragged out to there; None: where the browser was last time. The tabs are asked for once the window is there.
fn open_window(tabs: impl FnOnce() -> Vec<Tab>, at: usize, place: Option<RECT>) -> Option<HWND> { unsafe {
    let mut name = [0u16; 64]; GetClassNameW(app(|a| a.hwnd), &mut name); let (h, edit, list) = frame(PCWSTR(name.as_ptr())).ok()?; let tabs = tabs(); let (to, big) = place.map(|r| (Some(r), false)).unwrap_or_else(|| last_place().map_or((None, false), |p| (Some(p.0), p.1)));
    if let Some(r) = to { let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE); }
    app(|a| { let nth = a.others.iter().map(|w| w.nth).chain([a.nth]).max().unwrap_or(0) + 1; a.dirty = true; a.others.push(Win { hwnd: h, edit, list, tabs, at, nth, torn: place.is_some(), dpi: GetDpiForWindow(h) as i32, ..Default::default() }); });
    let _ = SetWindowSubclass(edit, Some(edit_proc), 1, 0); let _w = enter(h); look(); fonts(); SetTimer(Some(h), 1, 2000, None);
    if let Some(v) = app(|a| a.current().view.clone()) { let _ = v.ctl.SetParentWindow(h); }
    let _ = SetWindowPos(h, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_FRAMECHANGED); let _ = ShowWindow(h, if big { SW_SHOWMAXIMIZED } else { SW_SHOW }); let _ = SetForegroundWindow(h); select(at); Some(h)
} }
/// The dragged tab left the row of tabs: it gets a window of its own, which hangs on the mouse until it is let go.
fn tear() { unsafe {
    let (h, n) = app(|a| (a.hwnd, a.tabs.len())); let Some(i) = app(|a| a.drag.take()).filter(|i| *i < n) else { return }; let _ = ReleaseCapture();
    let (from, big) = (MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), IsZoomed(h).as_bool()); let mut to = h;
    if n > 1 {
        let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() }; let _ = GetWindowPlacement(h, &mut p); let r = p.rcNormalPosition; let mut c = POINT::default(); let _ = GetCursorPos(&mut c); let (x, y) = (c.x - px(70), c.y - px(TABS / 2));
        let take = || { let (t, at) = app(|a| { let t = a.tabs.remove(i); a.at = i.min(a.tabs.len() - 1); (t, a.at) }); select(at); vec![t] };
        let Some(new) = open_window(take, 0, Some(RECT { left: x, top: y, right: x + r.right - r.left, bottom: y + r.bottom - r.top })) else { return }; to = new; redraw();
    }
    let _w = enter(to); later(Later::Do(Box::new(move || {
        if GetKeyState(VK_LBUTTON.0 as i32) < 0 { let _ = SetForegroundWindow(to); SendMessageW(to, WM_SYSCOMMAND, Some(WPARAM((SC_MOVE | HTCAPTION) as usize)), None); } // Windows moves it, and is back when the button is up
        dropped(to, from, big);
    })));
} }
/// The window that hung on the mouse is let go: over another one's tabs its tab joins them; on another screen it fills that or at least fits.
fn dropped(h: HWND, from: HMONITOR, big: bool) { unsafe {
    if app(|a| a.hwnd) != h { return; } // closed meanwhile
    let mut p = POINT::default(); let _ = GetCursorPos(&mut p);
    if let Some(o) = row_at(h, p).filter(|_| app(|a| a.tabs.len() == 1)) {
        let (t, torn) = app(|a| { a.next += 1; let empty = Tab::new(a.next, HOME, "", false); (std::mem::replace(&mut a.tabs[0], empty), a.torn) });
        { let Some(_w) = enter(o) else { return }; let mut r = RECT::default(); let _ = GetClientRect(o, &mut r); let _ = ScreenToClient(o, &mut p); if let Some(v) = &t.view { let _ = v.ctl.SetParentWindow(o); }
          let i = app(|a| { let n = pins(a); let i = (0..a.tabs.len()).filter(|i| { let b = tab_box(a, *i, r.right); (b.left + b.right) / 2 < p.x }).count(); let i = if t.pin { i.min(n) } else { i.max(n) }; a.tabs.insert(i, t); if i <= a.at { a.at += 1; } a.torn &= torn; i }); select(i); let _ = SetForegroundWindow(o); }
        app(|a| a.torn = true); return leave();
    }
    let to = MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST); if to == from || IsZoomed(h).as_bool() { return; } if big { let _ = ShowWindow(h, SW_MAXIMIZE); return; }
    let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() }; let _ = GetMonitorInfoW(to, &mut m); let mut r = RECT::default(); let _ = GetWindowRect(h, &mut r); let s = m.rcWork; let (w, t) = ((r.right - r.left).min(s.right - s.left), (r.bottom - r.top).min(s.bottom - s.top));
    let _ = SetWindowPos(h, None, r.left.clamp(s.left, s.right - w), r.top.clamp(s.top, s.bottom - t), w, t, SWP_NOZORDER | SWP_NOACTIVATE);
} }
/// Our window whose row of tabs is at that place, if it is the first thing to see there under `h`.
fn row_at(h: HWND, p: POINT) -> Option<HWND> { unsafe {
    let mut o = h; loop {
        o = GetWindow(o, GW_HWNDNEXT).ok()?; let mut r = RECT::default(); let _ = GetWindowRect(o, &mut r); let (mut off, clear) = (0u32, GetWindowLongPtrW(o, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT.0 != 0); let _ = DwmGetWindowAttribute(o, DWMWA_CLOAKED, &mut off as *mut _ as _, 4);
        if !IsWindowVisible(o).as_bool() || IsIconic(o).as_bool() || off != 0 || clear || !inside(&r, p.x, p.y) { continue; }
        let mut q = p; let _ = ScreenToClient(o, &mut q); return (q.y < px(TABS) && app(|a| a.others.iter().any(|w| w.hwnd == o && w.full.is_none()))).then_some(o);
    }
} }
/// The window at work goes, and the program with the last one. A window from a dragged tab takes its tabs along; those of the first one are kept for the next start.
fn leave() { unsafe {
    let (h, torn, last) = app(|a| (a.hwnd, a.torn, a.others.is_empty())); let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    if !torn && !app(|a| a.private) && GetWindowPlacement(h, &mut p).is_ok() { let r = p.rcNormalPosition; let _ = std::fs::write(store::home().join("window.txt"), format!("{} {} {} {} {}", r.left, r.top, r.right, r.bottom, (p.showCmd == SW_SHOWMAXIMIZED.0 as u32) as u8)); }
    bubble::hide(); photo::hide(None); engine::drop_spare(0); let held = app(|a| (a.others.first().map(|w| w.hwnd), if last { std::mem::take(&mut a.loads) } else { a.loads.clone() })); for (_, v) in &held.1 { let _ = match held.0 { Some(o) => v.ctl.SetParentWindow(o), None => v.ctl.Close() }; } drop(held); let gone = app(|a| (a.tabs.iter_mut().filter_map(|t| t.view.take()).collect::<Vec<_>>(), a.veil.take(), if last { a.env.take() } else { None })); for v in gone.0.iter().chain(gone.1.iter().filter(|v| v.close).map(|v| &v.view)) { let _ = v.ctl.Close(); } drop(gone); let _ = DestroyWindow(h); if last { return; }
    let w = app(|a| { let mut w = a.others.remove(0); swap(a, &mut w); let t: Vec<_> = w.tabs.iter().filter(|t| t.url != HOME && t.url != WELCOME).collect(); if torn { a.closed.extend(t.iter().map(|t| (t.url.clone(), t.title.clone()))); let n = a.closed.len().saturating_sub(30); a.closed.drain(..n); } else { a.kept.extend(t.iter().map(|t| (t.url.clone(), t.title.clone(), t.pin))); } a.dirty = true; a.getting = false; w });
    for f in [w.font, w.icons, w.small, w.small_icons, w.row, w.note, w.big, w.mid, w.glass, w.head] { let _ = DeleteObject(f.into()); } drop(w);
    for _ in 0..app(|a| a.later.len()) { let _ = PostMessageW(Some(app(|a| a.hwnd)), WM_LATER, WPARAM(0), LPARAM(0)); } next_timer(); engine::quit_if_unused(); // what waited for the closed window goes on here
    if app(|a| a.again.is_none()) { save(); photo::tidy(false); }
} }

/// This browser was called Wraith until 0.6. Both use the same data, so the old one must be closed first.
fn old_name() { unsafe { while [w!("Wraith"), w!("WraithPrivate")].iter().any(|c| FindWindowW(*c, None).is_ok()) {
    if MessageBoxW(None, w!("Wraith is now called Feather.\n\nClose the old Wraith window, then press Retry. Your tabs, logins and bookmarks stay."), w!("Feather"), MB_RETRYCANCEL | MB_ICONINFORMATION) != IDRETRY { std::process::exit(0); }
} } }

fn main() -> Result<()> { unsafe {
    // Libraries only come from Windows and our own folder, never from where a file happens to be opened.
    { use windows::Win32::System::LibraryLoader::*; let _ = SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_DEFAULT_DIRS); let _ = SetDllDirectoryW(w!("")); }
    let mut args: Vec<String> = std::env::args().skip(1).collect(); if args.first().is_some_and(|a| a == "--update-addons") { addons::update(); return Ok(()); }
    if args.first().is_some_and(|a| a == "--film") { film::run(&args[1..]); return Ok(()); }
    if args.first().is_some_and(|a| a == "--update") { std::process::exit(addons::update_self()); }
    let private = args.first().is_some_and(|a| a == "--private"); if private { args.remove(0); }
    let url = args.into_iter().next().unwrap_or_default(); let home = store::home(); if std::env::var_os("FEATHER_DATA").is_none() { old_name(); } let _ = std::fs::create_dir_all(&home);
    let first = !private && ["settings.txt", "session.txt", "history.txt"].iter().all(|f| !home.join(f).exists());
    let class = HSTRING::from(format!("Feather{}{}", if private { "Private" } else { "" }, if std::env::var_os("FEATHER_DATA").is_some() { home.file_name().unwrap_or_default().to_string_lossy() } else { "".into() })); // tests run beside the real one
    if let Ok(old) = FindWindowW(&class, None) { let s = wide(&url); let d = COPYDATASTRUCT { dwData: 1, cbData: (s.len() * 2) as u32, lpData: s.as_ptr() as _ }; let _ = AllowSetForegroundWindow(ASFW_ANY); SendMessageW(old, WM_COPYDATA, None, Some(LPARAM(&d as *const _ as isize))); return Ok(()); }
    CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?; let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let me: HINSTANCE = GetModuleHandleW(None)?.into(); let cursor = LoadCursorW(None, IDC_ARROW)?;
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(window_proc), hInstance: me, lpszClassName: PCWSTR(class.as_ptr()), hCursor: cursor, hIcon: LoadIconW(Some(me), PCWSTR(1 as _)).unwrap_or_default(), ..Default::default() });
    panel::register(me, cursor);
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(list_proc), hInstance: me, lpszClassName: w!("FeatherList"), hCursor: cursor, style: CS_DROPSHADOW, ..Default::default() });
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(bubble::proc), hInstance: me, lpszClassName: w!("FeatherDowns"), hCursor: cursor, style: CS_DROPSHADOW, ..Default::default() });
    let (h, edit, list) = frame(PCWSTR(class.as_ptr()))?; let dpi = GetDpiForWindow(h) as i32; DPI.store(dpi, Ordering::Relaxed);
    APP.with(|a| *a.borrow_mut() = Some(App { others: vec![], dpi, nth: 0, torn: false, cover: None, kept: vec![], hwnd: h, edit, amend: Default::default(), list, tabs: vec![], at: 0, next: 0, mark: 0, loose: Default::default(), shelf: vec![], closed: vec![], env: None, starting: false, extended: false, adding: 0, held: vec![], bubble: None, getting: false, more: false, zoom: engine::zooms(&store::read("zoom.txt")), trouble: None, dirty: false, hidden: false, typing: false, hot: Hit::None, drag: None, scroll: 0, later: vec![], full: None, starred: false,
        font: HFONT::default(), icons: HFONT::default(), small: HFONT::default(), small_icons: HFONT::default(), row: HFONT::default(), note: HFONT::default(), box_brush: HBRUSH::default(), look: settings::THEMES[0].1, hints: vec![], roll: 0, pick: None, past: vec![], trimmed: false, private, prefs: settings::Prefs::load(), key: addons::random(), sent: None, high: 0, big: HFONT::default(), mid: HFONT::default(), glass: HFONT::default(), head: HFONT::default(), menu: None, cards: vec![], offer: None, tip: String::new(), tipper: HWND::default(), said: None, sites: HashMap::new(), downs: if private { vec![] } else { load_downs() }, loads: vec![], skip: false,
        finding: false, term: String::new(), found: (0, 0), proven: None, wish: None, clip: None, soon: vec![], paper: None, sizing: false, veil: None, shut: false, again: None, fresh: if private { None } else { addons::ready() } }));
    let _ = SetWindowSubclass(edit, Some(edit_proc), 1, 0);
    if first { app(|a| { a.prefs.setup = 1; a.prefs.save(); }); }
    let setup = !private && app(|a| a.prefs.setup) > 0; let start = if setup { WELCOME } else { HOME };
    // The tabs of last time come back asleep; only the one that was open wakes up.
    let (pages, at) = if private { (vec![], 0) } else { store::session() };
    // The start page greets; the tabs of last time wait beside it.
    let any = !pages.is_empty(); let mut pages = pages; pages.retain(|p| p.url != HOME && p.url != WELCOME); if any && url.is_empty() { pages.push(store::Page { url: start.into(), title: String::new() }); }
    let any = !pages.is_empty(); let at = if url.is_empty() { pages.len().saturating_sub(1) } else { at.min(pages.len().saturating_sub(1)) };
    app(|a| { for p in pages { a.next += 1; let t = p.title.strip_suffix(store::PIN); a.tabs.push(Tab { pin: t.is_some(), ..Tab::new(a.next, &p.url, t.unwrap_or(&p.title), true) }); } a.at = at; });
    if !any { app(|a| { a.next = 1; a.tabs.push(Tab::new(1, &if url.is_empty() { start.into() } else { store::to_url(&url) }, "", false)); }); }
    apply();
    let mut big = false;
    if let Some((r, b)) = last_place() { let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER); big = b; }
    let _ = SetWindowPos(h, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED);
    let _ = ShowWindow(h, if big { SW_SHOWMAXIMIZED } else { SW_SHOW }); let _ = SetForegroundWindow(h);
    if any && !url.is_empty() { new_tab(&store::to_url(&url), None, true, None); } else { select(app(|a| a.at)); if app(|a| a.home()) { focus_address(); } }
    if setup && !url.is_empty() { new_tab(WELCOME, None, true, None); }
    SetTimer(Some(h), 1, 2000, None); photo::tidy(false);
    if !private { if let Some(n) = addons::news().filter(|_| !setup) { later_in(500, move || { panel::news(concat!("Feather ", env!("CARGO_PKG_VERSION"), " is here!"), n); }); } }
    if !private { if let Ok(me) = std::env::current_exe() { let _ = std::fs::remove_file(me.with_extension("old")); } if setup { get_addons(); } else if addons::update_daily() { look_for_update(false); } }
    panel::pump(|| false);
    if !private {
        let t = GetLocalTime(); backup::save(&format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay));
        // The place of the program is asked for first: once renamed, Windows gives the old one's.
        if let (Some(what), Ok(me)) = (app(|a| a.again.take()), std::env::current_exe()) { match what { Again::Update => { let _ = addons::install(); } Again::Restore(d) => { let _ = backup::restore(&d); } } if let Ok(new) = std::process::Command::new(me).spawn() { let _ = AllowSetForegroundWindow(new.id()); } } // another program is in front by now; the click that asked for this was ours, so we may pass the place on
    }
    Ok(())
} }
