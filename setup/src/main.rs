//! Feather's installer and uninstaller: one small window in the browser's own look.
//! As Uninstall.exe or with `--uninstall` it removes Feather. `--into <folder>` only tries it out there.
#![windows_subsystem = "windows"]
mod work;
use std::{path::PathBuf, sync::{atomic::{AtomicU32, AtomicU8, Ordering::Relaxed}, Mutex}, time::{Duration, Instant}};
use windows::{core::*, Win32::{Foundation::*, Graphics::{Dwm::*, Gdi::*}, System::{Com::*, LibraryLoader::GetModuleHandleW}, UI::{Controls::*, HiDpi::*, Input::KeyboardAndMouse::*, Shell::ShellExecuteW, WindowsAndMessaging::*}}};
use work::Place;

const WIDE: i32 = 620; const HIGH: i32 = 280; const LEFT: i32 = 212; const RIGHT: i32 = 580;
const BACK: COLORREF = rgb(0x1d1d1f); const CARD: COLORREF = rgb(0x2b2b2e); const HOT: COLORREF = rgb(0x3a3a3e); const INK: COLORREF = rgb(0xd2d2d6); const SOFT: COLORREF = rgb(0x94949a); const MARK: COLORREF = rgb(0xf2f2f4);
const PHRASES: [&str; 8] = ["Floating…", "Catching the wind…", "Preening feathers…", "Shedding extra weight…", "Gliding over the clouds…", "Tickling your PC…", "Folding the wings…", "Landing softly…"];
const fn rgb(c: u32) -> COLORREF { COLORREF((c & 255) << 16 | c & 0xff00 | c >> 16) }

// Where things stand. The work runs on its own thread and only writes these.
const ASK: u8 = 0; const BUSY: u8 = 1; const DONE: u8 = 2; const FAILED: u8 = 3;
static STAGE: AtomicU8 = AtomicU8::new(ASK);
/// How far the work is, in thousandths.
static GOAL: AtomicU32 = AtomicU32::new(0);
static NOTE: Mutex<String> = Mutex::new(String::new());
fn note(s: &str) { *NOTE.lock().unwrap() = s.into(); }

#[derive(Clone, Copy, PartialEq)]
enum Hit { None, Main, Second, Toggle, Shut }
struct Win { removing: bool, place: (PathBuf, bool), on: bool, hot: Hit, bar: f32, since: Instant, fonts: [HFONT; 4], icon: HICON, dpi: i32, seen: u8 }
thread_local! { static WIN: std::cell::RefCell<Option<Win>> = const { std::cell::RefCell::new(None) }; }
fn win<T>(f: impl FnOnce(&mut Win) -> T) -> T { WIN.with(|w| f(w.borrow_mut().as_mut().unwrap())) }
impl Win {
    fn px(&self, n: i32) -> i32 { n * self.dpi / 96 }
    fn rect(&self, l: i32, t: i32, r: i32, b: i32) -> RECT { RECT { left: self.px(l), top: self.px(t), right: self.px(r), bottom: self.px(b) } }
    /// What the buttons say; an empty one is not there.
    fn labels(&self) -> (&'static str, &'static str) { match (STAGE.load(Relaxed), self.removing) { (ASK, false) => ("Install", ""), (ASK, true) => ("Remove", "Keep it"), (DONE, _) => ("Done!", ""), (FAILED, _) => ("Try again", "Close"), _ => ("", "") } }
    fn toggle(&self) -> &'static str { match (STAGE.load(Relaxed), self.removing) { (DONE, false) => "Open Feather after closing", (ASK, true) => "Also delete my bookmarks, passwords and logins", _ => "" } }
    fn place_of(&self, h: Hit) -> RECT { match h { Hit::Main => self.rect(RIGHT - 124, 206, RIGHT, 242), Hit::Second => self.rect(RIGHT - 236, 206, RIGHT - 134, 242), Hit::Toggle => self.rect(LEFT, 150, RIGHT, 184), Hit::Shut => self.rect(WIDE - 46, 0, WIDE, 34), Hit::None => RECT::default() } }
    fn hit(&self, x: i32, y: i32) -> Hit {
        let (a, b) = self.labels(); let live = |h| match h { Hit::Main => !a.is_empty(), Hit::Second => !b.is_empty(), Hit::Toggle => !self.toggle().is_empty(), _ => STAGE.load(Relaxed) != BUSY };
        [Hit::Main, Hit::Second, Hit::Toggle, Hit::Shut].into_iter().find(|h| { let r = self.place_of(*h); live(*h) && x >= r.left && x < r.right && y >= r.top && y < r.bottom }).unwrap_or(Hit::None)
    }
}

