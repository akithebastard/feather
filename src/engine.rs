//! The web engine, one view per awake tab. A tab nobody looks at is closed here completely and opened again,
//! at the same place, when it is needed. With no awake tab left the whole engine quits.
use crate::{addons, app, layout, pages, panel, photo, redraw, store, vault, App, Tab, HOME};
use std::time::Instant;
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{core::{Result, *}, Win32::{Foundation::POINT, System::Com::CoTaskMemFree, UI::Input::KeyboardAndMouse::*}};

#[derive(Clone)]
pub struct View { pub ctl: ICoreWebView2Controller, pub web: ICoreWebView2 }
pub struct Opener { args: ICoreWebView2NewWindowRequestedEventArgs, wait: ICoreWebView2Deferral }
/// No page comes for this link. The one it is on waits for this answer.
impl Opener { pub fn decline(self) { unsafe { let _ = self.args.SetHandled(true); let _ = self.wait.Complete(); } } }

/// Seconds a tab stays awake after it was last looked at; the variable is for tests.
fn awake() -> u64 { std::env::var("FEATHER_AWAKE").ok().and_then(|s| s.parse().ok()).unwrap_or_else(|| app(|a| a.prefs.sleep)) }

// Notes what the user typed or changed in a page and which calls it opened: what would be lost by putting it away.
const WATCH: PCWSTR = w!("(()=>{const K=Symbol.for('wf'),me={calls:[],typed:new Set};let to=me;try{if(top!==self&&top[K])to=top[K]}catch(e){}Object.defineProperty(window,K,{value:me});const note=e=>{if(e.isTrusted){const t=e.composedPath()[0];if(t&&t.nodeType===1&&t.type!=='search')to.typed.add(t)}};addEventListener('input',note,true);addEventListener('change',note,true);addEventListener('submit',e=>{if(e.isTrusted)to.typed.clear()},true);const P=window.RTCPeerConnection;if(P)window.RTCPeerConnection=new Proxy(P,{construct(t,a,n){const c=Reflect.construct(t,a,n);to.calls.push(new WeakRef(c));return c}})})()");
// "1" = something would be lost, else "0"; then the place on the page and the session's storage.
const ASK: PCWSTR = w!("(()=>{let b=0,s='';try{const w=window[Symbol.for('wf')];if(w){for(const e of w.typed){if(!e.isConnected)w.typed.delete(e);else if(e.isContentEditable?e.innerText.trim():e.type==='checkbox'||e.type==='radio'||e.value)b=1}for(const r of w.calls){const c=r.deref();if(c&&c.connectionState!=='closed'&&c.connectionState!=='failed')b=1}}if(document.pointerLockElement||document.pictureInPictureElement)b=1;s=JSON.stringify(sessionStorage);if(s.length>300000)b=1;s=s==='{}'?'':encodeURIComponent(s).replace(/'/g,'%27')}catch(e){}return b+'|'+Math.round(scrollX)+'|'+Math.round(scrollY)+'|'+s})()");

fn take(f: impl FnOnce(*mut PWSTR) -> Result<()>) -> String {
    let mut p = PWSTR::null();
    if f(&mut p).is_err() || p.is_null() { return String::new(); }
    unsafe { let s = p.to_string().unwrap_or_default(); CoTaskMemFree(Some(p.0 as _)); s }
}
fn flag(f: impl FnOnce(*mut BOOL) -> Result<()>) -> bool { let mut b = BOOL(0); f(&mut b).is_ok() && b.as_bool() }
fn tab<R>(id: u64, f: impl FnOnce(&mut Tab) -> R) -> Option<R> { app(|a| a.all_mut().find(|t| t.id == id).map(f)) }
pub fn view(id: u64) -> Option<View> { tab(id, |t| t.view.clone()).flatten() }

pub fn wake(id: u64) {
    if tab(id, |t| t.film.is_some()) == Some(true) || tab(id, |t| t.view.is_none().then(|| t.url.clone())).flatten().is_some_and(|u| crate::film::open(id, &u)) { return; }
    if tab(id, |t| if t.view.is_some() || t.waking { true } else { t.waking = true; false }) != Some(false) { return; }
    match app(|a| a.env.clone()) { Some(e) => open(&e, id), None => start() }
}
// A view made ahead for the tab that is probably opened next. It is gone again after a few seconds without use.
thread_local! { static SPARE: std::cell::RefCell<(bool, Option<(ICoreWebView2Controller, Instant)>)> = const { std::cell::RefCell::new((false, None)) }; }
pub fn spare() {
    if app(|a| a.private) || SPARE.with(|s| { let mut s = s.borrow_mut(); if let Some(x) = &mut s.1 { x.1 = Instant::now(); } s.1.is_some() || std::mem::replace(&mut s.0, true) }) { return; }
    match app(|a| a.env.clone()) { Some(e) => make_spare(&e), None => start() }
}
fn make_spare(env: &ICoreWebView2Environment) {
    let done = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(|_, ctl| { SPARE.with(|s| *s.borrow_mut() = (false, ctl.map(|c| { unsafe { let _ = c.SetIsVisible(false); } (c, Instant::now()) }))); Ok(()) }));
    if unsafe { env.CreateCoreWebView2Controller(app(|a| a.hwnd), &done) }.is_err() { SPARE.with(|s| s.borrow_mut().0 = false); }
}
fn take_spare() -> Option<ICoreWebView2Controller> { SPARE.with(|s| s.borrow_mut().1.take()).map(|s| s.0) }
/// The cookies YouTube has here, as one line. Nothing at all if nobody is logged in.
pub fn cookies(web: &ICoreWebView2, then: impl FnOnce(String) + 'static) {
    let then = std::rc::Rc::new(std::cell::Cell::new(Some(then))); let same = then.clone();
    let done = GetCookiesCompletedHandler::create(Box::new(move |_, l| { let mut s = String::new(); let mut known = false; if let Some(l) = l { let mut n = 0; unsafe { let _ = l.Count(&mut n); for i in 0..n { if let Ok(c) = l.GetValueAtIndex(i) { let (mut k, mut v) = (PWSTR::null(), PWSTR::null()); if c.Name(&mut k).is_err() || c.Value(&mut v).is_err() { continue; } let (k, v) = (take_pwstr(k), take_pwstr(v)); known |= k == "SAPISID" || k == "__Secure-3PAPISID"; if !s.is_empty() { s += "; "; } s += &format!("{k}={v}"); } } } } if let Some(t) = same.take() { t(if known { s } else { String::new() }); } Ok(()) }));
    if unsafe { web.cast::<ICoreWebView2_2>().and_then(|w| w.CookieManager()).and_then(|m| m.GetCookies(w!("https://www.youtube.com/"), &done)) }.is_err() { if let Some(t) = then.take() { t(String::new()); } }
}
/// The same for a player that started without a page. The engine starts for it if it must, and ends again.
pub fn login(id: u64) { let _w = crate::of_tab(id); // A tab that is put away never answers.
    let up = |v: &View| unsafe { let mut s = BOOL(0); v.web.cast::<ICoreWebView2_3>().is_ok_and(|w| w.IsSuspended(&mut s).is_ok()) && !s.as_bool() }; if let Some(v) = app(|a| a.all().filter_map(|t| t.view.clone()).collect::<Vec<_>>()).into_iter().find(up) { return cookies(&v.web, move |s| crate::later(crate::Later::Do(Box::new(move || crate::film::lend(id, s))))); } if app(|a| a.private) { return crate::film::lend(id, String::new()); } spare(); borrow(id, 100); }
