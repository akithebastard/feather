//! The downloads, in a list as big as Firefox's, under their button: opens when one starts or ends, and on a click. The window exists only while it shows.
use crate::*;
use windows::Win32::{Graphics::Gdi::*, Globalization::{GetDateFormatEx, GetTimeFormatEx, TIME_NOSECONDS, ENUM_DATE_FORMATS_FLAGS}, Storage::FileSystem::FILE_ATTRIBUTE_NORMAL, System::{SystemInformation::GetSystemTimeAsFileTime, Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime}}};

pub struct Bubble { hwnd: HWND, /** The window in front when it was opened; another one closes it. */ front: HWND, /** Goes away by itself then; without it, on the next click elsewhere. */ until: Option<Instant>, /** Row and button under the mouse; button 2 is the row itself. */ hot: Option<(usize, usize)>, /** Windows' pictures of the files, by number and whether the file is there. */ icons: Vec<(u64, bool, HICON)> }
const WIDE: i32 = 444; const TOP: i32 = 7; const ROW: i32 = 66; const END: i32 = 46;

fn size(n: i64) -> String { let (mut x, mut u) = (n.max(0) as f64, 0); while x >= 1000.0 && u < 4 { x /= 1024.0; u += 1; } format!("{x:.*} {}", (u > 1 && x < 100.0) as usize, ["B", "KB", "MB", "GB", "TB"][u]) }
/// How long the rest takes. Below a kilobyte a second it stands still, and no time would be true.
fn left(rest: i64, speed: f64) -> Option<String> { if rest <= 0 || speed < 1024.0 { return None; } let t = (rest as f64 / speed).ceil() as i64; Some(if t >= 5400 { format!("{} h", (t + 1800) / 3600) } else if t > 90 { format!("{} min", (t + 30) / 60) } else { format!("{t} s") }) }
pub fn status(d: &Down) -> String {
    let got = if d.all > 0 { format!("{} of {}", size(d.size), size(d.all)) } else { size(d.size) };
    match d.state {
        0 if d.full() && d.end > 1 => "Unknown file. Click to keep or delete it".into(), 0 if d.full() => format!("{}  ·  checking if it is safe", size(d.size)),
        0 => { let mut s = got; if d.speed > 0.0 { s += &format!("  ·  {}/s", size(d.speed as i64)); if let Some(t) = left(d.all - d.size, d.speed) { s += &format!("  ·  {t} left"); } } s }
        1 if std::path::Path::new(&d.path).exists() => format!("Done {}", clock(d.end)), 1 => "Moved or deleted".into(), 3 => "Cancelled".into(), 4 => format!("Paused  ·  {got}"), 5 => "Cut off  ·  goes on by itself".into(), _ => "Did not finish".into() }
}
pub fn now() -> u64 { let t = unsafe { GetSystemTimeAsFileTime() }; (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64 }
/// The time as Windows is set to show it, with the day in front unless it was today.
fn clock(t: u64) -> String { unsafe {
    if t == 0 { return String::new(); } let local = |t: u64| { let (mut a, mut b) = (SYSTEMTIME::default(), SYSTEMTIME::default()); let _ = FileTimeToSystemTime(&FILETIME { dwLowDateTime: t as u32, dwHighDateTime: (t >> 32) as u32 }, &mut a); let _ = SystemTimeToTzSpecificLocalTime(None, &a, &mut b); b };
    let (a, b) = (local(t), local(now())); let mut s = [0u16; 40]; let n = GetTimeFormatEx(PCWSTR::null(), TIME_NOSECONDS, Some(&a), PCWSTR::null(), Some(&mut s)); let time = String::from_utf16_lossy(&s[..(n - 1).max(0) as usize]);
    if (a.wYear, a.wMonth, a.wDay) == (b.wYear, b.wMonth, b.wDay) { return time; } let n = GetDateFormatEx(w!("en-GB"), ENUM_DATE_FORMATS_FLAGS(0), Some(&a), w!("d MMM"), Some(&mut s), PCWSTR::null()); format!("{}, {time}", String::from_utf16_lossy(&s[..(n - 1).max(0) as usize]))
} }
/// The picture Windows shows for such a file, or the program's own once it is there.
fn picture(path: &str, there: bool) -> HICON { let mut i = SHFILEINFOW::default(); unsafe { SHGetFileInfoW(&HSTRING::from(if there { path } else { name_of(path) }), FILE_ATTRIBUTE_NORMAL, Some(&mut i), size_of::<SHFILEINFOW>() as u32, SHGFI_ICON | SHGFI_LARGEICON | if there { SHGFI_FLAGS(0) } else { SHGFI_USEFILEATTRIBUTES }); } i.hIcon }
/// What the two buttons of a row do, with their pictures.
fn buttons(d: &Down) -> [(&'static str, &'static str); 2] { match d.state { 0 if d.full() => [("dl-keep", "\u{E7BA}"), ("dl-stop", "\u{E711}")], 0 => [("dl-pause", "\u{E769}"), ("dl-stop", "\u{E711}")], 4 | 5 => [("dl-go", "\u{E768}"), ("dl-stop", "\u{E711}")], 1 if std::path::Path::new(&d.path).exists() => [("dl-show", "\u{E838}"), ("dl-drop", "\u{E711}")], _ => [("dl-again", "\u{E72C}"), ("dl-drop", "\u{E711}")] } }
/// The ones shown: those still going first, then the newest.
fn shown(a: &App) -> Vec<&Down> { let mut v: Vec<&Down> = a.downs.iter().collect(); v.sort_by_key(|d| (!d.open(), std::cmp::Reverse(d.id))); v.truncate(4); v }
fn button(row: usize, i: usize, w: i32) -> RECT { let (x, y) = (w - px(84) + px(36) * i as i32, px(TOP + ROW * row as i32 + 16)); RECT { left: x, top: y, right: x + px(34), bottom: y + px(34) } }
fn hit(a: &App, l: LPARAM, w: i32) -> Option<(usize, usize)> {
    let (x, y) = (l.0 as i16 as i32, (l.0 >> 16) as i16 as i32); let n = shown(a).len(); if y >= px(TOP + ROW * n as i32) { return Some((n, 2)); } if y < px(TOP) { return None; }
    let row = ((y - px(TOP)) / px(ROW)) as usize; Some((row, (0..2).find(|i| inside(&button(row, *i, w), x, y)).unwrap_or(2)))
}
/// Asks the engine how far the running ones are.
pub fn measure() { app(|a| for d in a.downs.iter_mut().filter(|d| d.state == 0) { if let Some(o) = &d.op { let (mut n, mut all) = (0, 0); unsafe { let _ = o.BytesReceived(&mut n); let _ = o.TotalBytesToReceive(&mut all); }
    let t = d.at.elapsed().as_secs_f64(); if t > 0.2 { let now = (n - d.was).max(0) as f64 / t; d.speed = if d.speed > 0.0 { d.speed * 0.7 + now * 0.3 } else { now }; d.was = n; d.at = Instant::now(); } d.size = n; d.all = all; } }); }
/// Opens it, or brings it up to date. `brief`: on its own account, so it leaves again.
pub fn show(brief: bool) { unsafe {
    let Some((owner, n, old)) = app(|a| (!a.hidden && a.full.is_none() && !(brief && a.current().url == "web:downloads")).then(|| (a.hwnd, shown(a).len(), a.bubble.as_ref().map(|b| b.hwnd)))) else { return };
    let h = match old { Some(h) => h, None => { let Some(h) = panel::make(w!("FeatherDowns"), "", 10, 10) else { return }; panel::soften(h); SetTimer(Some(h), 1, 250, None); GetAsyncKeyState(VK_LBUTTON.0 as i32); app(|a| a.bubble = Some(Bubble { hwnd: h, front: GetForegroundWindow(), until: None, hot: None, icons: vec![] })); h } };
    app(|a| if let Some(b) = &mut a.bubble { if !brief { b.until = None; b.front = GetForegroundWindow(); } else if old.is_none() || b.until.is_some() { b.until = Some(Instant::now() + std::time::Duration::from_secs(5)); } });
    let need: Vec<(u64, bool, String)> = app(|a| { let have = a.bubble.as_ref().map_or(&[][..], |b| &b.icons); shown(a).iter().map(|d| (d.id, d.state == 1 && std::path::Path::new(&d.path).exists(), d.path.clone())).filter(|n| !have.iter().any(|h| (h.0, h.1) == (n.0, n.1))).collect() });
    for (id, there, path) in need { let i = picture(&path, there); app(|a| if let Some(b) = &mut a.bubble { b.icons.push((id, there, i)); }); }
    measure(); let mut r = RECT::default(); let _ = GetClientRect(owner, &mut r); let w = px(WIDE).min(r.right - px(16)); let mut p = POINT { x: r.right - w - px(8), y: px(TABS + BAR - 2) }; let _ = ClientToScreen(owner, &mut p);
    let _ = SetWindowPos(h, Some(HWND_TOP), p.x, p.y, w, px(TOP + ROW * n as i32 + END), SWP_NOACTIVATE | SWP_SHOWWINDOW); let _ = InvalidateRect(Some(h), None, false);
} }
/// After something changed: new rows, if it shows at all.
pub fn refresh() { if let Some(brief) = app(|a| a.bubble.as_ref().map(|b| b.until.is_some())) { show(brief); } }
pub fn hide() { if let Some(b) = app(|a| a.bubble.take()) { unsafe { let _ = DestroyWindow(b.hwnd); for i in b.icons { let _ = DestroyIcon(i.2); } } } }
pub fn toggle() { if app(|a| a.bubble.is_some()) { hide() } else { show(false) } }
fn act(what: &str, id: u64) { down_do(what, id); if what == "dl-open" || what == "dl-show" || what == "dl-keep" || app(|a| a.downs.is_empty()) { hide(); } else { refresh(); } }
/// The right-click menu of a row: its two buttons in words.
fn menu(id: u64) {
    let now = || app(|a| a.downs.iter().find(|d| d.id == id).map(buttons)); let Some(all) = now() else { return }; let mut p = POINT::default(); unsafe { let _ = GetCursorPos(&mut p); }
    let word = |k: &str| match k { "dl-pause" => "Pause", "dl-keep" => "Keep or delete", "dl-go" => "Continue", "dl-stop" => "Cancel", "dl-show" => "Show in folder", "dl-again" => "Download again", _ => "Remove from list" };
    let i = popup(&all.iter().enumerate().map(|(i, b)| (i + 1, format!("{}{}", b.1, word(b.0)))).collect::<Vec<_>>(), p); unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32); } // the click was the menu's, so it does not close the list
    // It may have ended while the menu was open.
    if let Some(b) = i.checked_sub(1).map(|i| all[i].0).filter(|b| now().is_some_and(|n| n.iter().any(|x| x.0 == *b))) { act(b, id); }
}