// ---- drawing ----
struct Canvas { dc: HDC, bits: *mut u32, w: i32, h: i32 }
fn blend(p: &mut u32, c: COLORREF, a: u32) { let ink = [c.0 >> 16 & 255, c.0 >> 8 & 255, c.0 & 255]; let m = |i: usize| ((*p >> (8 * i) & 255) * (256 - a) + ink[i] * a) >> 8; *p = m(0) | m(1) << 8 | m(2) << 16; }
impl Canvas {
    /// A box with smooth round corners, which GDI does not draw.
    fn round(&self, r: &RECT, rad: i32, c: COLORREF) { unsafe {
        let _ = GdiFlush(); let rad = rad.min((r.right - r.left) / 2).min((r.bottom - r.top) / 2).max(0) as f32;
        for y in r.top.max(0)..r.bottom.min(self.h) { for x in r.left.max(0)..r.right.min(self.w) {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5); let (dx, dy) = (fx - fx.clamp(r.left as f32 + rad, r.right as f32 - rad), fy - fy.clamp(r.top as f32 + rad, r.bottom as f32 - rad));
            let a = if dx == 0.0 || dy == 0.0 { 256 } else { ((rad - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0) * 256.0) as u32 };
            blend(&mut *self.bits.add((y * self.w + x) as usize), c, a); // both loops are cut to the picture's size
        } }
    } }
    fn text(&self, r: RECT, s: &str, c: COLORREF, f: HFONT, how: DRAW_TEXT_FORMAT) { let (mut r, mut s) = (r, s.encode_utf16().collect::<Vec<_>>()); if s.is_empty() { return; } unsafe { SelectObject(self.dc, f.into()); SetTextColor(self.dc, c); SetBkMode(self.dc, TRANSPARENT); DrawTextW(self.dc, &mut s, &mut r, how | DT_NOPREFIX); } }
}
fn paint(c: &Canvas, a: &Win) {
    let (stage, line, t) = (STAGE.load(Relaxed), DT_SINGLELINE | DT_VCENTER | DT_LEFT, a.since.elapsed().as_secs_f32()); let [big, font, small, signs] = a.fonts;
    c.round(&RECT { left: 0, top: 0, right: c.w, bottom: c.h }, 0, BACK); c.round(&a.rect(28, 50, 184, 230), a.px(20), CARD);
    let up = if stage == BUSY { (t * 2.2).sin() * 5.0 } else { 0.0 }; // the feather floats while it works
    unsafe { let _ = GdiFlush(); let _ = DrawIconEx(c.dc, a.px(46), a.px(80) + (up * a.dpi as f32 / 96.0) as i32, a.icon, a.px(120), a.px(120), 0, None, DI_NORMAL); }
    if stage != BUSY { let r = a.place_of(Hit::Shut); if a.hot == Hit::Shut { c.round(&r, 0, rgb(0xc42b1c)); } c.text(r, "\u{E8BB}", if a.hot == Hit::Shut { rgb(0xffffff) } else { SOFT }, signs, DT_SINGLELINE | DT_VCENTER | DT_CENTER); }
    let n = NOTE.lock().unwrap().clone(); let (title, say) = match (stage, a.removing) {
        (ASK, false) => ("Feather", "The lightweight browser"), (ASK, true) => ("Remove Feather?", "What you saved stays, unless you say otherwise."),
        (BUSY, false) => (PHRASES[(t / 1.3) as usize % PHRASES.len()], ""), (BUSY, true) => ("Flying away…", ""), (DONE, false) => ("Feather is ready", "Light as promised."), (DONE, true) => ("Feather is gone", "Safe travels."), _ => ("That did not work", "") };
    c.text(a.rect(LEFT, 54, RIGHT, 92), title, INK, big, line); c.text(a.rect(LEFT, 94, RIGHT, 116), say, SOFT, font, line | DT_END_ELLIPSIS);
    if stage == FAILED { c.text(a.rect(LEFT, 98, RIGHT, 190), &n, SOFT, font, DT_WORDBREAK | DT_LEFT); }
    if stage == ASK && !a.removing { c.text(a.rect(LEFT, 132, RIGHT, 184), concat!("Version ", env!("CARGO_PKG_VERSION"), " for Windows 10 and 11.\nInstalls only for you, no administrator needed."), SOFT, small, DT_WORDBREAK | DT_LEFT); }
    if stage == BUSY { let b = a.rect(LEFT, 126, RIGHT, 136); c.round(&b, a.px(5), HOT); let w = ((b.right - b.left) as f32 * a.bar) as i32; if w > a.px(6) { c.round(&RECT { right: b.left + w, ..b }, a.px(5), MARK); }
        c.text(a.rect(LEFT, 146, RIGHT, 168), &n, SOFT, small, line | DT_END_ELLIPSIS); c.text(a.rect(LEFT, 146, RIGHT, 168), &format!("{} %", (a.bar * 100.0).round()), SOFT, small, DT_SINGLELINE | DT_VCENTER | DT_RIGHT); }
    let s = a.toggle(); if !s.is_empty() { let k = a.rect(LEFT, 157, LEFT + 38, 177); c.round(&k, a.px(10), if a.on { MARK } else { HOT }); let x = if a.on { LEFT + 21 } else { LEFT + 3 }; c.round(&a.rect(x, 160, x + 14, 174), a.px(7), if a.on { BACK } else { SOFT }); c.text(a.rect(LEFT + 50, 150, RIGHT, 184), s, INK, font, line); }
    let (one, two) = a.labels(); for (h, s, back, ink) in [(Hit::Main, one, if a.hot == Hit::Main { rgb(0xffffff) } else { rgb(0xe2e2e6) }, BACK), (Hit::Second, two, if a.hot == Hit::Second { HOT } else { CARD }, INK)] { if !s.is_empty() { let r = a.place_of(h); c.round(&r, a.px(18), back); c.text(r, s, ink, font, DT_SINGLELINE | DT_VCENTER | DT_CENTER); } }
}