fn borrow(id: u64, left: u32) { let _w = crate::of_tab(id); match SPARE.with(|s| s.borrow().1.as_ref().map(|c| c.0.clone())) { Some(c) => match unsafe { c.CoreWebView2() } { Ok(w) => cookies(&w, move |s| crate::later(crate::Later::Do(Box::new(move || { crate::film::lend(id, s); let _w = crate::of_tab(id); drop_spare(0); })))), Err(_) => crate::film::lend(id, String::new()) }, None if left > 0 => crate::later_in(100, move || borrow(id, left - 1)), None => crate::film::lend(id, String::new()) } }
pub fn drop_spare(after: u64) { if let Some(c) = SPARE.with(|s| s.borrow_mut().1.take_if(|x| x.1.elapsed().as_secs() >= after)) { unsafe { let _ = c.0.Close(); } quit_if_unused(); } }
fn start() {
    if app(|a| std::mem::replace(&mut a.starting, true)) { return; }
    if !app(|a| a.private) { addons::put_in_place(false); vault::adopt(&store::home().join("engine").join("EBWebView")); }
    let opts = CoreWebView2EnvironmentOptions::default();
    unsafe { opts.set_are_browser_extensions_enabled(true); opts.set_is_custom_crash_reporting_enabled(true); /* crash reports stay on this PC */ }
    // FedCM is Google's "use this site with Google" box: while it is open it and the window take the keys from each other forever, and no click gets through. Sites without it show their own button.
    unsafe { opts.set_additional_browser_arguments(format!("--disable-features=FedCm {}", std::env::var("FEATHER_FLAGS").unwrap_or_default())); } // the variable is for tests
    let done = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(|hr, env| {
        let Some(env) = env else { return failed(hr) };
        let wait: Vec<u64> = app(|a| { a.starting = false; a.env = Some(env.clone()); a.all().filter(|t| t.waking).map(|t| t.id).collect() });
        for id in wait { open(&env, id); } if SPARE.with(|s| s.borrow().0) { make_spare(&env); }
        Ok(())
    }));
    let opts: ICoreWebView2EnvironmentOptions = opts.into();
    if let Err(e) = unsafe { CreateCoreWebView2EnvironmentWithOptions(None, &HSTRING::from(store::home().join("engine").as_path()), &opts, &done) } { let _ = failed(Err(e)); }
}
fn failed(hr: Result<()>) -> Result<()> {
    app(|a| { a.starting = false; a.env = None; for t in a.all_mut() { t.waking = false; } a.trouble = Some(format!("The web engine did not start: {}", hr.err().map_or(String::new(), |e| e.to_string()))); });
    redraw(); Ok(())
}
fn open(env: &ICoreWebView2Environment, id: u64) {
    let _w = crate::of_tab(id);
    if let Some(c) = take_spare() { if ready(id, &c).is_ok() { return; } tab(id, |t| t.view = None); unsafe { let _ = c.Close(); } } // a spare that went bad: make a new one
    let done = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |hr, ctl| {
        let Some(ctl) = ctl else { return failed(hr) };
        if let Err(e) = ready(id, &ctl) { tab(id, |t| { t.view = None; t.waking = false; }); unsafe { let _ = ctl.Close(); } return failed(Err(e)); }
        Ok(())
    }));
    let (h, private) = app(|a| (a.hwnd, a.private));
    let made = unsafe { if private { env.cast::<ICoreWebView2Environment10>().and_then(|e| { let o = e.CreateCoreWebView2ControllerOptions()?; o.SetIsInPrivateModeEnabled(true)?; e.CreateCoreWebView2ControllerWithOptions(h, &o, &done) }) } else { env.CreateCoreWebView2Controller(h, &done) } };
    if let Err(e) = made { let _ = failed(Err(e)); }
}

