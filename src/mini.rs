//! The video in a small window of its own that stays on top, and the menu of a right click on a video. The same picture
//! only moves over there, so nothing is loaded twice.
use super::*;
const EDGE: i32 = 8;
const QUIET: SET_WINDOW_POS_FLAGS = SET_WINDOW_POS_FLAGS(SWP_NOACTIVATE.0 | SWP_NOOWNERZORDER.0);

/// A window of its own that never takes the keys.
fn window() -> Option<HWND> { unsafe { let h = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("FeatherFilm"), w!("Mini player"), WS_POPUP | WS_CLIPCHILDREN, 0, 0, 10, 10, None, None, GetModuleHandleW(None).ok().map(Into::into), None).ok()?; let round = 2i32; let _ = windows::Win32::Graphics::Dwm::DwmSetWindowAttribute(h, windows::Win32::Graphics::Dwm::DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as _, 4); Some(h) } }
/// The part of the screen around `p` that programs may use.
fn screen(p: POINT) -> RECT { let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() }; unsafe { let _ = GetMonitorInfoW(MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST), &mut i); } i.rcWork }
fn rect_of(h: HWND) -> RECT { let mut r = RECT::default(); unsafe { let _ = GetWindowRect(h, &mut r); } r }
fn cursor() -> POINT { let mut p = POINT::default(); unsafe { let _ = GetCursorPos(&mut p); } p }
/// How high a picture of this width is.
fn high_of(w: i32) -> i32 { let (x, y) = shape(); (w as i64 * y as i64 / x as i64).max(60) as i32 }
fn least() -> i32 { px(260) }

// ---- the small window ----
/// Takes the video out of the page, or brings it back.
pub fn swap() { if f(|p| p.mini.is_some()) == Some(true) { back(); } else { out(); } }
fn out() {
    let Some((h, full, spot)) = f(|p| (p.h, std::mem::take(&mut p.full), p.spot)) else { return }; if full { tell(WHOLE, 0); } let Some(m) = window() else { return };
    let r = rect_of(unsafe { GetAncestor(h, GA_ROOT) }); let (x, y, w) = spot.unwrap_or_else(|| { let s = screen(POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 }); let w = px(400); (s.right - w - px(20), s.bottom - high_of(w) - px(20), w) });
    f(|p| { p.mini = Some(m); p.open = None; p.moved = Instant::now(); }); put(x, y, w);
    unsafe { for c in f(|p| [p.pic, p.sub, p.bar, p.vol]).unwrap_or_default() { let _ = SetParent(c, Some(m)); } } if full { watch::lay(); } place(); unsafe { let _ = ShowWindow(m, SW_SHOWNOACTIVATE); let _ = InvalidateRect(Some(m), None, false); } again();
}
/// Puts the window there, whole on a screen.
fn put(x: i32, y: i32, w: i32) { let Some(Some(m)) = f(|p| p.mini) else { return }; let s = screen(POINT { x: x + w / 2, y: y + high_of(w) / 2 }); let w = w.clamp(least(), (s.right - s.left).max(least())); let high = high_of(w);
    unsafe { let _ = SetWindowPos(m, Some(HWND_TOPMOST), x.min(s.right - w).max(s.left), y.min(s.bottom - high).max(s.top), w, high, QUIET); } }
/// Another video can have another shape.
pub fn fit() { if let Some(Some(m)) = f(|p| p.mini) { let r = rect_of(m); let w = r.right - r.left; if r.bottom - r.top != high_of(w) { put(r.left, r.top, w); } } }
pub fn back() {
    let Some((Some(m), h, parts)) = f(|p| (p.mini, p.h, [p.pic, p.sub, p.bar, p.vol])) else { return }; save(); f(|p| { p.mini = None; p.held = None; p.drag = None; p.pull = false; p.came = Instant::now(); p.moved = Instant::now(); });
    unsafe { for c in parts { let _ = SetParent(c, Some(h)); } let _ = DestroyWindow(m); } place(); again();
}
/// Back to the page, and the page to the front.
pub fn home() { back(); unsafe { let _ = AllowSetForegroundWindow(u32::MAX); } tell(FRONT, 0); }
fn save() { if let Some(Some(m)) = f(|p| p.mini) { let r = rect_of(m); f(|p| p.spot = Some((r.left, r.top, r.right - r.left))); keep(); } }

