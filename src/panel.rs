//! The small windows over the page: menus, questions, the list under a field, hints. Drawn in the browser's own colours.
use crate::*;
use windows::Win32::Graphics::Gdi::*;

pub struct Menu { hwnd: HWND, items: Vec<(usize, String)>, pick: Option<usize>, done: Option<usize>, front: HWND }
pub struct Card { hwnd: HWND, title: String, say: String, boxes: Vec<(String, HWND)>, buttons: Vec<String>, at: usize, ring: bool, hot: Option<usize>, done: Option<usize>, side: bool, /** The big box with the patch notes, and how far it is rolled. */ roll: Option<i32>, /** Where it is gliding to, and since when. */ to: i32, glide: Option<std::time::Instant>, /** The notes' lines, top and height each, for one width; measuring all of them for every picture is slow. */ plan: std::cell::RefCell<(i32, Vec<(i32, i32)>)>, /** The bar is being dragged: where the mouse holds it. */ grip: Option<i32> }

/// Handles messages until `done`; false when the program is ending.
pub fn pump(done: impl Fn() -> bool) -> bool { unsafe {
    let mut m = MSG::default();
    while !done() {
        if !GetMessageW(&mut m, None, 0, 0).as_bool() { PostQuitMessage(m.wParam.0 as i32); return false; }
        let at = enter(m.hwnd); if (m.message == WM_KEYDOWN || m.message == WM_SYSKEYDOWN) && (card_key(m.hwnd, m.wParam.0 as u32) || shortcut(m.wParam.0 as u32, true)) { continue; }
        if m.message == WM_CHAR && matches!(m.wParam.0, 9 | 13 | 27) && app(|a| a.cards.iter().any(|c| c.boxes.iter().any(|b| b.1 == m.hwnd))) { continue; }
        drop(at); let _ = TranslateMessage(&m); DispatchMessageW(&m);
    } true
} }
pub fn width(s: &str, f: HFONT) -> i32 { unsafe { let d = GetDC(None); let old = SelectObject(d, f.into()); let mut z = SIZE::default(); let _ = GetTextExtentPoint32W(d, &wide(s), &mut z); SelectObject(d, old); ReleaseDC(None, d); z.cx } }
/// Text over several lines; without `c` it is only measured. Returns its height.
fn lines(d: HDC, r: RECT, s: &str, c: Option<COLORREF>, f: HFONT) -> i32 { unsafe { let old = SelectObject(d, f.into()); let mut r = r; if let Some(c) = c { SetTextColor(d, c); SetBkMode(d, TRANSPARENT); } let h = DrawTextW(d, &mut wide(s), &mut r, DT_WORDBREAK | DT_NOPREFIX | if c.is_none() { DT_CALCRECT } else { DT_END_ELLIPSIS }); SelectObject(d, old); h } }
pub fn on(c: COLORREF) -> COLORREF { if (c.0 & 255) * 3 + (c.0 >> 8 & 255) * 6 + (c.0 >> 16 & 255) > 1400 { rgb(0x101012) } else { rgb(0xffffff) } }
pub fn soften(h: HWND) { unsafe { let _ = DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, &DWMWCP_ROUND as *const _ as _, 4); let line = app(|a| a.look.hot); let _ = DwmSetWindowAttribute(h, DWMWA_BORDER_COLOR, &line as *const _ as _, 4); } }
/// Paints a whole window from a picture in memory, so nothing blinks.
pub fn draw(h: HWND, f: impl FnOnce(&App, &Canvas, RECT)) { unsafe {
    let mut p = PAINTSTRUCT::default(); let to = BeginPaint(h, &mut p); let mut r = RECT::default(); let _ = GetClientRect(h, &mut r);
    if r.right > 0 && r.bottom > 0 { if let Some(cv) = Canvas::new(to, r.right, r.bottom) { app(|a| { fill(cv.dc, &r, a.look.front); f(a, &cv, r) }); let _ = BitBlt(to, 0, 0, r.right, r.bottom, Some(cv.dc), 0, 0, SRCCOPY); } } let _ = EndPaint(h, &p);
} }
pub fn make(class: PCWSTR, name: &str, w: i32, h: i32) -> Option<HWND> { unsafe { let owner = app(|a| a.hwnd); CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, class, &HSTRING::from(name), WS_POPUP | WS_CLIPCHILDREN, 0, 0, w, h, Some(owner), None, GetModuleHandleW(None).ok().map(Into::into), None).ok() } }
pub fn register(me: HINSTANCE, cursor: HCURSOR) { unsafe { for (name, f) in [(w!("FeatherMenu"), menu_proc as unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT), (w!("FeatherCard"), card_proc), (w!("FeatherTip"), tip_proc)] { RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(f), hInstance: me, lpszClassName: name, hCursor: cursor, style: CS_DROPSHADOW, ..Default::default() }); } } }