// ---- the work ----
/// One step: says what it is, does it, and stays long enough to be read.
fn step<T>(say: &str, goal: u32, f: impl FnOnce() -> std::result::Result<T, String>) -> std::result::Result<T, String> { note(say); let t = Instant::now(); let r = f()?; GOAL.store(goal, Relaxed); std::thread::sleep(Duration::from_millis(900).saturating_sub(t.elapsed())); Ok(r) }
fn install(p: &Place) -> std::result::Result<(), String> {
    let first = !p.app().exists(); step("Checking Windows", 120, work::check_windows)?;
    let have = step("Looking for Microsoft WebView2", 260, || Ok(work::webview()))?; step("Checking free space", 360, || work::check_space(p, have.is_some()))?;
    if have.is_none() { step("Getting Microsoft WebView2, this can take a few minutes", 700, work::add_webview)?; }
    step("Copying Feather", 840, || work::files(p))?; step("Adding shortcuts", 1000, || work::announce(p, first))
}
fn start() {
    let (removing, place, data) = win(|w| { w.since = Instant::now(); w.bar = 0.0; (w.removing, w.place.clone(), w.on) }); GOAL.store(0, Relaxed); STAGE.store(BUSY, Relaxed);
    std::thread::spawn(move || {
        unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); } let p = Place { dir: place.0, trial: place.1 };
        let r = if removing { step("Removing Feather", 1000, || work::remove(&p, data)) } else { install(&p) };
        match r { Ok(()) => STAGE.store(DONE, Relaxed), Err(e) => { note(&e); STAGE.store(FAILED, Relaxed); } }
    });
}
fn act(h: HWND, what: Hit) { unsafe { match (what, STAGE.load(Relaxed)) {
    (Hit::Main, ASK | FAILED) => start(),
    (Hit::Main, DONE) => { let (open, p) = win(|w| (w.on && !w.removing, w.place.0.join("Feather.exe"))); if open { ShellExecuteW(None, w!("open"), &HSTRING::from(p.as_path()), None, &HSTRING::from(p.parent().unwrap_or(&p)), SW_SHOWNORMAL); } let _ = DestroyWindow(h); }
    (Hit::Second | Hit::Shut, s) if s != BUSY => { let _ = DestroyWindow(h); } (Hit::Toggle, _) => win(|w| w.on = !w.on), _ => {} } let _ = InvalidateRect(Some(h), None, false); } }