fn ready(id: u64, ctl: &ICoreWebView2Controller) -> Result<()> { unsafe {
    let _w = crate::of_tab(id); let web = ctl.CoreWebView2()?; ctl.SetParentWindow(app(|a| a.hwnd))?; // made ahead for another window, or the tab has moved since
    let Some((url, place, opener)) = tab(id, |t| (t.url.clone(), t.place.clone(), t.opener.take())) else { return ctl.Close() };
    app(|a| a.trouble = None);
    let mut token = 0;
    let set = web.Settings()?;
    // The engine's own pop-ups are off; Feather shows its own instead.
    set.SetIsStatusBarEnabled(false)?; set.SetAreDefaultScriptDialogsEnabled(false)?;
    if let Ok(s) = set.cast::<ICoreWebView2Settings4>() { s.SetIsPasswordAutosaveEnabled(false)?; s.SetIsGeneralAutofillEnabled(false)?; }
    if let Ok(p) = web.cast::<ICoreWebView2_13>().and_then(|w| w.Profile()) {
        if let Ok(p) = p.cast::<ICoreWebView2Profile7>() { if !app(|a| a.private) { extensions(&p); } }
    }
    tab(id, |t| t.script.clear()); dress(id, &web); // script numbers start again in each view, so the old one would name the new script
    web.add_WebMessageReceived(&WebMessageReceivedEventHandler::create(Box::new(move |_, a| { let _w = crate::of_tab(id);
        let Some(a) = a else { return Ok(()) }; let s = take(|p| a.TryGetWebMessageAsString(p));
        if s == "V" { crate::later(crate::Later::Do(Box::new(move || crate::unveil(id)))); return Ok(()); } // the page has painted
        if s == "S" { spare(); return Ok(()); } // the mouse is on a link that opens a new tab
        // From login.js; the engine says which site it came from.
        if let Some(w) = s.strip_prefix("W|") { if let Some(site) = vault::site(&take(|p| a.Source(p))) { let w: Vec<String> = w.split('\x1f').map(String::from).collect(); crate::later(crate::Later::Do(Box::new(move || crate::login_said(id, site, None, &w)))); } return Ok(()); }
        // Only our own pages know the key, and only while it is what the tab shows.
        if let Some((key, what)) = s.split_once('|') { if tab(id, |t| t.url.starts_with("web:")) == Some(true) && app(|a| a.key == key) { crate::later(crate::Later::Set(id, what.into())); } } Ok(())
    })), &mut token)?;
    if let Ok(w) = web.cast::<ICoreWebView2_4>() { w.add_FrameCreated(&FrameCreatedEventHandler::create(Box::new(move |_, a| { if let Some(f) = a.and_then(|a| a.Frame().ok()) { frame(id, &f); } Ok(()) })), &mut token)?; }
    web.AddScriptToExecuteOnDocumentCreated(WATCH, None)?; web.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(include_str!("login.js")), None)?;

    web.add_SourceChanged(&SourceChangedEventHandler::create(Box::new(move |w, _| { let _w = crate::of_tab(id);
        let Some(w) = w else { return Ok(()) };
        let (url, back, fwd) = (take(|p| w.Source(p)), flag(|p| w.CanGoBack(p)), flag(|p| w.CanGoForward(p)));
        let own = tab(id, |t| t.url.starts_with("web:") && url == "about:blank").unwrap_or(true);
        if !own && !url.is_empty() { tab(id, |t| { t.trail.moved(&url, back, fwd); if t.url.split('/').nth(2) != url.split('/').nth(2) { t.icon = None; } t.url = url; }); crate::address(); app(|a| a.dirty = true); film(id, &take(|p| w.Source(p))); }
        fit(id); redraw(); Ok(())
    })), &mut token)?;
    web.add_DocumentTitleChanged(&DocumentTitleChangedEventHandler::create(Box::new(move |w, _| { let _w = crate::of_tab(id);
        if let Some(w) = w { let s = take(|p| w.DocumentTitle(p)); tab(id, |t| t.title = s); app(|a| a.dirty = true); redraw(); }
        Ok(())
    })), &mut token)?;
    web.add_NavigationStarting(&NavigationStartingEventHandler::create(Box::new(move |w, a| { let _w = crate::of_tab(id);
        if let (Some(w), Some(a)) = (&w, &a) { if let Some(to) = secure(id, a) { a.SetCancel(true)?; return w.Navigate(&HSTRING::from(to)); } if film(id, &take(|p| a.Uri(p))) { return a.SetCancel(true); } if let Some(to) = light_youtube(&take(|p| a.Uri(p))) { a.SetCancel(true)?; return w.Navigate(&HSTRING::from(to)); } if let Some(to) = plain(&take(|p| a.Uri(p))).filter(|_| tab(id, |t| t.plain.replace(Instant::now()).is_none_or(|x| x.elapsed().as_secs() > 20)) == Some(true)) { a.SetCancel(true)?; return w.Navigate(&HSTRING::from(to)); } darken(w, &take(|p| a.Uri(p))); }
        if let Some(v) = view(id) { behind(&v.ctl, true); } crate::later(crate::Later::Do(Box::new(move || crate::hide_offer(id)))); tab(id, |t| { t.dialogs = 0; t.loading = true; t.capture = false; }); redraw(); Ok(())
    })), &mut token)?;
    if let Ok(w) = web.cast::<ICoreWebView2_2>() { w.add_DOMContentLoaded(&DOMContentLoadedEventHandler::create(Box::new(move |web2, _| { let _w = crate::of_tab(id); if let Some(v) = view(id) { behind(&v.ctl, false); } if let Some(p) = tab(id, |t| t.place.clone().filter(|p| p.url == t.url)).flatten() { put(web2.as_ref(), &p); } crate::later(crate::Later::Do(Box::new(move || { crate::later_in(90, move || crate::unveil(id)); crate::uncover(id, 600); }))); Ok(()) })), &mut token)?; }
    web.add_ContentLoading(&ContentLoadingEventHandler::create(Box::new(move |_, a| { let _w = crate::of_tab(id); if a.is_some_and(|a| !flag(|p| a.IsErrorPage(p))) && tab(id, |t| { t.up = None; t.hops = 0; t.broken.take() }).flatten().is_some() { layout(); redraw(); } Ok(()) })), &mut token)?;
    web.add_NavigationCompleted(&NavigationCompletedEventHandler::create(Box::new(move |w, a| { let _w = crate::of_tab(id);
        let Some(w) = w else { return Ok(()) };
        if let Some(a) = a.filter(|a| !flag(|p| a.IsSuccess(p))) {
            let mut why = COREWEBVIEW2_WEB_ERROR_STATUS(0); a.WebErrorStatus(&mut why)?; if why == COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED { return Ok(()); }
            let mut code = 0; if let Ok(a) = a.cast::<ICoreWebView2NavigationCompletedEventArgs2>() { let _ = a.HttpStatusCode(&mut code); } // the site did answer, with an error
            let network = code == 0 && tab(id, |t| t.url.starts_with("web:")) == Some(false) && [COREWEBVIEW2_WEB_ERROR_STATUS_UNKNOWN, COREWEBVIEW2_WEB_ERROR_STATUS_SERVER_UNREACHABLE, COREWEBVIEW2_WEB_ERROR_STATUS_TIMEOUT, COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED, COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_RESET, COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED, COREWEBVIEW2_WEB_ERROR_STATUS_CANNOT_CONNECT, COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED, COREWEBVIEW2_WEB_ERROR_STATUS_UNEXPECTED_ERROR].contains(&why);
            if code == 0 && ![COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED, COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED].contains(&why) && unsafe_site(id) { return Ok(()); }
            tab(id, |t| { t.loading = false; t.up = None; }); redraw();
            // A link that turned into a download or opened a program ends like this too; that shows a moment later.
            if network { crate::later_in(400, move || { if tab(id, |t| t.away.is_none_or(|x| x.elapsed().as_secs() > 3)) != Some(true) { return; }
                let url = tab(id, |t| { let again = !t.tried; t.tried = true; t.retry = again; t.broken = Some(trouble(why).into()); t.url.clone() }).unwrap_or_default(); if !app(|a| a.private) { store::failed(&url, why.0, code); } layout(); redraw(); crate::later_in(2000, move || if tab(id, |t| std::mem::take(&mut t.retry)) == Some(true) { redraw(); if let Some(v) = view(id) { let _ = v.web.Reload(); } }); }); }
            return Ok(());
        }
        tab(id, |t| t.tried = false);
        let title = take(|p| w.DocumentTitle(p));
        if let Some((url, place)) = tab(id, |t| { t.loading = false; t.back = true; t.title = title.clone(); (t.url.clone(), t.place.take()) }) {
            if !app(|a| a.private) { store::visited(&url, &title); }
            if let Some(p) = place { if p.url == url { put(Some(&w), &p); } }
            crate::later(crate::Later::Do(Box::new(move || crate::uncover(id, 90))));
        }
        redraw(); Ok(())
    })), &mut token)?;
    web.add_NewWindowRequested(&NewWindowRequestedEventHandler::create(Box::new(move |_, args| { let _w = crate::of_tab(id);
        let Some(args) = args else { return Ok(()) };
        // Middle click or Ctrl: behind this one, as in other browsers.
        let behind = GetAsyncKeyState(VK_MBUTTON.0 as i32) != 0 || GetKeyState(VK_CONTROL.0 as i32) < 0;
        let mut url = take(|p| args.Uri(p)); if url.to_ascii_lowercase().starts_with("web:") { url = HOME.into(); } // our own pages are not for sites to open
        if url.starts_with("chrome-extension://") && url.ends_with("/help/index.html") { return args.SetHandled(true); } // an add-on's welcome page
        let wait = args.GetDeferral()?; args.SetHandled(true)?;
        crate::new_tab(&url, Some(id), !behind, Some(Opener { args, wait })); Ok(())
    })), &mut token)?;
    web.add_WindowCloseRequested(&WindowCloseRequestedEventHandler::create(Box::new(move |_, _| { let _w = crate::of_tab(id); crate::later(crate::Later::Close(id)); Ok(()) })), &mut token)?;
    web.add_ContainsFullScreenElementChanged(&ContainsFullScreenElementChangedEventHandler::create(Box::new(move |w, _| { let _w = crate::of_tab(id);
        if let Some(w) = w { crate::fullscreen(flag(|p| w.ContainsFullScreenElement(p))); } Ok(())
    })), &mut token)?;
    web.add_PermissionRequested(&PermissionRequestedEventHandler::create(Box::new(move |_, a| { let _w = crate::of_tab(id);
        let Some(a) = a else { return Ok(()) }; let mut k = COREWEBVIEW2_PERMISSION_KIND(0); a.PermissionKind(&mut k)?; if k == COREWEBVIEW2_PERMISSION_KIND_MICROPHONE || k == COREWEBVIEW2_PERMISSION_KIND_CAMERA { tab(id, |t| t.capture = true); }
        let Some(what) = wish(k) else { return Ok(()) }; let (wait, who) = (a.GetDeferral()?, panel::host(&take(|p| a.Uri(p))));
        crate::later(crate::Later::Do(Box::new(move || { let r = panel::card(&format!("{who} wants to {what}"), "Feather remembers your answer for this site.", &[], &["Allow", "Block"], false);
            match r { Some((0, _)) => { let _ = a.SetState(COREWEBVIEW2_PERMISSION_STATE_ALLOW); } Some(_) => { let _ = a.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY); } None => { if let Ok(a) = a.cast::<ICoreWebView2PermissionRequestedEventArgs3>() { let _ = a.SetSavesInProfile(false); } let _ = a.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY); } } let _ = wait.Complete(); }))); Ok(())
    })), &mut token)?;
    web.add_ScriptDialogOpening(&ScriptDialogOpeningEventHandler::create(Box::new(move |_, a| { let _w = crate::of_tab(id);
        let Some(a) = a else { return Ok(()) }; let mut k = COREWEBVIEW2_SCRIPT_DIALOG_KIND(0); a.Kind(&mut k)?; let n = tab(id, |t| { t.dialogs += 1; t.dialogs }).unwrap_or(99); if n > 90 { return Ok(()); } // the user silenced this page
        let (wait, who, text, given) = (a.GetDeferral()?, panel::host(&take(|p| a.Uri(p))), take(|p| a.Message(p)), take(|p| a.DefaultText(p)));
        crate::later(crate::Later::Do(Box::new(move || {
            let text: String = text.chars().take(1200).collect(); let stop = if n > 2 { vec!["Stop asking"] } else { vec![] }; let b = |s: &[&'static str]| [s, &stop].concat();
            let r = if k == COREWEBVIEW2_SCRIPT_DIALOG_KIND_BEFOREUNLOAD { panel::card("Leave this page?", "What you typed here may be lost.", &[], &["Leave", "Stay"], false) } else if k == COREWEBVIEW2_SCRIPT_DIALOG_KIND_ALERT { panel::card(&format!("{who} says"), &text, &[], &b(&["OK"]), false) } else if k == COREWEBVIEW2_SCRIPT_DIALOG_KIND_PROMPT { panel::card(&format!("{who} asks"), &text, &[("Answer", &given, false)], &b(&["OK", "Cancel"]), false) } else { panel::card(&format!("{who} asks"), &text, &[], &b(&["OK", "Cancel"]), false) };
            if let Some((i, said)) = r { if i == 0 { if let Some(s) = said.first() { let _ = a.SetResultText(&HSTRING::from(s)); } let _ = a.Accept(); } else if n > 2 && i == if k == COREWEBVIEW2_SCRIPT_DIALOG_KIND_ALERT { 1 } else { 2 } { tab(id, |t| t.dialogs = 90); } } let _ = wait.Complete();
        }))); Ok(())
    })), &mut token)?;
    if let Ok(w) = web.cast::<ICoreWebView2_10>() { w.add_BasicAuthenticationRequested(&BasicAuthenticationRequestedEventHandler::create(Box::new(move |_, a| { let _w = crate::of_tab(id);
        let Some(a) = a else { return Ok(()) }; let (wait, who) = (a.GetDeferral()?, panel::host(&take(|p| a.Uri(p))));
        crate::later(crate::Later::Do(Box::new(move || { match panel::card(&format!("Log in to {who}"), "", &[("Name", "", false), ("Password", "", true)], &["Log in", "Cancel"], false) { Some((0, s)) => if let Ok(r) = a.Response() { let _ = r.SetUserName(&HSTRING::from(&s[0])); let _ = r.SetPassword(&HSTRING::from(&s[1])); }, _ => { let _ = a.SetCancel(true); } } let _ = wait.Complete(); }))); Ok(())
    })), &mut token)?; }
    if let Ok(w) = web.cast::<ICoreWebView2_12>() { w.add_StatusBarTextChanged(&StatusBarTextChangedEventHandler::create(Box::new(move |w, _| { let _w = crate::of_tab(id); if let Some(w) = w.and_then(|w| w.cast::<ICoreWebView2_12>().ok()) { if app(|a| a.current().id == id) { let s = take(|p| w.StatusBarText(p)); crate::later(crate::Later::Do(Box::new(move || panel::tip(&s, false)))); } } Ok(()) })), &mut token)?; }
    if let Ok(w) = web.cast::<ICoreWebView2_18>() { w.add_LaunchingExternalUriScheme(&LaunchingExternalUriSchemeEventHandler::create(Box::new(move |_, a| { let _w = crate::of_tab(id);
        let Some(a) = a else { return Ok(()) }; a.SetCancel(true)?; tab(id, |t| t.away = Some(Instant::now())); let (uri, from) = (take(|p| a.Uri(p)), take(|p| a.InitiatingOrigin(p))); crate::later(crate::Later::Do(Box::new(move || crate::launch(&uri, &from)))); Ok(())
    })), &mut token)?; }
    web.add_ProcessFailed(&ProcessFailedEventHandler::create(Box::new(move |_, a| { let _w = crate::of_tab(id);
        let Some(a) = a else { return Ok(()) };
        let mut k = COREWEBVIEW2_PROCESS_FAILED_KIND(0); a.ProcessFailedKind(&mut k)?;
        if k == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED { crate::later(crate::Later::Lost) } else if k == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED { crate::later(crate::Later::Crashed(id)) }
        Ok(())
    })), &mut token)?;
    ctl.add_AcceleratorKeyPressed(&AcceleratorKeyPressedEventHandler::create(Box::new(move |_, a| { let _w = crate::of_tab(id);
        let Some(a) = a else { return Ok(()) };
        let (mut kind, mut key) = (COREWEBVIEW2_KEY_EVENT_KIND(0), 0); a.KeyEventKind(&mut kind)?; a.VirtualKey(&mut key)?;
        if (kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN || kind == COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN) && crate::shortcut(key, false) { a.SetHandled(true)?; }
        Ok(())
    })), &mut token)?;
    if let Ok(w) = web.cast::<ICoreWebView2_8>() {
        w.add_IsDocumentPlayingAudioChanged(&IsDocumentPlayingAudioChangedEventHandler::create(Box::new(move |w, _| { let _w = crate::of_tab(id);
            if let Some(w) = w.and_then(|w| w.cast::<ICoreWebView2_8>().ok()) { let on = flag(|p| w.IsDocumentPlayingAudio(p)); tab(id, |t| { t.audio = on; t.seen = t.seen.max(Instant::now()); }); redraw(); } Ok(())
        })), &mut token)?;
        if tab(id, |t| t.muted) == Some(true) { w.SetIsMuted(true)?; }
    }
    if let Ok(w) = web.cast::<ICoreWebView2_4>() {
        if let Ok(w) = web.cast::<ICoreWebView2_9>() { let mut token = 0; w.add_IsDefaultDownloadDialogOpenChanged(&IsDefaultDownloadDialogOpenChangedEventHandler::create(Box::new(move |w, _| {
            if let Some(w) = w.filter(|_| !ASKING.replace(false)) { let w = w.cast::<ICoreWebView2_9>()?; let mut open = BOOL(0); w.IsDefaultDownloadDialogOpen(&mut open)?; if open.as_bool() { w.CloseDefaultDownloadDialog()?; } } Ok(())
        })), &mut token)?; }
        w.add_DownloadStarting(&DownloadStartingEventHandler::create(Box::new(move |_, a| { let _w = crate::of_tab(id);
            let Some(a) = a else { return Ok(()) }; tab(id, |t| t.away = Some(Instant::now()));
            let (op, path) = (a.DownloadOperation()?, take(|p| a.ResultFilePath(p))); let url = take(|p| op.Uri(p)); let mut token = 0; let (me, turn) = crate::down_new(&op, path, url, id); if turn > 0 { a.SetResultFilePath(&HSTRING::from(crate::down_path(me)))?; }
            op.add_BytesReceivedChanged(&BytesReceivedChangedEventHandler::create(Box::new(move |d, _| { if let Some(d) = d { let (mut n, mut all) = (0, 0); d.BytesReceived(&mut n)?; d.TotalBytesToReceive(&mut all)?; if all > 0 && n >= all { crate::down_full(me, all); } } Ok(()) })), &mut token)?;
            op.add_StateChanged(&StateChangedEventHandler::create(Box::new(move |d, _| { let _w = crate::of_tab(id);
                let mut s = COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS; if let Some(d) = &d { d.State(&mut s)?; }
                if let Some(d) = d.filter(|_| crate::down_is(me, turn)) { let mut n = 0; d.BytesReceived(&mut n)?; crate::down_state(me, if s == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED { 1 } else if s == COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS { 0 } else {
                    let mut why = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NONE; d.InterruptReason(&mut why)?; if !flag(|p| d.CanResume(p)) { 2 } else { stopped(why) } }, n); } Ok(())
            })), &mut token)
        })), &mut token)?;
    }
    if let Ok(w) = web.cast::<ICoreWebView2_11>() {
        w.add_ContextMenuRequested(&ContextMenuRequestedEventHandler::create(Box::new(move |_, a| { let _w = crate::of_tab(id);
            let Some(a) = a else { return Ok(()) }; let items = entries(&a.MenuItems()?); let mut at = POINT::default(); a.Location(&mut at)?; a.SetHandled(true)?; let wait = a.GetDeferral()?;
            crate::later(crate::Later::Do(Box::new(move || { if let Some(c) = context(&items, crate::in_page(at)) { let _ = a.SetSelectedCommandId(c); } let _ = wait.Complete(); }))); Ok(())
        })), &mut token)?;
    }
    if let Ok(w) = web.cast::<ICoreWebView2_15>() {
        w.add_FaviconChanged(&FaviconChangedEventHandler::create(Box::new(move |w, _| { let _w = crate::of_tab(id);
            let Some(w) = w.and_then(|w| w.cast::<ICoreWebView2_15>().ok()) else { return Ok(()) };
            w.GetFavicon(COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG, &GetFaviconCompletedHandler::create(Box::new(move |_, s| { let _w = crate::of_tab(id); let i = s.and_then(|s| crate::icon::read(&s)); tab(id, |t| if i.is_some() { t.icon = i }); redraw(); Ok(()) })))
        })), &mut token)?;
    }

    ctl.add_ZoomFactorChanged(&ZoomFactorChangedEventHandler::create(Box::new(move |c, _| { let _w = crate::of_tab(id); let mut z = 1.0; if let Some(c) = c { c.ZoomFactor(&mut z)?; zoomed(id, z); } Ok(()) })), &mut token)?;
    let v = View { ctl: ctl.clone(), web: web.clone() };
    tab(id, |t| { t.view = Some(v.clone()); t.waking = false; t.seen = Instant::now(); });
    layout();
    if let Some(o) = opener { o.args.SetNewWindow(&web)?; o.wait.Complete()?; }
    else if let Some(p) = place.filter(|p| !p.storage.is_empty() && p.url == url) {
        let origin: String = url.split('/').take(3).collect::<Vec<_>>().join("/");
        let js = format!("(()=>{{if(self===top&&location.origin==={origin:?}&&!sessionStorage.length)try{{const s=JSON.parse(decodeURIComponent('{}'));for(const k in s)sessionStorage.setItem(k,s[k])}}catch(e){{}}}})()", p.storage);
        web.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(js), &AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |_, _| { if let Some(v) = view(id) { load(&v, &url); } Ok(()) })))?;
    } else { load(&v, &url); }
    if app(|a| a.current().id == id && !a.typing && !a.home() && a.cards.is_empty()) { let _ = ctl.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC); }
    redraw(); Ok(())
} }