// ---- menus ----
fn tall(i: &(usize, String)) -> i32 { px(if i.1.is_empty() { 11 } else { 34 }) }
/// A leading picture letter becomes the row's icon; what follows a tab stands at the right.
fn parts(s: &str) -> (&str, &str, &str) { let n = s.chars().next().filter(|c| ('\u{E000}'..'\u{F8FF}').contains(c)).map_or(0, char::len_utf8); let (l, r) = s[n..].split_once('\t').unwrap_or((&s[n..], "")); (&s[..n], l, r) }
/// Shows a menu and waits for the choice; 0 = none. An empty text is a line, id 0 a row that cannot be chosen.
pub fn popup(items: &[(usize, String)], at: POINT) -> usize { unsafe {
    if app(|a| a.menu.is_some()) || items.is_empty() { return 0; } let f = app(|a| a.font);
    let w = items.iter().map(|i| { let (_, l, r) = parts(&i.1); width(l, f) + if r.is_empty() { 0 } else { width(r, f) + px(34) } }).max().unwrap_or(0) + px(72); let w = w.clamp(px(180), px(460)); let h = items.iter().map(tall).sum::<i32>() + px(12);
    let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() }; let _ = GetMonitorInfoW(MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST), &mut m); let s = m.rcWork;
    let Some(win) = make(w!("FeatherMenu"), &items.iter().map(|i| parts(&i.1).1).collect::<Vec<_>>().join("\n"), w, h) else { return 0 }; soften(win);
    for k in [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON] { GetAsyncKeyState(k.0 as i32); }
    app(|a| a.menu = Some(Menu { hwnd: win, items: items.to_vec(), pick: None, done: None, front: GetForegroundWindow() }));
    let _ = SetWindowPos(win, Some(HWND_TOP), at.x.min(s.right - w).max(s.left), if at.y + h > s.bottom { (at.y - h).max(s.top) } else { at.y }, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW); SetTimer(Some(win), 1, 30, None);
    pump(|| app(|a| a.menu.as_ref().is_none_or(|m| m.done.is_some()))); let r = app(|a| a.menu.take()).and_then(|m| m.done).unwrap_or(0); let _ = DestroyWindow(win); r
} }
pub fn menu_key(k: VIRTUAL_KEY) -> bool {
    let Some(h) = app(|a| { let m = a.menu.as_mut()?; let n = m.items.len(); match k {
        VK_ESCAPE | VK_MENU => m.done = Some(0), VK_RETURN => m.done = Some(m.pick.map_or(0, |i| m.items[i].0)),
        VK_DOWN | VK_UP if m.items.iter().any(|i| i.0 != 0) => { let mut i = m.pick.unwrap_or(if k == VK_DOWN { n - 1 } else { 0 }); loop { i = if k == VK_DOWN { (i + 1) % n } else { (i + n - 1) % n }; if m.items[i].0 != 0 { break; } } m.pick = Some(i); }
        _ => return None } Some(m.hwnd) }) else { return false };
    unsafe { let _ = InvalidateRect(Some(h), None, false); let _ = PostMessageW(Some(h), WM_NULL, WPARAM(0), LPARAM(0)); } true
}
unsafe extern "system" fn menu_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let _w = enter(h);
    let row = |l: LPARAM| { let y = (l.0 >> 16) as i16 as i32; app(|a| { let mut t = px(6); a.menu.as_ref()?.items.iter().position(|i| { let hit = y >= t && y < t + tall(i); t += tall(i); hit }).filter(|i| a.menu.as_ref().is_some_and(|m| m.items[*i].0 != 0)) }) };
    match m {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_MOUSEMOVE => { let i = row(l); if app(|a| a.menu.as_mut().is_some_and(|m| std::mem::replace(&mut m.pick, i) != i)) { let _ = InvalidateRect(Some(h), None, false); } }
        WM_LBUTTONUP | WM_RBUTTONUP => if let Some(i) = row(l) { app(|a| if let Some(m) = &mut a.menu { m.done = Some(m.items[i].0) }); },
        // Closes like any menu when the user presses somewhere else or goes to another window.
        WM_TIMER => { let mut p = POINT::default(); let mut r = RECT::default(); let _ = GetCursorPos(&mut p); let _ = GetWindowRect(h, &mut r); let pressed = [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].iter().fold(false, |x, k| GetAsyncKeyState(k.0 as i32) != 0 || x); let f = GetForegroundWindow();
            app(|a| { let main = a.hwnd; if let Some(m) = &mut a.menu { if (pressed && !inside(&r, p.x, p.y)) || (f != m.front && f != main) { m.done.get_or_insert(0); } } }); }
        WM_PAINT => draw(h, |a, cv, r| { let Some(m) = &a.menu else { return }; let mut t = px(6);
            for (n, i) in m.items.iter().enumerate() { let q = RECT { left: px(6), top: t, right: r.right - px(6), bottom: t + tall(i) }; t = q.bottom; if i.1.is_empty() { fill(cv.dc, &RECT { left: px(14), top: q.top + px(5), right: r.right - px(14), bottom: q.top + px(5) + px(1).max(1) }, a.look.hot); continue; }
                let (g, s, right) = parts(&i.1); let c = if i.0 == 0 { a.look.soft } else { a.look.ink }; if m.pick == Some(n) { cv.round(&q, px(8), a.look.hot); }
                if !g.is_empty() { text(cv.dc, RECT { left: q.left + px(10), right: q.left + px(30), ..q }, g, if m.pick == Some(n) { a.look.mark } else { a.look.soft }, a.icons, DT_LEFT); }
                let w = if right.is_empty() { 0 } else { width(right, a.font) + px(14) }; text(cv.dc, RECT { left: q.left + px(38), right: q.right - w - px(12), ..q }, s, c, a.font, DT_LEFT); text(cv.dc, RECT { left: q.right - w, right: q.right - px(12), ..q }, right, a.look.soft, a.font, DT_RIGHT); } }),
        _ => return DefWindowProcW(h, m, w, l),
    } LRESULT(0)
}

