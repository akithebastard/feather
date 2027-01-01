//! A picture of each page that was put away, shown at once while the page itself opens again.
//! The files are sealed to this Windows account, like the passwords, and go when their tab goes.
use crate::{app, engine::View, later_in, store, vault};
use std::{cell::Cell, hash::{DefaultHasher, Hash, Hasher}, path::PathBuf, rc::Rc};
use webview2_com::{CapturePreviewCompletedHandler, Microsoft::Web::WebView2::Win32::*};
use windows::{core::*, Win32::{Foundation::*, Graphics::{Gdi::*, Imaging::*}, System::Com::*, UI::{Shell::SHCreateMemStream, WindowsAndMessaging::*}}};

fn dir() -> PathBuf { store::home().join("photos") }
fn name(url: &str) -> String { let mut h = DefaultHasher::new(); url.hash(&mut h); format!("{:016x}", h.finish()) }
/// Only a page that is showing can be pictured. `then` comes in a moment, also when the engine never answers.
pub fn take(v: &View, url: &str, then: impl FnOnce() + 'static) {
    let then = Rc::new(Cell::new(Some(then))); let go = move || if let Some(f) = then.take() { f() };
    let Some(s) = (unsafe { SHCreateMemStream(None) }).filter(|_| url != "web:passwords" && !app(|a| a.private)) else { return go() };
    let h = app(|a| a.hwnd); let (out, to, end) = (s.clone(), dir().join(name(url)), go.clone());
    let done = CapturePreviewCompletedHandler::create(Box::new(move |hr| {
        if hr.is_ok() { if let Some(b) = read(&out).and_then(|b| vault::windows_seal(&b, true)) { let _ = std::fs::create_dir_all(dir()); let _ = std::fs::write(to, b); } }
        let _w = crate::enter(h); crate::later(crate::Later::Do(Box::new(end))); Ok(())
    }));
    if unsafe { v.web.CapturePreview(COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_JPEG, &s, &done) }.is_err() { return go(); }
    // The picture is of the next redraw, and a page where nothing moves has none coming: one faint dot that moves for a moment makes some.
    let _ = unsafe { v.web.ExecuteScript(w!("{const d=document.createElement('div');d.style.cssText='position:fixed;left:0;top:0;width:1px;height:1px;opacity:.01;background:#888;pointer-events:none';document.documentElement.append(d);let n=0;const go=()=>{d.style.left=n%2+'px';if(++n<30)requestAnimationFrame(go);else d.remove()};go()}"), None) };
    later_in(800, go);
}
fn read(s: &IStream) -> Option<Vec<u8>> { unsafe {
    let mut n = 0; s.Seek(0, STREAM_SEEK_END, Some(&mut n)).ok()?; s.Seek(0, STREAM_SEEK_SET, None).ok()?; if n == 0 || n > 20_000_000 { return None; }
    let mut b = vec![0u8; n as usize]; let mut got = 0; s.Read(b.as_mut_ptr() as _, n as u32, Some(&mut got)).ok().ok()?; (got as u64 == n).then_some(b)
} }