/// What to do with a download that stopped and could go on: 4 wait for the user, 5 go on by itself, 6 try a few times.
fn stopped(why: COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON) -> u8 { match why {
    COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_SHUTDOWN | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_ACCESS_DENIED | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_NO_SPACE
    | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_NAME_TOO_LONG | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_TOO_LARGE | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_MALICIOUS | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_BLOCKED_BY_POLICY | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_SECURITY_CHECK_FAILED => 4,
    COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_FAILED | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_TIMEOUT | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_DISCONNECTED | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_SERVER_DOWN | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_CONTENT_LENGTH_MISMATCH => 5,
    _ => 6 } }

/// Scrolls to where the page was. Pages that fill in later are given a few seconds to grow tall enough.
fn put(w: Option<&ICoreWebView2>, p: &crate::Place) { if let Some(w) = w.filter(|_| (p.x, p.y) != (0, 0)) { unsafe {
    let _ = w.ExecuteScript(&HSTRING::from(format!("(()=>{{let n=0;const go=()=>{{if(scrollY<3)scrollTo({},{});if(++n<12&&Math.abs(scrollY-{1})>3)setTimeout(go,250)}};go()}})()", p.x, p.y)), None);
} } }
/// Says when the page, now showing, is really on the screen.
pub fn painted(v: &View) { unsafe { let _ = v.web.ExecuteScript(w!("requestAnimationFrame(()=>requestAnimationFrame(()=>window.chrome&&chrome.webview&&chrome.webview.postMessage('V')))"), None); } }
fn load(v: &View, url: &str) { unsafe {
    if url == HOME { return; } // our own start page is drawn by the window
    if app(|a| if a.adding > 0 { a.held.push((v.clone(), url.into())); true } else { false }) { return; }
    if let Some(own) = url.strip_prefix("web:") {
        let _ = v.web.NavigateToString(&HSTRING::from(pages::make(own))); return;
    }
    if v.web.Navigate(&HSTRING::from(url)).is_err() { let _ = v.web.Navigate(&HSTRING::from(store::to_url(&url.replace("://", " ")))); }
} }
/// What shows behind a page: our colour while it loads, so nothing flashes, then white, which plain pages count on.
fn behind(ctl: &ICoreWebView2Controller, loading: bool) {
    let c = if loading { app(|a| a.look.back.0) } else { 0xffffff }; if let Ok(c2) = ctl.cast::<ICoreWebView2Controller2>() { unsafe { let _ = c2.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR { A: 255, R: c as u8, G: (c >> 8) as u8, B: (c >> 16) as u8 }); } }
}
/// Dark or light for the pages, from the settings.
pub fn dress(id: u64, web: &ICoreWebView2) { unsafe {
    let dark = app(|a| a.look.dark());
    if let Ok(p) = web.cast::<ICoreWebView2_13>().and_then(|w| w.Profile()) { let _ = p.SetPreferredColorScheme(if dark { COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK } else { COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT }); }
    darken(web, &take(|p| web.Source(p)));
    let css = app(|a| pages::css(&a.look, &a.prefs.font)); let js = (include_str!("youtube.js").to_string() + include_str!("youframe.js")).replace("/*LOOK*/", &css.replace(":root", "#wr-bar")) + &include_str!("google.js").replace("/*LOOK*/", &css);
    let w = web.clone(); // answers come in order, so each one replaces the script before it
    let _ = web.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(js), &AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |_, s| { if let Some(old) = tab(id, |t| std::mem::replace(&mut t.script, s)).filter(|o| !o.is_empty()) { let _ = w.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(old)); } Ok(()) })));
} }
/// Gmail has no dark mode that follows the browser, so the engine darkens it.
fn darken(web: &ICoreWebView2, url: &str) { let on = app(|a| a.prefs.force_dark || (a.look.dark() && url.starts_with("https://mail.google.com/"))); unsafe { let _ = web.CallDevToolsProtocolMethod(w!("Emulation.setAutoDarkModeOverride"), if on { w!("{\"enabled\":true}") } else { w!("{}") }, None); } }
fn wish(k: COREWEBVIEW2_PERMISSION_KIND) -> Option<&'static str> { Some(match k { COREWEBVIEW2_PERMISSION_KIND_MICROPHONE => "use your microphone", COREWEBVIEW2_PERMISSION_KIND_CAMERA => "use your camera", COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION => "know where you are", COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS => "show notifications", COREWEBVIEW2_PERMISSION_KIND_OTHER_SENSORS => "use this PC's sensors", COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ => "read what you copied", COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS => "download several files", COREWEBVIEW2_PERMISSION_KIND_FILE_READ_WRITE => "change files you picked", COREWEBVIEW2_PERMISSION_KIND_LOCAL_FONTS => "see your fonts", COREWEBVIEW2_PERMISSION_KIND_MIDI_SYSTEM_EXCLUSIVE_MESSAGES => "use your MIDI devices", COREWEBVIEW2_PERMISSION_KIND_WINDOW_MANAGEMENT => "place windows on your screens", _ => return None }) }
fn trouble(why: COREWEBVIEW2_WEB_ERROR_STATUS) -> &'static str { match why { COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED => "There is no site with this address, or this PC is offline.", COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED => "This PC is offline.", COREWEBVIEW2_WEB_ERROR_STATUS_TIMEOUT => "The site took too long to answer.", COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED | COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_RESET => "The site cut the connection.", COREWEBVIEW2_WEB_ERROR_STATUS_CANNOT_CONNECT | COREWEBVIEW2_WEB_ERROR_STATUS_SERVER_UNREACHABLE => "The site does not answer.", _ => "The site did not answer, or something went wrong on the way." } }