pub unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let _w = enter(h);
    let mut r = RECT::default(); let _ = GetClientRect(h, &mut r);
    match m {
        WM_PAINT => panel::draw(h, |a, cv, r| {
            let (k, hot) = (&a.look, a.bubble.as_ref().and_then(|b| b.hot)); let n = shown(a).len();
            for (i, d) in shown(a).into_iter().enumerate() {
                let y = px(TOP + ROW * i as i32); let b = button(i, 0, r.right); if hot.is_some_and(|x| x.0 == i) { cv.round(&RECT { left: px(7), top: y, right: r.right - px(7), bottom: y + px(ROW - 2) }, px(8), k.field); }
                if let Some(p) = a.bubble.as_ref().and_then(|b| b.icons.iter().rev().find(|p| p.0 == d.id)) { let _ = GdiFlush(); let _ = DrawIconEx(cv.dc, px(17), y + px(16), p.2, px(32), px(32), 0, None, DI_NORMAL); }
                let (live, left, right) = (d.open(), px(60), b.left - px(10)); let line = |top: i32, s: &str, c, f| text(cv.dc, RECT { left, top: y + px(top), right, bottom: y + px(top + 18) }, s, c, f, DT_LEFT);
                line(if live { 7 } else { 14 }, name_of(&d.path), k.ink, a.row); line(if live { 38 } else { 32 }, &status(d), k.soft, a.note);
                if live { let bar = RECT { left, top: y + px(29), right, bottom: y + px(35) }; cv.round(&bar, px(3), k.hot); let part = if d.all > 0 { (d.size as f64 / d.all as f64).clamp(0.0, 1.0) } else { 0.3 }; let long = ((right - left) as f64 * part) as i32; if long >= px(6) { cv.round(&RECT { right: left + long, ..bar }, px(3), if d.state == 0 { k.mark } else { k.soft }); } }
                for (j, x) in buttons(d).iter().enumerate() { let q = button(i, j, r.right); if hot == Some((i, j)) { cv.round(&q, px(8), k.hot); } text(cv.dc, q, x.1, if hot == Some((i, j)) { k.ink } else { k.soft }, a.icons, DT_CENTER); }
            }
            let y = px(TOP + ROW * n as i32 + 3); fill(cv.dc, &RECT { left: 0, top: y, right: r.right, bottom: y + 1 }, k.hot); let q = RECT { left: px(7), top: y + px(5), right: r.right - px(7), bottom: r.bottom - px(6) }; if hot == Some((n, 2)) { cv.round(&q, px(8), k.field); } text(cv.dc, q, "Show all downloads", k.ink, a.row, DT_CENTER);
        }),
        WM_MOUSEMOVE => { if app(|a| { let x = hit(a, l, r.right); a.bubble.as_mut().is_some_and(|b| std::mem::replace(&mut b.hot, x) != x) }) { let _ = InvalidateRect(Some(h), None, false); } let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 }; let _ = TrackMouseEvent(&mut t); }
        WM_MOUSELEAVE => { app(|a| if let Some(b) = &mut a.bubble { b.hot = None }); let _ = InvalidateRect(Some(h), None, false); }
        WM_LBUTTONUP => {
            let Some((what, id)) = app(|a| { let (row, b) = hit(a, l, r.right)?; Some(shown(a).get(row).map_or(("all", 0), |d| (if b < 2 { buttons(d)[b].0 } else if d.state == 1 { "dl-open" } else if d.full() { "dl-keep" } else { "" }, d.id))) }) else { return LRESULT(0) };
            match what { "" => {} "all" => later(Later::Do(Box::new(|| { hide(); own("web:downloads"); }))), _ => later(Later::Do(Box::new(move || act(what, id)))) }
        }
        WM_RBUTTONUP => if let Some(id) = app(|a| { let (row, _) = hit(a, l, r.right)?; shown(a).get(row).map(|d| d.id) }) { later(Later::Do(Box::new(move || menu(id)))); },
        WM_TIMER => {
            let mut p = POINT::default(); let _ = GetCursorPos(&mut p); let mut f = RECT::default(); let _ = GetWindowRect(h, &mut f); let over = inside(&f, p.x, p.y) || app(|a| a.menu.is_some());
            let Some((owner, front, until)) = app(|a| a.bubble.as_ref().map(|b| (a.hwnd, b.front, b.until))) else { return LRESULT(0) }; let key = GetAsyncKeyState(VK_LBUTTON.0 as i32); let mut c = RECT::default(); let _ = GetClientRect(owner, &mut c); let mut q = p; let _ = ScreenToClient(owner, &mut q);
            let gone = match until { Some(_) if over => { app(|a| if let Some(b) = &mut a.bubble { b.until = Some(Instant::now() + std::time::Duration::from_secs(2)); }); false } Some(t) => Instant::now() > t, None => (key != 0 && !over && !inside(&place(Hit::Down, c.right), q.x, q.y)) || GetForegroundWindow() != front };
            if gone { later(Later::Do(Box::new(hide))); } else if app(|a| a.downs.iter().any(|d| d.state == 0)) { measure(); let _ = InvalidateRect(Some(h), None, false); }
        }
        _ => return DefWindowProcW(h, m, w, l),
    } LRESULT(0)
}
#[cfg(test)]
mod tests { #[test] fn time_left() { assert_eq!([(1 << 27, 1e-9), (0, 5e6), (1 << 20, 1e6), (1 << 27, 5e5), (1 << 33, 1e6)].map(|x| super::left(x.0, x.1)), [None, None, Some("2 s".into()), Some("4 min".into()), Some("2 h".into())]); }
    #[test] fn sizes() { assert_eq!([0, 999, 2048, 356_515_840, 1_288_490_189].map(super::size), ["0 B", "999 B", "2 KB", "340 MB", "1.2 GB"]); }
    #[test] fn times() { let t = super::now(); assert!(super::clock(t).contains(':') && !super::clock(t).contains(',')); assert!(super::clock(t - 2 * 864_000_000_000).contains(", ")); assert_eq!(super::clock(0), ""); } }