pub struct Cover { hwnd: HWND, bits: HBITMAP, tab: u64 }
/// Lays the picture over the page area. False: there is none.
pub fn show(tab: u64, url: &str) -> bool {
    hide(None); let h = app(|a| a.hwnd); let mut r = RECT::default(); unsafe { let _ = GetClientRect(h, &mut r); } let top = app(|a| if a.full.is_some() { 0 } else { crate::head(a) }); let (w, high) = (r.right, r.bottom - top); if w < 1 || high < 1 { return false; }
    let Some(bits) = std::fs::read(dir().join(name(url))).ok().and_then(|b| vault::windows_seal(&b, false)).and_then(|b| bitmap(&b, w, high).ok()) else { return false };
    lay(tab, bits)
}
pub fn lay(tab: u64, bits: HBITMAP) -> bool {
    let h = app(|a| a.hwnd); let mut b = BITMAP::default(); unsafe { GetObjectW(bits.into(), size_of::<BITMAP>() as i32, Some(&mut b as *mut _ as _)); } let (w, high) = (b.bmWidth, b.bmHeight); let top = app(|a| if a.full.is_some() { 0 } else { crate::head(a) });
    unsafe {
        let Ok(c) = CreateWindowExW(WS_EX_NOPARENTNOTIFY, w!("STATIC"), None, WS_CHILD | WS_CLIPSIBLINGS | WINDOW_STYLE(0xE /* SS_BITMAP */), 0, top, w, high, Some(h), None, None, None) else { let _ = DeleteObject(bits.into()); return false };
        SendMessageW(c, 0x172 /* STM_SETIMAGE */, None, Some(LPARAM(bits.0 as isize))); let _ = SetWindowPos(c, Some(HWND_TOP), 0, top, w, high, SWP_NOACTIVATE | SWP_SHOWWINDOW); let _ = UpdateWindow(c);
        app(|a| a.cover = Some(Cover { hwnd: c, bits, tab }));
    } true
}
pub fn covers(tab: u64) -> bool { app(|a| a.cover.as_ref().is_some_and(|c| c.tab == tab)) }
/// Takes the picture away, only if it is this tab's when one is named.
pub fn hide(tab: Option<u64>) { if let Some(c) = app(|a| a.cover.take_if(|c| tab.is_none_or(|t| t == c.tab))) { unsafe { let _ = DestroyWindow(c.hwnd); let _ = DeleteObject(c.bits.into()); } } }
/// As wide as the window, from the top; what is missing below stays in our own colour.
fn bitmap(b: &[u8], w: i32, high: i32) -> Result<HBITMAP> { unsafe {
    let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?; let s = SHCreateMemStream(Some(b)).ok_or(E_FAIL)?;
    let frame = f.CreateDecoderFromStream(&s, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?; let (mut iw, mut ih) = (0, 0); frame.GetSize(&mut iw, &mut ih)?;
    let mut from: IWICBitmapSource = frame.cast()?; if iw as i32 != w { let z = f.CreateBitmapScaler()?; ih = (ih as u64 * w as u64 / iw.max(1) as u64).max(1) as u32; z.Initialize(&from, w as u32, ih, WICBitmapInterpolationModeLinear)?; from = z.cast()?; }
    let c = f.CreateFormatConverter()?; c.Initialize(&from, &GUID_WICPixelFormat32bppBGR, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
    let i = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -high, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
    let mut p = std::ptr::null_mut(); let m = CreateDIBSection(None, &i, DIB_RGB_COLORS, &mut p, None, 0)?; let all = std::slice::from_raw_parts_mut(p as *mut u8, (w * high * 4) as usize);
    let k = app(|a| a.look.back.0); for x in all.chunks_exact_mut(4) { x.copy_from_slice(&[(k >> 16) as u8, (k >> 8) as u8, k as u8, 0]); }
    let n = high.min(ih as i32); if let Err(e) = c.CopyPixels(&WICRect { X: 0, Y: 0, Width: w, Height: n }, w as u32 * 4, &mut all[..(w * n * 4) as usize]) { let _ = DeleteObject(m.into()); return Err(e); }
    Ok(m)
} }
/// Pictures no open tab needs any more; `all` when the user clears what the browser remembers.
pub fn tidy(all: bool) {
    if !all && app(|a| a.private) { return; } // the pictures are the other window's
    let keep: Vec<String> = if all { vec![] } else { app(|a| a.all().map(|t| name(&t.url)).chain(a.kept.iter().map(|k| name(&k.0))).collect()) };
    for f in std::fs::read_dir(dir()).into_iter().flatten().flatten() { if !keep.iter().any(|k| f.file_name() == **k) { let _ = std::fs::remove_file(f.path()); } }
}