/// The right-click menu the engine would show: text, command, and what lies under it.
struct Entry { text: String, id: i32, on: bool, under: Vec<Entry> }
fn entries(all: &ICoreWebView2ContextMenuItemCollection) -> Vec<Entry> { unsafe {
    let mut n = 0; let _ = all.Count(&mut n); let mut out: Vec<Entry> = vec![];
    for i in 0..n { let Ok(x) = all.GetValueAtIndex(i) else { continue }; let name = take(|p| x.Name(p)); if ["share", "webSelect", "webCapture"].contains(&&*name) { continue; }
        let mut k = COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND(0); let _ = x.Kind(&mut k); if k == COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR { if out.last().is_some_and(|o| !o.text.is_empty()) { out.push(Entry { text: String::new(), id: 0, on: false, under: vec![] }); } continue; }
        let glyph = if flag(|p| x.IsChecked(p)) { "\u{E73E}" } else { match &*name { "back" => "\u{E72B}", "forward" => "\u{E72A}", "reload" => "\u{E72C}", "saveAs" | "saveLinkAs" | "saveImageAs" | "saveMediaAs" => "\u{E74E}", "print" => "\u{E749}", "cut" => "\u{E8C6}", "copy" | "copyImage" => "\u{E8C8}", "paste" => "\u{E77F}", "undo" => "\u{E7A7}", "redo" => "\u{E7A6}", "selectAll" => "\u{E8B3}", "inspectElement" => "\u{E943}", "openLinkInNewWindow" => "\u{E8A7}", "copyLinkLocation" | "copyImageLocation" => "\u{E71B}", _ => "" } };
        let label = take(|p| x.Label(p)).replace("&&", "\u{1}").replace('&', "").replace('\u{1}', "&"); let keys = take(|p| x.ShortcutKeyDescription(p)); let under = if k == COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SUBMENU { x.Children().map(|c| entries(&c)).unwrap_or_default() } else { vec![] }; let mut id = -1; let _ = x.CommandId(&mut id);
        out.push(Entry { text: format!("{glyph}{label}{}", if !under.is_empty() { "\t›".into() } else if keys.is_empty() { String::new() } else { format!("\t{keys}") }), id, on: flag(|p| x.IsEnabled(p)), under }); }
    while out.last().is_some_and(|o| o.text.is_empty()) { out.pop(); } out
} }
fn context(all: &[Entry], at: POINT) -> Option<i32> { let i = panel::popup(&all.iter().enumerate().map(|(i, e)| (if e.on { i + 1 } else { 0 }, e.text.clone())).collect::<Vec<_>>(), at); let e = all.get(i.checked_sub(1)?)?; if e.under.is_empty() { Some(e.id) } else { context(&e.under, at) } }