// ---- the menu ----
const ROW: i32 = 38;
pub fn menu() {
    shut(); let Some(m) = window() else { return }; let c = cursor(); let s = screen(c); let (w, high) = (px(190), px(2 * ROW + 12)); f(|p| p.menu = Some((m, None)));
    unsafe { for k in [VK_LBUTTON, VK_RBUTTON, VK_ESCAPE] { GetAsyncKeyState(k.0 as i32); } let _ = SetWindowPos(m, Some(HWND_TOPMOST), c.x.min(s.right - w).max(s.left), if c.y + high > s.bottom { c.y - high } else { c.y }.max(s.top), w, high, QUIET | SWP_SHOWWINDOW); SetTimer(Some(m), 3, 30, None); }
}
fn shut() { if let Some(Some((m, _))) = f(|p| p.menu.take()) { unsafe { let _ = DestroyWindow(m); } } }
/// A click anywhere else, in whatever program, closes the menu.
fn watch_out() { let Some(Some((m, _))) = f(|p| p.menu) else { return }; let inside = unsafe { PtInRect(&rect_of(m), cursor()).as_bool() }; let down = |k: VIRTUAL_KEY| unsafe { GetAsyncKeyState(k.0 as i32) } as u16 & 0x8001 != 0; let (l, r, e) = (down(VK_LBUTTON), down(VK_RBUTTON), down(VK_ESCAPE)); if e || !inside && (l || r) { shut(); } }
fn row_at(y: i32) -> Option<usize> { let y = y - px(6); (y >= 0 && y < px(2 * ROW)).then(|| (y / px(ROW)) as usize) }
pub fn draw_menu(d: HDC, w: i32, high: i32) { let (top, row, a, b) = (px(6), px(ROW), px(14), px(46)); f(|p| { let k = p.look; block(d, k.front, 0, 0, w, high); let hot = p.menu.and_then(|m| m.1);
    for (i, (g, s, on)) in [("\u{E8EE}", "Loop", p.loops), (if p.mini.is_some() { "\u{EE47}" } else { "\u{EE49}" }, if p.mini.is_some() { "Back to the page" } else { "Miniplayer" }, false)].into_iter().enumerate() { let y = top + row * i as i32; if hot == Some(i) { block(d, k.hot, top, y, w - top, y + row); }
        let line = |l: i32| RECT { left: l, top: y, right: w - a, bottom: y + row }; text(d, p.fonts[3], if on { k.mark } else { k.ink }, g, &mut line(a), DT_SINGLELINE | DT_VCENTER); text(d, p.fonts[0], k.ink, s, &mut line(b), DT_SINGLELINE | DT_VCENTER); if on { text(d, p.fonts[3], k.mark, "\u{E73E}", &mut line(a), DT_SINGLELINE | DT_VCENTER | DT_RIGHT); } } }); }

