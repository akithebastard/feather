//! The box of the Share button: the link of the video, from its start or from this moment. Everything behind it is darker.
//! Its two windows are only there while it is open.
use super::*;

pub struct Box { shade: HWND, card: HWND, id: String, /** The moment it was opened, in seconds. */ at: u32, from: bool, hot: Option<Hit> }
#[derive(Clone, Copy, PartialEq)]
enum Hit { Copy, From, Shut }
const HIGH: i32 = 182;

fn link(id: &str, at: u32, from: bool) -> String { format!("https://youtu.be/{id}{}", if from { format!("?t={at}") } else { String::new() }) }
/// The parts that can be clicked.
fn parts(w: i32) -> [(Hit, RECT); 3] { let r = |l: i32, t: i32, r: i32, b: i32| RECT { left: l, top: px(t), right: r, bottom: px(b) }; [(Hit::Copy, r(w - px(20 + 84), 66, w - px(20), 102)), (Hit::From, r(px(12), 126, px(220), 166)), (Hit::Shut, r(w - px(48), 8, w - px(8), 48))] }

pub fn open() {
    shut(); watch::pen(None); if f(|p| p.open.is_some()) == Some(true) { show(None); } let at = now() as u32;
    let Some((h, id)) = f(|p| (p.h, p.id.clone())) else { return }; let make = |x: WINDOW_EX_STYLE| unsafe { CreateWindowExW(WS_EX_NOPARENTNOTIFY | WS_EX_LAYERED | x, w!("FeatherFilm"), PCWSTR::null(), WS_CHILD | WS_CLIPSIBLINGS, 0, 0, 1, 1, Some(h), None, None, None).ok() };
    let Some(shade) = make(Default::default()) else { return }; let Some(card) = make(Default::default()) else { unsafe { let _ = DestroyWindow(shade); } return };
    unsafe { let _ = SetLayeredWindowAttributes(shade, COLORREF(0), 150, LWA_ALPHA); } f(|p| p.share = Some(Box { shade, card, id, at, from: false, hot: None })); fit();
}
/// Puts it away. False: it was not open.
pub fn shut() -> bool { let Some(Some(b)) = f(|p| p.share.take()) else { return false }; unsafe { let _ = DestroyWindow(b.card); let _ = DestroyWindow(b.shade); } true }
/// Keeps it in the middle and over everything; gone with its video or when the page is.
pub fn fit() {
    let Some(Some((h, shade, card, stale))) = f(|p| p.share.as_ref().map(|b| (p.h, b.shade, b.card, p.full || p.mini.is_some() || b.id != p.id))) else { return }; if stale { shut(); return; }
    let (w, high) = size(h); let (cw, ch) = (px(440).min(w - px(16)).max(px(200)), px(HIGH)); let new = size(card) != (cw, ch); let quiet = SWP_NOACTIVATE | SWP_SHOWWINDOW;
    unsafe { let _ = SetWindowPos(card, Some(HWND_TOP), (w - cw) / 2, ((high - ch) / 2).max(0), cw, ch, quiet); let _ = SetWindowPos(shade, Some(card), 0, 0, w, high, quiet); } if new { draw(); }
}
/// The box with its round corners, which a plain child window cannot have.
fn draw() {
    let Some(Some((h, id, at, from, hot))) = f(|p| p.share.as_ref().map(|b| (b.card, b.id.clone(), b.at, b.from, b.hot))) else { return }; let (w, high) = size(h); let d = unsafe { GetDC(Some(h)) }; let c = crate::Canvas::new(d, w, high); unsafe { ReleaseDC(Some(h), d); } let Some(c) = c else { return }; let [copy, tick, x] = parts(w).map(|p| p.1);
    f(|p| { let k = p.look; let line = DT_SINGLELINE | DT_VCENTER; let say = |font: usize, ink: COLORREF, s: &str, mut r: RECT, how: DRAW_TEXT_FORMAT| text(c.dc, p.fonts[font], ink, s, &mut r, how | DT_SINGLELINE | DT_VCENTER); let z = |n: i32| n * p.dpi / 96; block(c.dc, k.front, 0, 0, w, high);
        say(5, k.ink, "Share", RECT { left: z(20), top: z(8), right: x.left, bottom: z(48) }, line); if hot == Some(Hit::Shut) { c.round(&x, z(20), k.hot); } say(3, k.soft, "\u{E711}", x, DT_CENTER);
        let field = RECT { left: z(20), right: copy.left - z(8), ..copy }; c.round(&field, z(8), k.hot); say(0, k.ink, &link(&id, at, from), RECT { left: field.left + z(12), right: field.right - z(8), ..field }, DT_END_ELLIPSIS); c.round(&copy, z(18), if hot == Some(Hit::Copy) { k.soft } else { k.ink }); say(6, k.back, "Copy", copy, DT_CENTER);
        let (a, m) = (z(20), (tick.top + tick.bottom) / 2); let q = RECT { left: a, top: m - z(9), right: a + z(18), bottom: m + z(9) }; c.round(&q, z(4), if from { k.mark } else { k.soft }); if from { say(3, k.back, "\u{E73E}", q, DT_CENTER); } else { c.round(&RECT { left: q.left + z(2), top: q.top + z(2), right: q.right - z(2), bottom: q.bottom - z(2) }, z(3), if hot == Some(Hit::From) { k.hot } else { k.front }); }
        say(0, k.ink, &format!("Start at {}", clock(at as f64)), RECT { left: q.right + z(12), ..tick }, line); });
    // GDI knows nothing of see-through, so that is put in here, soft at the corners.
    unsafe { let _ = GdiFlush(); let r = px(14) as f32; for y in 0..high { for x in 0..w { let far = |v: i32, n: i32| (r - v as f32 - 0.5).max(v as f32 + 0.5 - (n as f32 - r)).max(0.0); let o = (r + 0.5 - far(x, w).hypot(far(y, high))).clamp(0.0, 1.0); let b = &mut *c.bits.add((y * w + x) as usize); let part = |s: u32| ((*b >> s & 255) as f32 * o) as u32; *b = part(0) | part(8) << 8 | part(16) << 16 | ((255.0 * o) as u32) << 24; } }
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() }; let _ = UpdateLayeredWindow(h, None, None, Some(&SIZE { cx: w, cy: high }), Some(c.dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA); }
}
pub fn proc(h: HWND, m: u32, l: LPARAM) -> Option<LRESULT> {
    let (root, shade, card) = f(|p| p.share.as_ref().map(|b| (p.h, b.shade, b.card)))??; if h == root { return matches!(m, WM_MOUSEWHEEL).then_some(LRESULT(0)); } if h != shade && h != card { return None; }
    let (x, y) = ((l.0 & 0xffff) as i16 as i32, (l.0 >> 16 & 0xffff) as i16 as i32); let hit = || if h == card { parts(size(card).0).into_iter().find(|p| x >= p.1.left && x < p.1.right && y >= p.1.top && y < p.1.bottom).map(|p| p.0) } else { None };
    match m {
        WM_MOUSEMOVE | WM_MOUSELEAVE => { let new = if m == WM_MOUSEMOVE { hit() } else { None }; if f(|p| p.share.as_mut().map(|b| std::mem::replace(&mut b.hot, new) != new)) == Some(Some(true)) { draw(); } if m == WM_MOUSEMOVE { unsafe { let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 }); } } }
        WM_PAINT => unsafe { let mut p = PAINTSTRUCT::default(); let d = BeginPaint(h, &mut p); if h == shade { block(d, COLORREF(0), 0, 0, size(h).0, size(h).1); } let _ = EndPaint(h, &p); },
        WM_LBUTTONDOWN => if h == shade { shut(); },
        WM_LBUTTONUP => match hit() { Some(Hit::Shut) => { shut(); } Some(Hit::From) => { f(|p| if let Some(b) = &mut p.share { b.from = !b.from; }); draw(); } Some(Hit::Copy) => if let Some(Some(s)) = f(|p| p.share.as_ref().map(|b| link(&b.id, b.at, b.from))) { watch::browser(4, &s); }, None => {} },
        WM_SETCURSOR if f(|p| p.share.as_ref().is_some_and(|b| b.hot.is_some())) == Some(true) => { unsafe { SetCursor(LoadCursorW(None, IDC_HAND).ok()); } return Some(LRESULT(1)); }
        WM_LBUTTONDBLCLK | WM_RBUTTONUP | WM_MOUSEWHEEL => {}
        _ => return None }
    Some(LRESULT(0))
}
#[cfg(test)]
mod tests { #[test] fn links() { for (from, at) in [(false, 0), (true, 15)] { let u = super::link("jNQXAC9IVRw", 15, from); assert_eq!(super::video(&u).map(|v| (v.0, v.2 as u32)), Some(("jNQXAC9IVRw".to_string(), at)), "{u}"); } } }