// ---- questions ----
const WIDE: i32 = 400;
/// Asks something. `boxes` are fields to fill in: name, text, hidden. The first button is the main one. None = closed with Escape.
pub fn card(title: &str, say: &str, boxes: &[(&str, &str, bool)], buttons: &[&str], side: bool) -> Option<(usize, Vec<String>)> { open(title, say, boxes, buttons, side, None) }
/// The patch notes, in a box as high as the window. Lines with a tab in front belong to the version above them.
pub fn news(title: &str, notes: &str) { open(title, notes, &[], &["Got it"], false, Some(0)); }
/// A line of the patch notes: whether it is a point, the text, its font, its left edge and its colour.
fn note_line<'a>(a: &App, l: &'a str) -> (bool, &'a str, HFONT, i32, COLORREF) { if l.starts_with('\t') { (true, l.trim_start(), a.mid, px(20), a.look.soft) } else { (false, l, a.head, 0, a.look.ink) } }
/// Draws the lines of the patch notes that are in sight.
fn notes(a: &App, d: HDC, c: &Card, v: &RECT, at: i32) { for (l, &(y, h)) in c.say.lines().zip(&c.plan.borrow().1) { let top = v.top + y - at; if top + h <= v.top { continue; } if top >= v.bottom { break; }
    let (point, l, f, left, ink) = note_line(a, l); let r = RECT { left: v.left + left, top, right: v.right, bottom: top + h }; if point { lines(d, RECT { left: v.left + px(2), ..r }, "\u{2022}", Some(a.look.mark), f); } lines(d, r, l, Some(ink), f); } }
/// Where the notes are in the big box, and how far they can roll.
fn notes_view(a: &App, d: HDC, c: &Card, r: &RECT) -> (RECT, i32) {
    let v = RECT { left: px(40), top: px(176).min(r.bottom / 3), right: r.right - px(40), bottom: r.bottom - px(84) }; let w = v.right - v.left; let mut p = c.plan.borrow_mut();
    if p.0 != w || p.1.is_empty() { let mut t = 0; *p = (w, c.say.lines().map(|l| { let (point, l, f, left, _) = note_line(a, l); if !point && t > 0 { t += px(20); } let y = t; let h = lines(d, RECT { right: w - left, ..Default::default() }, l, None, f); t += h + px(8); (y, h) }).collect()); }
    let all = p.1.last().map_or(0, |l| l.0 + l.1 + px(8)); (v, (all - (v.bottom - v.top)).max(0))
}
/// The bar beside the notes: how long it is and how far it can go.
fn notes_bar(v: &RECT, max: i32) -> (i32, i32) { let all = v.bottom - v.top; let t = (all * all / (all + max).max(1)).max(px(30)); (t, all - t) }
/// Sends the notes of a box somewhere; they glide there.
fn roll_to(h: HWND, r: &RECT, to: impl FnOnce(&mut Card, &RECT, i32) -> Option<i32>) { unsafe {
    let d = GetDC(None); let start = app(|a| { let Some(i) = a.cards.iter().position(|c| c.hwnd == h && c.roll.is_some()) else { return false }; let (v, max) = notes_view(a, d, &a.cards[i], r); let c = &mut a.cards[i]; let Some(to) = to(c, &v, max) else { return false }; c.to = to.clamp(0, max); c.glide.replace(c.glide.unwrap_or_else(std::time::Instant::now)).is_none() });
    ReleaseDC(None, d); if start { let _ = PostMessageW(Some(h), WM_GLIDE, WPARAM(0), LPARAM(0)); }
} }
fn open(title: &str, say: &str, boxes: &[(&str, &str, bool)], buttons: &[&str], side: bool, roll: Option<i32>) -> Option<(usize, Vec<String>)> { unsafe {
    let (owner, f) = app(|a| (a.hwnd, a.font)); let d = GetDC(None); let tall = if say.is_empty() { 0 } else { lines(d, RECT { right: px(WIDE - 44), ..Default::default() }, say, None, f).min(px(380)) + px(8) }; ReleaseDC(None, d);
    let h = make(w!("FeatherCard"), &format!("{title}\n{say}\n{}", buttons.join(" | ")), px(WIDE), px(20 + 28 + 14 + 36 + 20) + tall + px(68) * boxes.len() as i32 + if boxes.is_empty() { 0 } else { px(10) })?; soften(h); let me: Option<HINSTANCE> = GetModuleHandleW(None).ok().map(Into::into);
    let edits = boxes.iter().enumerate().filter_map(|(i, (name, v, secret))| { let e = CreateWindowExW(WINDOW_EX_STYLE(0), w!("EDIT"), &HSTRING::from(*v), WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_AUTOHSCROLL as u32 | if *secret { ES_PASSWORD as u32 } else { 0 }), px(36), px(90) + tall + px(68) * i as i32, px(WIDE - 72), px(22), Some(h), None, me, None).ok()?;
        SendMessageW(e, WM_SETFONT, Some(WPARAM(f.0 as usize)), Some(LPARAM(1))); if *secret { SendMessageW(e, EM_SETPASSWORDCHAR, Some(WPARAM(0x2022)), None); } Some((name.to_string(), e)) }).collect::<Vec<_>>();
    let first = edits.first().map(|e| e.1); let n = edits.len(); app(|a| a.cards.push(Card { hwnd: h, title: title.into(), say: say.into(), boxes: edits, buttons: buttons.iter().map(|b| b.to_string()).collect(), at: if side { n } else { 0 }, ring: false, hot: None, done: None, side, roll, to: 0, glide: None, plan: Default::default(), grip: None }));
    place_cards(); let _ = ShowWindow(h, SW_SHOWNOACTIVATE); if !side && GetForegroundWindow() == owner { let _ = SetForegroundWindow(h); if let Some(e) = first { let _ = SetFocus(Some(e)); SendMessageW(e, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1))); } else { let _ = SetFocus(Some(h)); } }
    let alive = pump(|| app(|a| a.cards.iter().all(|c| c.hwnd != h || c.done.is_some()))); let c = app(|a| a.cards.iter().position(|c| c.hwnd == h).map(|i| a.cards.remove(i)))?; let said = c.boxes.iter().map(|b| typed(b.1)).collect(); let _ = DestroyWindow(h);
    c.done.filter(|d| alive && *d < c.buttons.len()).map(|d| (d, said))
} }
pub fn place_cards() { unsafe {
    let (o, all) = app(|a| (a.hwnd, a.cards.iter().map(|c| (c.hwnd, c.side, c.roll.is_some())).collect::<Vec<_>>())); if all.is_empty() { return; } let mut r = RECT::default(); let _ = GetClientRect(o, &mut r); let mut p = POINT::default(); let _ = ClientToScreen(o, &mut p);
    for (h, side, big) in all {
        if big { let (w, tall) = (px(568).min(r.right - px(24)), (r.bottom - px(54)).clamp(px(240), px(860))); let _ = SetWindowPos(h, None, p.x + (r.right - w) / 2, p.y + ((r.bottom - tall) / 2).max(px(6)), w, tall, SWP_NOZORDER | SWP_NOACTIVATE); let _ = InvalidateRect(Some(h), None, false); continue; }
        let x = if side { r.right - px(WIDE + 14) } else { (r.right - px(WIDE)) / 2 }.max(0); let _ = SetWindowPos(h, None, p.x + x, p.y + app(|a| crate::head(a)) + px(10), 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE); }
} }
fn card_button(a: &App, c: &Card, i: usize, r: &RECT) -> RECT { if c.roll.is_some() { return RECT { left: r.right / 2 - px(80), top: r.bottom - px(62), right: r.right / 2 + px(80), bottom: r.bottom - px(24) }; } let mut x = r.right - px(22); for k in (i..c.buttons.len()).rev() { let w = width(&c.buttons[k], a.font) + px(32); if k == i { return RECT { left: x - w, top: r.bottom - px(56), right: x, bottom: r.bottom - px(20) }; } x -= w + px(8); } RECT::default() }
fn card_key(from: HWND, key: u32) -> bool { unsafe {
    let h = GetAncestor(from, GA_ROOT); let back = GetKeyState(VK_SHIFT.0 as i32) < 0;
    let Some(next) = app(|a| { let c = a.cards.iter_mut().find(|c| c.hwnd == h)?; let n = c.boxes.len(); if let Some(i) = c.boxes.iter().position(|b| b.1 == from) { c.at = i; }
        match VIRTUAL_KEY(key as u16) { VK_RETURN => c.done = Some(c.at.saturating_sub(n)), VK_SPACE if c.at >= n && from == h => c.done = Some(c.at - n), VK_ESCAPE => c.done = Some(usize::MAX),
            VK_TAB => { let all = n + c.buttons.len(); c.at = (c.at + if back { all - 1 } else { 1 }) % all; c.ring = true; return Some(Some(c.boxes.get(c.at).map_or(h, |b| b.1))); } _ => return None } Some(None) }) else { return false };
    if let Some(e) = next { let _ = SetFocus(Some(e)); let _ = InvalidateRect(Some(h), None, false); } true
} }
const WM_GLIDE: u32 = WM_APP + 9;
/// The next place on the way from `at` to `to`: fast first, then slower, and always at least a pixel.
fn glide(at: i32, to: i32, secs: f32) -> i32 { let left = to - at; let step = (left as f32 * (1.0 - (-secs / 0.07).exp())).round() as i32; at + if step == 0 { left.signum() } else { step } }
#[cfg(test)] #[test] fn glides() { for (from, to) in [(0, 100), (100, 0), (5, 5)] { let (mut at, mut n) = (from, 0); while at != to { let next = glide(at, to, 1.0 / 75.0); assert!((to - next).abs() < (to - at).abs()); at = next; n += 1; } assert!(n < 40); } }
unsafe extern "system" fn card_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let _w = enter(h);
    let mut r = RECT::default(); let _ = GetClientRect(h, &mut r); let hit = |l: LPARAM| { let (x, y) = (l.0 as i16 as i32, (l.0 >> 16) as i16 as i32); app(|a| { let c = a.cards.iter().find(|c| c.hwnd == h)?; (0..c.buttons.len()).find(|i| inside(&card_button(a, c, *i, &r), x, y)) }) };
    match m {
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => { let (x, y) = (l.0 as i16 as i32, (l.0 >> 16) as i16 as i32); roll_to(h, &r, |c, v, max| { let (t, free) = notes_bar(v, max); if max == 0 || x < r.right - px(32) || y < v.top || y >= v.bottom { return None; }
            let top = v.top + free * c.roll? / max; let on = (top..top + t).contains(&y); c.grip = Some(if on { y - top } else { t / 2 }); SetCapture(h); if on { None } else { Some((y - t / 2 - v.top) * max / free.max(1)) } }); let _ = InvalidateRect(Some(h), None, false); }
        WM_MOUSEMOVE if w.0 & 1 != 0 && app(|a| a.cards.iter().any(|c| c.hwnd == h && c.grip.is_some())) => { let y = (l.0 >> 16) as i16 as i32; roll_to(h, &r, |c, v, max| Some((y - c.grip? - v.top) * max / notes_bar(v, max).1.max(1))); }
        WM_MOUSEMOVE => { let i = hit(l); if app(|a| a.cards.iter_mut().find(|c| c.hwnd == h).is_some_and(|c| std::mem::replace(&mut c.hot, i) != i)) { let _ = InvalidateRect(Some(h), None, false); } let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 }; let _ = TrackMouseEvent(&mut t); }
        WM_MOUSELEAVE => { app(|a| if let Some(c) = a.cards.iter_mut().find(|c| c.hwnd == h) { c.hot = None }); let _ = InvalidateRect(Some(h), None, false); }
        WM_LBUTTONUP if app(|a| a.cards.iter_mut().any(|c| c.hwnd == h && c.grip.take().is_some())) => { let _ = ReleaseCapture(); let _ = InvalidateRect(Some(h), None, false); }
        WM_LBUTTONUP => if let Some(i) = hit(l) { app(|a| if let Some(c) = a.cards.iter_mut().find(|c| c.hwnd == h) { c.done = Some(i) }); },
        WM_ERASEBKGND => return LRESULT(1),
        WM_MOUSEWHEEL => { let by = (w.0 >> 16) as i16 as i32 * px(100) / 120; roll_to(h, &r, |c, _, _| Some(c.to - by)); }
        // One step for each picture the screen shows, until the notes are where the wheel sent them.
        WM_GLIDE => {
            let mut m = MSG::default(); while PeekMessageW(&mut m, Some(h), WM_MOUSEFIRST, WM_MOUSELAST, PM_REMOVE).as_bool() { DispatchMessageW(&m); }
            let on = app(|a| { let Some(c) = a.cards.iter_mut().find(|c| c.hwnd == h) else { return false }; let (Some(at), Some(t)) = (c.roll, c.glide) else { return false }; let next = glide(at, c.to, t.elapsed().as_secs_f32()); c.roll = Some(next); c.glide = (next != c.to).then(std::time::Instant::now); c.glide.is_some() });
            let _ = InvalidateRect(Some(h), None, false); let _ = UpdateWindow(h); if on { let _ = DwmFlush(); let _ = PostMessageW(Some(h), WM_GLIDE, WPARAM(0), LPARAM(0)); } }
        WM_CTLCOLOREDIT => { let k = app(|a| a.look); let d = HDC(w.0 as _); SetTextColor(d, k.ink); SetBkColor(d, k.back); SetDCBrushColor(d, k.back); return LRESULT(GetStockObject(DC_BRUSH).0 as isize); }
        WM_CLOSE => { app(|a| if let Some(c) = a.cards.iter_mut().find(|c| c.hwnd == h) { c.done = Some(usize::MAX) }); }
        WM_PAINT => draw(h, |a, cv, r| { let Some(c) = a.cards.iter().find(|c| c.hwnd == h) else { return }; let k = a.look; let d = cv.dc;
            if let Some(at) = c.roll {
                let (v, max) = notes_view(a, d, c, &r); let at = at.min(max); let keep = SaveDC(d); IntersectClipRect(d, v.left, v.top, v.right, v.bottom); notes(a, d, c, &v, at); let _ = RestoreDC(d, keep);
                if max > 0 { let (t, free) = notes_bar(&v, max); let held = c.grip.is_some(); let y = v.top + free * if held { c.to.min(max) } else { at } / max; cv.round(&RECT { left: r.right - px(19), top: y, right: r.right - px(13), bottom: y + t }, px(3), if held { k.ink } else { k.soft }); }
                if v.top >= px(170) { if let Ok(i) = LoadImageW(GetModuleHandleW(None).ok().map(Into::into), PCWSTR(1 as _), IMAGE_ICON, px(64), px(64), LR_DEFAULTCOLOR) { let i = HICON(i.0); let _ = DrawIconEx(d, r.right / 2 - px(32), px(28), i, px(64), px(64), 0, None, DI_NORMAL); let _ = DestroyIcon(i); } }
                text(d, RECT { left: px(20), top: v.top - px(74), right: r.right - px(20), bottom: v.top - px(20) }, &c.title, k.ink, a.big, DT_CENTER);
            } else { text(d, RECT { left: px(22), top: px(18), right: r.right - px(22), bottom: px(48) }, &c.title, k.ink, a.head, DT_LEFT); } let foot = px(68) * c.boxes.len() as i32 + px(66); if !c.say.is_empty() && c.roll.is_none() { lines(d, RECT { left: px(22), top: px(54), right: r.right - px(22), bottom: r.bottom - foot }, &c.say, Some(k.soft), a.font); }
            for (i, (name, _)) in c.boxes.iter().enumerate() { let y = r.bottom - foot + px(68) * i as i32 - px(4); text(d, RECT { left: px(24), top: y, right: r.right, bottom: y + px(20) }, name, k.soft, a.font, DT_LEFT); cv.round(&RECT { left: px(22), top: y + px(24), right: r.right - px(22), bottom: y + px(62) }, px(12), k.hot); cv.round(&RECT { left: px(23), top: y + px(25), right: r.right - px(23), bottom: y + px(61) }, px(11), k.back); }
            for (i, s) in c.buttons.iter().enumerate() { let q = card_button(a, c, i, &r); if c.ring && c.at == c.boxes.len() + i { cv.round(&grow(&q, px(3)), px(21), k.ink); cv.round(&grow(&q, px(1)), px(19), k.front); } let main = i == 0; cv.round(&q, px(18), if main { k.mark } else if c.hot == Some(i) { k.field } else { k.hot }); text(d, q, s, if main { on(k.mark) } else { k.ink }, a.font, DT_CENTER); } }),
        _ => return DefWindowProcW(h, m, w, l),
    } LRESULT(0)
}
pub fn tell(s: &str) { card("Feather", s, &[], &["OK"], false); }
pub fn ask(title: &str, s: &str, yes: &str, no: &str) -> bool { card(title, s, &[], &[yes, no], false).is_some_and(|c| c.0 == 0) }