// ---- mouse ----
/// Messages for the two windows here and for the bar while it is out there. None: nothing special.
pub fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> { unsafe {
    let (mini, menu, bar, vol) = f(|p| (p.mini, p.menu.map(|m| m.0), p.bar, p.vol))?; let none = Some(LRESULT(0)); let y = (l.0 >> 16 & 0xffff) as i16 as i32;
    if menu == Some(h) { return match m {
        WM_MOUSEACTIVATE => Some(LRESULT(MA_NOACTIVATE as isize)), WM_TIMER => { watch_out(); none }
        WM_MOUSEMOVE | WM_MOUSELEAVE => { let on = if m == WM_MOUSEMOVE { let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 }; let _ = TrackMouseEvent(&mut t); row_at(y) } else { None }; if f(|p| p.menu.as_mut().is_some_and(|m| std::mem::replace(&mut m.1, on) != on)) == Some(true) { let _ = InvalidateRect(Some(h), None, false); } none }
        WM_LBUTTONUP => { let on = row_at(y); shut(); match on { Some(0) => { let on = f(|p| { p.loops = !p.loops; p.page.end = None; p.loops }) == Some(true); if on && f(|p| p.over) == Some(true) { toggle(); } note(if on { "Loop on" } else { "Loop off" }); } Some(1) => swap(), _ => {} } none }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_RBUTTONUP => none, _ => None } }
    let mini = mini?; if h == vol && m == WM_MOUSEACTIVATE { return Some(LRESULT(MA_NOACTIVATE as isize)); } if h != mini && h != bar { return None; }
    match m {
        WM_MOUSEACTIVATE => Some(LRESULT(MA_NOACTIVATE as isize)), WM_RBUTTONUP => { self::menu(); none }
        WM_NCHITTEST => { let (x, r, e) = ((l.0 & 0xffff) as i16 as i32, rect_of(mini), px(EDGE)); let (l, t, ri, b) = (x < r.left + e, y < r.top + e, x >= r.right - e, y >= r.bottom - e); if !(l || t || ri || b) { return None; } if h == bar { return Some(LRESULT(HTTRANSPARENT as isize)); }
            Some(LRESULT(match (l, t, ri, b) { (true, true, ..) => HTTOPLEFT, (_, true, true, _) => HTTOPRIGHT, (true, _, _, true) => HTBOTTOMLEFT, (_, _, true, true) => HTBOTTOMRIGHT, (true, ..) => HTLEFT, (_, true, ..) => HTTOP, (_, _, true, _) => HTRIGHT, _ => HTBOTTOM } as isize)) }
        _ if h == bar => None,
        WM_SIZING => { let r = &mut *(l.0 as *mut RECT); let s = screen(cursor()); let side = w.0 as u32; let w = if matches!(side, WMSZ_TOP | WMSZ_BOTTOM) { let (x, y) = shape(); ((r.bottom - r.top) as i64 * x as i64 / y as i64) as i32 } else { r.right - r.left }.clamp(least(), (s.right - s.left).max(least())); let high = high_of(w);
            if matches!(side, WMSZ_LEFT | WMSZ_TOPLEFT | WMSZ_BOTTOMLEFT) { r.left = r.right - w; } else { r.right = r.left + w; } if matches!(side, WMSZ_TOP | WMSZ_TOPLEFT | WMSZ_TOPRIGHT) { r.top = r.bottom - high; } else { r.bottom = r.top + high; } Some(LRESULT(1)) }
        WM_SIZE => { place(); let _ = InvalidateRect(Some(h), None, false); none } WM_EXITSIZEMOVE => { save(); none } WM_CLOSE => { back(); none }
        WM_MOUSEWHEEL => { louder((w.0 >> 16) as i16 as f64 / 2400.0); none }
        WM_LBUTTONDOWN => { f(|p| p.held = Some((cursor(), rect_of(h), false))); SetCapture(h); none }
        WM_MOUSEMOVE => { if let Some(Some((at, r, moved))) = f(|p| p.held) { if w.0 & 1 == 0 { f(|p| p.held = None); let _ = ReleaseCapture(); } else { let c = cursor(); let (dx, dy) = (c.x - at.x, c.y - at.y); if moved || dx.abs().max(dy.abs()) > px(4) { f(|p| p.held = Some((at, r, true))); let _ = SetWindowPos(h, None, r.left + dx, r.top + dy, 0, 0, QUIET | SWP_NOSIZE | SWP_NOZORDER); } } } None }
        WM_LBUTTONUP => { if let Some(Some((_, _, moved))) = f(|p| p.held.take()) { let _ = ReleaseCapture(); if moved { let r = rect_of(h); put(r.left, r.top, r.right - r.left); save(); } else { toggle(); } } none }
        WM_LBUTTONDBLCLK => { toggle(); home(); none } // the first click of the two stopped or started it
        _ => None }
} }