// ---- find on page ----
pub fn find(id: u64, term: &str) { if crate::film::find_in(id, 0, term) { return; } let _ = (|| -> Result<()> { unsafe {
    let (Some(v), Some(env)) = (view(id), app(|a| a.env.clone())) else { return Ok(()) }; let f = match tab(id, |t| t.finder.clone()).flatten() { Some(f) => f, None => {
        let f = v.web.cast::<ICoreWebView2_28>()?.Find()?; let mut token = 0; let count = move |f: Option<ICoreWebView2Find>| { let _w = crate::of_tab(id); if let Some(f) = f { let (mut n, mut i) = (0, 0); let _ = f.MatchCount(&mut n); let _ = f.ActiveMatchIndex(&mut i); app(|a| a.found = (i.max(0), n.max(0))); redraw(); } Ok(()) };
        f.add_MatchCountChanged(&FindMatchCountChangedEventHandler::create(Box::new(move |f, _| count(f))), &mut token)?; f.add_ActiveMatchIndexChanged(&FindActiveMatchIndexChangedEventHandler::create(Box::new(move |f, _| count(f))), &mut token)?; tab(id, |t| t.finder = Some(f.clone())); f } };
    app(|a| a.found = (0, 0)); if term.is_empty() { redraw(); return f.Stop(); } let o = env.cast::<ICoreWebView2Environment15>()?.CreateFindOptions()?; o.SetFindTerm(&HSTRING::from(term))?; o.SetSuppressDefaultFindDialog(true)?; o.SetShouldHighlightAllMatches(true)?; f.Start(&o, &FindStartCompletedHandler::create(Box::new(|_| Ok(()))))
} })(); }
pub fn find_step(id: u64, back: bool) { if crate::film::find_in(id, if back { -1 } else { 1 }, "") { return; } if let Some(f) = tab(id, |t| t.finder.clone()).flatten() { unsafe { let _ = if back { f.FindPrevious() } else { f.FindNext() }; } } }
/// Runs our script in a page, but only while it still shows that site.
pub fn run_on(id: u64, site: &str, frame: Option<&ICoreWebView2Frame2>, js: &str, then: impl FnOnce(String) + 'static) { if let Some(v) = view(id) {
    let js = HSTRING::from(format!("(()=>{{if(location.origin!=={0}||self!==top&&self.origin!=={0})return 'gone';{js}}})()", quote(site))); let done = ExecuteScriptCompletedHandler::create(Box::new(move |_, s| { then(s); Ok(()) })); unsafe { let _ = match frame { Some(f) => f.ExecuteScript(&js, &done), None => v.web.ExecuteScript(&js, &done) }; }
} }
/// Listens to the login fields of a frame, and of the frames in it.
fn frame(id: u64, f: &ICoreWebView2Frame) { unsafe { let mut token = 0;
    if let Ok(f) = f.cast::<ICoreWebView2Frame2>() { let _ = f.add_WebMessageReceived(&FrameWebMessageReceivedEventHandler::create(Box::new(move |f, a| { let (Some(f), Some(a)) = (f.and_then(|f| f.cast().ok()), a) else { return Ok(()) };
        let s = take(|p| a.TryGetWebMessageAsString(p)); if let (Some(w), Some(site)) = (s.strip_prefix("W|"), vault::site(&take(|p| a.Source(p)))) { let w: Vec<String> = w.split('\x1f').map(String::from).collect(); let _w = crate::of_tab(id); crate::later(crate::Later::Do(Box::new(move || crate::login_said(id, site, Some(f), &w)))); } Ok(())
    })), &mut token); }
    if let Ok(f) = f.cast::<ICoreWebView2Frame7>() { let _ = f.add_FrameCreated(&FrameChildFrameCreatedEventHandler::create(Box::new(move |_, a| { if let Some(f) = a.and_then(|a| a.Frame().ok()) { frame(id, &f); } Ok(()) })), &mut token); }
} }
/// The page's biggest video in the engine's own small window on top, or back into the page. It is the same video in the same process.
pub fn small_video(id: u64) { if crate::film::small(id) { return; } if let Some(v) = view(id) {
    let js = "(async()=>{const d=document;if(d.pictureInPictureElement)return void await d.exitPictureInPicture();const s=e=>{const r=e.getBoundingClientRect();return r.width*r.height*(e.paused?1:9)},v=[...d.querySelectorAll('video')].filter(e=>e.readyState).sort((a,b)=>s(b)-s(a))[0];if(!v)return 'none';v.disablePictureInPicture=false;await v.requestPictureInPicture()})().catch(e=>'none')";
    // Pages may only do this right after a click, so it is run as one.
    let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |_, s| { let _w = crate::of_tab(id); if s.contains("\"none\"") { crate::later(crate::Later::Do(Box::new(|| panel::tip("No video to show here", true)))); } Ok(()) }));
    unsafe { let _ = v.web.CallDevToolsProtocolMethod(w!("Runtime.evaluate"), &HSTRING::from(format!("{{\"expression\":{},\"userGesture\":true,\"awaitPromise\":true,\"returnByValue\":true}}", quote(js))), &done); }
} }
pub fn quote(s: &str) -> String { let mut o = String::from("\""); for u in s.encode_utf16() { o += &format!("\\u{u:04x}"); } o + "\"" }
/// Megabytes used by the window and every engine process, as Task Manager would add them up.
pub fn memory() -> u64 { unsafe {
    use windows::Win32::{Foundation::CloseHandle, System::{ProcessStatus::*, Threading::*}}; let mut ids = vec![std::process::id()]; ids.extend(app(|a| a.all().filter_map(|t| t.film.as_ref().map(|f| f.pid())).collect::<Vec<_>>()));
    if let Some(l) = app(|a| a.env.clone()).and_then(|e| e.cast::<ICoreWebView2Environment8>().ok()).and_then(|e| e.GetProcessInfos().ok()) { let mut n = 0; let _ = l.Count(&mut n); for i in 0..n { let mut p = 0; if l.GetValueAtIndex(i).is_ok_and(|x| x.ProcessId(&mut p).is_ok()) { ids.push(p as u32); } } }
    ids.into_iter().filter_map(|p| { let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, p).ok()?; let mut c = PROCESS_MEMORY_COUNTERS_EX2 { cb: size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32, ..Default::default() }; let ok = GetProcessMemoryInfo(h, &mut c as *mut _ as _, c.cb).is_ok(); let _ = CloseHandle(h); ok.then_some(c.PrivateWorkingSetSize as u64) }).sum::<u64>() >> 20
} }
/// Google's own check sends the first search on without its settings (`sei` is what it adds); this is that search with them again.
/// The encrypted address to open instead. A site that leads back from there to the plain one has no other, so that one opens.
fn secure(id: u64, a: &ICoreWebView2NavigationStartingEventArgs) -> Option<String> {
    let url = take(|p| unsafe { a.Uri(p) }); let host = crate::panel::host(&url); let before = tab(id, |t| t.up.take()).flatten();
    if url.starts_with("https://") { if before.as_deref().is_some_and(|b| crate::panel::host(b) == host) { tab(id, |t| t.up = before); } return None; }
    let to = store::encrypted(&url).filter(|_| app(|a| a.prefs.safe && !a.loose.contains(&host)))?; if before.is_some_and(|b| crate::panel::host(&b) == host) || tab(id, |t| { t.hops = t.hops.saturating_add(1); t.hops > 5 }) == Some(true) { app(|a| a.loose.insert(host)); return None; }
    let mut form = BOOL(0); unsafe { let _ = a.RequestHeaders().and_then(|h| h.Contains(w!("Content-Type"), &mut form)); } if form.as_bool() { return None; } // what was typed into a form would be lost on the way
    tab(id, |t| t.up = Some(url.clone())); crate::later(crate::Later::Do(Box::new(move || crate::later_in(8000, move || if tab(id, |t| t.loading && t.up.as_ref() == Some(&url)) == Some(true) { unsafe_site(id); }))));
    Some(to)
}
/// Asks before the plain address opens, when the encrypted one does not answer.
fn unsafe_site(id: u64) -> bool {
    let asks = tab(id, |t| { let Some(u) = &t.up else { return false }; t.broken = Some(format!("{} did not open over an encrypted connection. Others on the network could read or change what you see and type.", crate::panel::host(u))); t.loading = false; true }) == Some(true);
    if asks { layout(); redraw(); } asks
}
fn plain(url: &str) -> Option<String> {
    let q = url.strip_prefix("https://www.google.com/search?")?.split('#').next()?; let has = |k: &str| q.split('&').find_map(|p| p.strip_prefix(k)); if !app(|a| a.prefs.plain) || has("sei=").is_none() || has("udm=").is_some() || has("tbm=").is_some() { return None; } Some(store::google(has("q=").filter(|q| !q.is_empty())?))
}
/// A video for the small player: it takes over as soon as this event is through.
fn film(id: u64, url: &str) -> bool { crate::film::passed(id, url); let on = crate::film::wanted(id, url); if on { let url = url.to_string(); crate::later(crate::Later::Do(Box::new(move || { crate::film::open(id, &url); }))); } on }
/// The same YouTube page on the mobile site, which needs about half the memory.
fn light_youtube(url: &str) -> Option<String> {
    if !app(|a| a.prefs.youtube) { return None; } let to = mobile(url)?;
    // Never twice in a row for one address, in case YouTube sends it straight back.
    app(|a| { let again = a.sent.as_ref().is_some_and(|(u, at)| *u == to && at.elapsed().as_secs() < 4); a.sent = Some((to.clone(), Instant::now())); (!again).then_some(to) })
}
fn mobile(url: &str) -> Option<String> {
    let (host, rest) = url.strip_prefix("https://")?.split_once('/')?; if !["www.youtube.com", "youtube.com", "m.youtube.com"].contains(&host) { return None; }
    let (page, at) = rest.split_once('#').map_or((rest, String::new()), |(p, a)| (p, format!("#{a}"))); let (path, query) = page.split_once('?').unwrap_or((page, "")); let first = path.split('/').next()?;
    // Without app=m YouTube sends the mobile page back to the big one; app=desktop is what it adds then.
    let mut keep: Vec<&str> = query.split('&').filter(|q| !q.is_empty() && !q.starts_with("app=")).collect(); if host == "m.youtube.com" && query.split('&').any(|q| q == "app=m") { return None; } keep.push("app=m");
    (first.is_empty() || first.starts_with('@') || ["watch", "shorts", "results", "playlist", "feed", "channel", "c", "user", "live"].contains(&first)).then(|| format!("https://m.youtube.com/{path}?{}{at}", keep.join("&")))
}
pub fn go(id: u64, url: &str) {
    crate::film::end(id); photo::hide(Some(id)); tab(id, |t| { t.url = url.into(); t.place = None; });
    match view(id) { Some(v) => { layout(); load(&v, url) } None => wake(id) }
}
pub fn travel(id: u64, by: isize) {
    let Some(Some((url, slept))) = tab(id, |t| t.trail.step(by).map(|i| { if t.trail.slept { t.trail.aim = Some(i); } (t.trail.urls[i].clone(), t.trail.slept) })) else { return };
    match view(id) { Some(v) if !slept => unsafe { let _ = if by < 0 { v.web.GoBack() } else { v.web.GoForward() }; }, _ => go(id, &url) }
}