// ---- hints at the bottom ----
/// Where a link leads, or a short message. A message stays a few seconds.
pub fn tip(s: &str, message: bool) { unsafe {
    let Some((o, old, f)) = app(|a| { let busy = a.said.is_some_and(|t| t.elapsed().as_secs() < 4); if busy && !message { return None; } a.said = message.then(Instant::now); a.tip = s.into(); Some((a.hwnd, a.tipper, a.font)) }) else { return };
    if s.is_empty() || app(|a| a.hidden) { let _ = ShowWindow(old, SW_HIDE); return; } let h = if old.is_invalid() { let Some(h) = make(w!("FeatherTip"), "", 10, 10) else { return }; soften(h); app(|a| a.tipper = h); h } else { old };
    let mut r = RECT::default(); let _ = GetClientRect(o, &mut r); let mut p = POINT { x: px(8), y: r.bottom - px(38) }; let _ = ClientToScreen(o, &mut p); let w = (width(s, f) + px(26)).min(r.right * 6 / 10); let _ = SetWindowPos(h, Some(HWND_TOP), p.x, p.y, w, px(30), SWP_NOACTIVATE | SWP_SHOWWINDOW); let _ = InvalidateRect(Some(h), None, false);
} }
unsafe extern "system" fn tip_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT { let _w = enter(h); match m { WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize), WM_PAINT => { draw(h, |a, cv, r| text(cv.dc, RECT { left: px(12), right: r.right - px(12), ..r }, &a.tip, if a.said.is_some() { a.look.ink } else { a.look.soft }, a.font, DT_LEFT)); LRESULT(0) } _ => DefWindowProcW(h, m, w, l) } }