unsafe extern "system" fn window(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if WIN.with(|x| x.try_borrow().map_or(true, |x| x.is_none())) { return DefWindowProcW(h, m, w, l); } let at = (l.0 as i16 as i32, (l.0 >> 16) as i16 as i32);
    match m {
        WM_PAINT => { let mut p = PAINTSTRUCT::default(); let to = BeginPaint(h, &mut p); let mut r = RECT::default(); let _ = GetClientRect(h, &mut r);
            let i = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: r.right, biHeight: -r.bottom, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() }; let mut bits = std::ptr::null_mut();
            if let Ok(b) = CreateDIBSection(Some(to), &i, DIB_RGB_COLORS, &mut bits, None, 0) { let dc = CreateCompatibleDC(Some(to)); let old = SelectObject(dc, b.into()); win(|a| paint(&Canvas { dc, bits: bits as _, w: r.right, h: r.bottom }, a)); let _ = BitBlt(to, 0, 0, r.right, r.bottom, Some(dc), 0, 0, SRCCOPY); SelectObject(dc, old); let _ = DeleteObject(b.into()); let _ = DeleteDC(dc); } let _ = EndPaint(h, &p); }
        WM_ERASEBKGND => return LRESULT(1),
        WM_TIMER => { // drawn all the time only while it works, and once when that ends
            let stage = STAGE.load(Relaxed); if win(|a| { let goal = GOAL.load(Relaxed) as f32 / 1000.0; if stage == BUSY { a.bar += (goal - a.bar).max(0.0) * 0.09; if goal < 1.0 { a.bar = (a.bar + 0.0002).min(0.97); } } std::mem::replace(&mut a.seen, stage) != stage || stage == BUSY }) { let _ = InvalidateRect(Some(h), None, false); } }
        WM_MOUSEMOVE => { if win(|a| { let x = a.hit(at.0, at.1); std::mem::replace(&mut a.hot, x) != x }) { let _ = InvalidateRect(Some(h), None, false); } let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 }; let _ = TrackMouseEvent(&mut t); }
        0x2A3 /* WM_MOUSELEAVE */ => { win(|a| a.hot = Hit::None); let _ = InvalidateRect(Some(h), None, false); }
        WM_LBUTTONDOWN if win(|a| a.hit(at.0, at.1)) == Hit::None => { let _ = ReleaseCapture(); SendMessageW(h, WM_NCLBUTTONDOWN, Some(WPARAM(HTCAPTION as usize)), Some(LPARAM(0))); } // the window moves by any empty place
        WM_LBUTTONUP => act(h, win(|a| a.hit(at.0, at.1))),
        WM_KEYDOWN => match VIRTUAL_KEY(w.0 as u16) { VK_RETURN => act(h, Hit::Main), VK_ESCAPE => act(h, Hit::Shut), VK_SPACE if win(|a| !a.toggle().is_empty()) => act(h, Hit::Toggle), _ => {} },
        WM_CLOSE if STAGE.load(Relaxed) == BUSY => {} // half an installation helps nobody
        WM_DESTROY => PostQuitMessage(0),
        _ => return DefWindowProcW(h, m, w, l),
    } LRESULT(0)
}