/// Puts tabs away that nobody has looked at for a while and that would lose nothing.
pub fn rest(hidden: bool) {
    drop_spare(8);
    if app(|a| a.private || a.prefs.sleep == 0) { return; } // a private session ends with its last page
    let (now, awake) = (Instant::now(), awake());
    let idle: Vec<(u64, View)> = app(|a| { let busy: Vec<u64> = a.downs.iter().filter(|d| d.open()).map(|d| d.tab).collect(); let cur = a.current().id; a.tabs.iter_mut().filter_map(|t| {
        if (t.id == cur && !hidden) || t.audio || t.capture || busy.contains(&t.id) { t.seen = now; }
        (!t.stay && !t.loading && now.duration_since(t.seen).as_secs() >= awake).then(|| t.view.clone().map(|v| (t.id, v))).flatten()
    }).collect() });
    for (id, v) in idle {
        let done = ExecuteScriptCompletedHandler::create(Box::new(move |_, said| {
            let p: Vec<&str> = said.trim_matches('"').splitn(4, '|').collect();
            if p.len() == 4 && p[0] == "0" { sleep(id, Some((p[1].parse().unwrap_or(0), p[2].parse().unwrap_or(0), p[3].to_string()))); } else { tab(id, |t| t.seen = Instant::now()); }
            Ok(())
        }));
        unsafe { let _ = v.web.ExecuteScript(ASK, &done); }
    }
}
fn sleep(id: u64, at: Option<(i32, i32, String)>) {
    let _w = crate::of_tab(id);    let shown = app(|a| a.current().id == id && !a.hidden); if shown { return; } // looked at again in the meantime
    let v = tab(id, |t| { if let Some((x, y, storage)) = at { t.place = Some(crate::Place { url: t.url.clone(), x, y, storage }); } t.trail.slept = true; t.back = false; t.loading = false; t.view.take() }).flatten();
    if let Some(v) = v { unsafe { let _ = v.ctl.Close(); } }
    quit_if_unused(); redraw();
}
pub fn quit_if_unused() { if SPARE.with(|s| { let s = s.borrow(); s.0 || s.1.is_some() }) { return; } let _gone = app(|a: &mut App| if a.loads.is_empty() && a.all().all(|t| t.view.is_none() && !t.waking) { a.env.take() } else { None }); }