// ---- the list under a field ----
pub enum Pic { Site(String), Glyph(&'static str) }
pub struct Row { pub pic: Pic, pub left: String, pub right: String }
/// Logins offered for the page's field: kind, name, and which one it is.
pub struct Offer { pub tab: u64, pub site: String, /** The frame the field is in, if not the page itself. */ pub frame: Option<ICoreWebView2Frame2>, pub rows: Vec<(char, String, u64)> }
fn rows(a: &App) -> Vec<Row> {
    if let Some(o) = &a.offer { return o.rows.iter().map(|(k, s, _)| match k { 'l' => Row { pic: Pic::Glyph("\u{E8D7}"), left: if s.is_empty() { "No name".into() } else { s.clone() }, right: "••••••••".into() }, 'e' => Row { pic: Pic::Glyph("\u{E715}"), left: s.clone(), right: String::new() }, 'n' => Row { pic: Pic::Glyph("\u{E72E}"), left: "Use a strong password".into(), right: String::new() }, _ => Row { pic: Pic::Glyph("\u{E713}"), left: "Manage passwords".into(), right: String::new() } }).collect(); }
    a.hints.iter().map(|(u, t)| Row { pic: Pic::Site(host(u)), left: if t.is_empty() { u.clone() } else { t.clone() }, right: u.split("://").last().unwrap_or(u).into() }).collect()
}
pub fn host(u: &str) -> String { u.split("://").last().unwrap_or("").split(['/', '?', '#']).next().unwrap_or("").to_lowercase() }
/// The site's own icon, or its first letter.
pub fn site_icon(a: &App, cv: &Canvas, host: &str, x: i32, y: i32) {
    if let Some(Some(i)) = a.sites.get(host) { return icon::draw(cv.dc, i, x, y); } let q = RECT { left: x, top: y, right: x + px(16), bottom: y + px(16) }; cv.round(&q, px(5), a.look.hot);
    text(cv.dc, q, &host.trim_start_matches("www.").chars().next().unwrap_or('•').to_uppercase().to_string(), a.look.soft, a.small, DT_CENTER);
}
/// As many rows as fit between the field and the end of the browser; the rest scrolls.
pub fn show_list(at: POINT, w: i32) { LISTED.fetch_add(1, Ordering::Relaxed); unsafe { let (l, n, h) = app(|a| { a.roll = 0; (a.list, rows(a).len() as i32, a.hwnd) }); let mut c = RECT::default(); let _ = GetClientRect(h, &mut c); let mut end = POINT { x: 0, y: c.bottom }; let _ = ClientToScreen(h, &mut end);
    let n = n.min(((end.y - at.y - px(24)) / px(36)).clamp(4, 12)); let _ = SetWindowPos(l, Some(HWND_TOP), at.x, at.y, w, px(36) * n + px(12), SWP_NOACTIVATE | SWP_SHOWWINDOW); let _ = InvalidateRect(Some(l), None, false); } }
/// How many rows are in view, and how far the list can roll.
fn span(a: &App) -> (i32, i32) { let mut r = RECT::default(); unsafe { let _ = GetClientRect(a.list, &mut r); } let fit = (r.bottom - px(12)) / px(36); (fit, (rows(a).len() as i32 - fit).max(0)) }
fn roll(h: HWND, to: i32) { app(|a| a.roll = to.clamp(0, span(a).1)); unsafe { let _ = InvalidateRect(Some(h), None, false); } }
pub fn reveal(h: HWND) { let to = app(|a| { let p = a.pick.map_or(0, |p| p as i32); a.roll.max(p - span(a).0 + 1).min(p) }); roll(h, to); }
/// Where the scroll mark sits: its top and height.
fn thumb(a: &App) -> (i32, i32) { let (fit, max) = span(a); let all = px(36) * fit; let t = (all * fit / (fit + max).max(1)).max(px(28)); (px(6) + if max > 0 { (all - t) * a.roll / max } else { 0 }, t) }
pub unsafe extern "system" fn list_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let _w = enter(h);
    let row = |l: LPARAM| usize::try_from(((l.0 >> 16) as i16 as i32 - px(6)).div_euclid(px(36))).ok().map(|i| i + app(|a| a.roll) as usize).filter(|i| *i < app(|a| rows(a).len()));
    match m {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_MOUSEWHEEL => { let to = app(|a| { a.pick = None; a.roll }) - ((w.0 >> 16) as i16 as f32 / 40.0).round() as i32; roll(h, to); }
        WM_LBUTTONDOWN => { let mut r = RECT::default(); let _ = GetClientRect(h, &mut r); if app(|a| span(a).1 > 0) && l.0 as i16 as i32 >= r.right - px(16) { SetCapture(h); return list_proc(h, WM_MOUSEMOVE, w, l); } }
        WM_MOUSEMOVE if GetCapture() == h => { let y = (l.0 >> 16) as i16 as i32; let to = app(|a| { let ((fit, max), (_, t)) = (span(a), thumb(a)); let room = (px(36) * fit - t).max(1); ((y - px(6) - t / 2) * max + room / 2) / room }); roll(h, to); }
        WM_LBUTTONUP if GetCapture() == h => { let _ = ReleaseCapture(); }
        // A second after the mouse has left, the suggestions go, unless it came back or typing or the arrow keys changed them.
        WM_MOUSELEAVE => if app(|a| !a.hints.is_empty()) { let was = (LISTED.load(Ordering::Relaxed), app(|a| a.pick)); later_in(1000, move || { let (mut p, mut r) = (POINT::default(), RECT::default()); let _ = GetCursorPos(&mut p); let _ = GetWindowRect(h, &mut r); if was == (LISTED.load(Ordering::Relaxed), app(|a| a.pick)) && !inside(&r, p.x, p.y) { hide_list(); } }); },
        WM_MOUSEMOVE => { let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 }; let _ = TrackMouseEvent(&mut t); let i = row(l); if i.is_some() && app(|a| std::mem::replace(&mut a.pick, i) != i) { let _ = InvalidateRect(Some(h), None, false); } }
        WM_LBUTTONUP => if let Some(i) = row(l) { if app(|a| a.offer.is_some()) { take_offer(i); } else if let Some(u) = app(|a| a.hints.get(i).map(|p| p.0.clone())) { go(&u); } },
        WM_PAINT => draw(h, |a, cv, r| { let (fit, max) = span(a); if max > 0 { let (y, t) = thumb(a); cv.round(&RECT { left: r.right - px(9), top: y, right: r.right - px(5), bottom: y + t }, px(2), a.look.soft); }
            for (n, (i, x)) in (0..).zip(rows(a).into_iter().enumerate().skip(a.roll as usize).take(fit as usize)) {
            let q = RECT { left: px(6), top: px(6) + px(36) * n, right: r.right - px(if max > 0 { 14 } else { 6 }), bottom: px(42) + px(36) * n }; if a.pick == Some(i) { cv.round(&q, px(9), a.look.hot); } let y = (q.top + q.bottom - px(16)) / 2;
            match &x.pic { Pic::Site(s) => site_icon(a, cv, s, q.left + px(11), y), Pic::Glyph(g) => text(cv.dc, RECT { left: q.left + px(11), right: q.left + px(32), ..q }, g, a.look.mark, a.icons, DT_LEFT) }
            let split = if x.right.is_empty() { q.right - px(10) } else if a.offer.is_some() { q.right - px(84) } else { r.right * 55 / 100 }; text(cv.dc, RECT { left: q.left + px(38), right: split - px(8), ..q }, &x.left, a.look.ink, a.font, DT_LEFT); text(cv.dc, RECT { left: split, right: q.right - px(12), ..q }, &x.right, a.look.soft, a.font, DT_LEFT); } }),
        _ => return DefWindowProcW(h, m, w, l),
    } LRESULT(0)
}