fn main() -> Result<()> { unsafe {
    // It is started from the downloads folder: libraries lying there must not get in.
    { use windows::Win32::System::LibraryLoader::*; let _ = SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32); let _ = SetDllDirectoryW(windows::core::w!("")); }
    let args: Vec<_> = std::env::args_os().skip(1).collect(); let into = args.iter().position(|a| a == "--into").and_then(|i| args.get(i + 1)).map(PathBuf::from);
    let removing = args.iter().any(|a| a == "--uninstall") || std::env::current_exe().is_ok_and(|e| e.file_name().is_some_and(|n| n.eq_ignore_ascii_case("Uninstall.exe")));
    let place = into.map_or_else(Place::usual, |dir| Place { dir, trial: true }); if removing && work::from_elsewhere(&place) { return Ok(()); }
    let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2); let me: HINSTANCE = GetModuleHandleW(None)?.into(); let dpi = GetDpiForSystem() as i32; let px = |n: i32| n * dpi / 96;
    let face = if work::build() >= 22000 { [w!("Segoe UI Variable Display Semib"), w!("Segoe UI Variable Text"), w!("Segoe UI Variable Text"), w!("Segoe Fluent Icons")] } else { [w!("Segoe UI Semibold"), w!("Segoe UI"), w!("Segoe UI"), w!("Segoe MDL2 Assets")] };
    let make = |size: i32, name: PCWSTR| CreateFontW(-px(size), 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, name); let fonts = [make(26, face[0]), make(14, face[1]), make(12, face[2]), make(10, face[3])];
    let sized = |n: i32| LoadIconWithScaleDown(Some(me), PCWSTR(1 as _), n, n).unwrap_or_default();
    RegisterClassExW(&WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, style: CS_DROPSHADOW, lpfnWndProc: Some(window), hInstance: me, hIcon: sized(px(32)), hIconSm: sized(px(16)), hCursor: LoadCursorW(None, IDC_ARROW)?, lpszClassName: w!("FeatherSetup"), ..Default::default() });
    WIN.with(|w| *w.borrow_mut() = Some(Win { removing, on: !removing, hot: Hit::None, bar: 0.0, since: Instant::now(), fonts, icon: sized(px(120)), dpi, seen: ASK, place: (place.dir, place.trial) }));
    let h = CreateWindowExW(WS_EX_APPWINDOW, w!("FeatherSetup"), if removing { w!("Remove Feather") } else { w!("Feather Setup") }, WS_POPUP | WS_MINIMIZEBOX | WS_SYSMENU, (GetSystemMetrics(SM_CXSCREEN) - px(WIDE)) / 2, (GetSystemMetrics(SM_CYSCREEN) - px(HIGH)) / 2, px(WIDE), px(HIGH), None, None, Some(me), None)?;
    let _ = work::DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE.0, &(DWMWCP_ROUND.0 as u32), 4); let _ = work::DwmSetWindowAttribute(h, DWMWA_BORDER_COLOR.0, &HOT.0, 4);
    let _ = ShowWindow(h, SW_SHOWNORMAL); let _ = SetForegroundWindow(h); SetTimer(Some(h), 1, 16, None); let mut m = MSG::default(); while GetMessageW(&mut m, None, 0, 0).as_bool() { let _ = TranslateMessage(&m); DispatchMessageW(&m); } Ok(())
} }