// ---- zoom, kept for each site ----
fn zoom_of(url: &str) -> f64 { app(|a| a.zoom.get(&panel::host(url)).copied().unwrap_or(1.0)) }
fn same(a: f64, b: f64) -> bool { (a - b).abs() < 0.005 }
/// Gives a tab the zoom of its site. What is set here outlasts the next page; what the engine zooms by itself does not.
fn fit(id: u64) { if let (Some(v), Some(url)) = (view(id), tab(id, |t| t.url.clone())) { let (want, mut now) = (zoom_of(&url), 0.0); unsafe { let _ = v.ctl.ZoomFactor(&mut now); if !same(now, want) { let _ = v.ctl.SetZoomFactor(want); } } } }
fn zoomed(id: u64, z: f64) { if let Some(url) = tab(id, |t| t.url.clone()) { if !same(z, zoom_of(&url)) { zoom(&url, z); } } }
fn zoom(url: &str, z: f64) {
    let host = panel::host(url); let text = app(|a| { if same(z, 1.0) { a.zoom.remove(&host); } else { a.zoom.insert(host.clone(), z); } (!a.private).then(|| a.zoom.iter().map(|(h, z)| format!("{h}\t{z:.3}\n")).collect::<String>()) });
    if let Some(t) = text { store::replace("zoom.txt", &t); } for id in app(|a| a.all().filter(|t| t.view.is_some() && panel::host(&t.url) == host).map(|t| t.id).collect::<Vec<_>>()) { fit(id); }
}
thread_local! { static ASKING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }
/// The engine's own list of downloads: the only place where it asks whether to keep a file it does not trust.
pub fn ask_keep(id: u64, open: bool) { if let Some(w) = view(id).and_then(|v| v.web.cast::<ICoreWebView2_9>().ok()) { ASKING.set(open); let _ = unsafe { if open { w.OpenDefaultDownloadDialog() } else { w.CloseDefaultDownloadDialog() } }; } }
pub fn zoom_back(id: u64) { if let Some(url) = tab(id, |t| t.url.clone()) { zoom(&url, 1.0); } }
pub fn zooms(text: &str) -> std::collections::HashMap<String, f64> { text.lines().filter_map(|l| { let (h, z) = l.split_once('\t')?; Some((h.to_string(), z.parse().ok().filter(|z| (0.2..=5.0).contains(z))?)) }).collect() }

/// A page opened while an add-on goes in can stay blank, so they wait in `held` until then.
fn let_go() { app(|a| a.adding = 0); for (v, url) in app(|a| std::mem::take(&mut a.held)) { load(&v, &url); } }
/// Takes in add-ons that arrived while the engine runs. Without an engine the next start does it.
pub fn take_in() {
    let Some(v) = app(|a| a.all().find_map(|t| t.view.clone())) else { return };
    if let Ok(p) = unsafe { v.web.cast::<ICoreWebView2_13>().and_then(|w| w.Profile()) }.and_then(|p| p.cast::<ICoreWebView2Profile7>()) { app(|a| a.extended = false); extensions(&p); }
}
/// Adds what lies unpacked in the "extensions" folder and is not in the profile yet.
fn extensions(p: &ICoreWebView2Profile7) {
    if app(|a| std::mem::replace(&mut a.extended, true)) { return; }
    let Ok(dir) = std::fs::read_dir(store::home().join("extensions")) else { return };
    let mark = store::home().join("extensions").join("added.txt"); let added = std::fs::read_to_string(&mark).unwrap_or_default();
    for f in dir.flatten().map(|d| d.path()).filter(|d| d.join("manifest.json").exists()) {
        let name = f.file_name().unwrap_or_default().to_string_lossy().into_owned(); if added.lines().any(|l| l.split('\t').next() == Some(&name)) { continue; }
        let mark = mark.clone();
        let done = ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |hr, x| {
            let id = x.map(|x| take(|p| unsafe { x.Id(p) })).unwrap_or_default();
            use std::io::Write; if hr.is_ok() { if let Ok(mut m) = std::fs::OpenOptions::new().create(true).append(true).open(&mark) { let _ = writeln!(m, "{name}\t{id}"); } }
            let name = name.clone(); crate::later(crate::Later::Do(Box::new(move || { if app(|a| { a.adding = a.adding.saturating_sub(1); a.adding }) == 0 { let_go(); } crate::addon_in(&name); }))); Ok(())
        }));
        if unsafe { p.AddBrowserExtension(&HSTRING::from(f.as_path()), &done) }.is_ok() { app(|a| a.adding += 1); }
    }
    if app(|a| a.adding) > 0 { crate::later_in(8000, let_go); } // should the engine never answer
}

#[cfg(test)]
mod tests { use super::mobile;
    #[test] fn zoom_file() { let z = super::zooms("a.b\t1.250\nbad\nc\t99\nd\tx\n\t0.8\n"); assert_eq!((z.len(), z["a.b"], z[""]), (2, 1.25, 0.8)); }
    #[test] fn youtube() {
        for (a, b) in [("https://www.youtube.com/", "https://m.youtube.com/?app=m"), ("https://www.youtube.com/watch?v=a&t=5#x", "https://m.youtube.com/watch?v=a&t=5&app=m#x"), ("https://youtube.com/@me", "https://m.youtube.com/@me?app=m"), ("https://www.youtube.com/watch?app=desktop&v=a", "https://m.youtube.com/watch?v=a&app=m"), ("https://m.youtube.com/?reload=9", "https://m.youtube.com/?reload=9&app=m")] { assert_eq!(mobile(a).as_deref(), Some(b)); }
        for a in ["https://www.youtube.com/embed/a", "https://www.youtube.com/signin?x", "https://m.youtube.com/watch?v=a&app=m", "https://music.youtube.com/", "https://www.youtube.com.evil.com/"] { assert_eq!(mobile(a), None); }
    }
}
