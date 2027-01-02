//! Everything kept on disk, all plain text: session, history, bookmarks. Also addresses and each tab's trail.
use std::{fs, io::Write, path::PathBuf, sync::atomic::{AtomicBool, AtomicUsize, Ordering}, time::SystemTime};

/// Which of settings::SEARCH answers a search.
pub static ENGINE: AtomicUsize = AtomicUsize::new(0);
/// Google's own "Web" results: links only.
pub static PLAIN: AtomicBool = AtomicBool::new(false);

pub fn home() -> PathBuf {
    std::env::var_os("FEATHER_DATA").map(PathBuf::from).unwrap_or_else(|| { let all = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default());
        // Called Wraith until 0.6. Add-ons keep their settings by folder, so that one stays where it is.
        let old = all.join("Wraith"); if old.join("engine").exists() { old } else { all.join("Feather") } })
}
fn clean(s: &str) -> String { s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect() }

/// What was typed in the address box, as an address: a site, or a search.
/// The language Windows is shown in, so Google does not guess it from the country.
fn language() -> String { use windows::Win32::Globalization::*; let mut b = [0u16; 85]; let n = unsafe { LCIDToLocaleName(GetUserDefaultUILanguage() as u32, Some(&mut b), 0) }; let s = String::from_utf16_lossy(&b[..(n - 1).max(0) as usize]); s.split('-').next().filter(|s| s.len() > 1).unwrap_or("en").into() }
/// A Google search in Windows' language, only links if the user wants that. `q` is already escaped.
pub fn google(q: &str) -> String { format!("{}{q}{}", crate::settings::SEARCH[0].1, if PLAIN.load(Ordering::Relaxed) { format!("&udm=14&hl={}", language()) } else { format!("&hl={}", language()) }) }
pub fn to_url(typed: &str) -> String {
    let t = typed.trim();
    let lower = t.to_ascii_lowercase();
    if ["http://", "https://", "file://", "about:", "data:", "view-source:", "edge://", "chrome-extension://", "web:"].iter().any(|p| lower.starts_with(p)) { return t.into(); }
    if t.len() > 2 && t.as_bytes()[1] == b':' && (t.as_bytes()[2] == b'\\' || t.as_bytes()[2] == b'/') { return format!("file:///{}", t.replace('\\', "/")); }
    let host = t.split(['/', '?', '#']).next().unwrap_or("");
    let (name, port) = host.rsplit_once(':').unwrap_or((host, ""));
    let local = name.eq_ignore_ascii_case("localhost") || (name.split('.').count() == 4 && name.split('.').all(|p| p.parse::<u8>().is_ok()));
    let site = !name.is_empty() && !name.starts_with('.') && !name.ends_with('.') && !name.contains("..") && name.contains('.')
        && name.rsplit('.').next().is_some_and(|end| end.chars().count() > 1 && end.chars().all(char::is_alphabetic) || end.starts_with("xn--"));
    if !t.contains(char::is_whitespace) && port.chars().all(|c| c.is_ascii_digit()) && (local || site) { return format!("{}://{t}", if local { "http" } else { "https" }); }
    let mut q = String::new();
    for b in t.bytes() { if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { q.push(b as char) } else { q += &format!("%{b:02X}") } }
    let engine = ENGINE.load(Ordering::Relaxed);
    if engine == 0 { google(&q) } else { format!("{}{q}", crate::settings::SEARCH[engine].1) }
}

/// Where a tab has been. The engine forgets this when a tab is put away, so it is kept here.
#[derive(Default)]
pub struct Trail { pub urls: Vec<String>, pub at: usize, pub aim: Option<usize>, pub slept: bool }
impl Trail {
    pub fn moved(&mut self, url: &str, can_back: bool, can_forward: bool) {
        if let Some(i) = self.aim.take().filter(|i| *i < self.urls.len()) { self.at = i; self.urls[i] = url.into(); return; }
        if self.urls.is_empty() { self.urls.push(url.into()); self.at = 0; return; }
        if self.urls[self.at] == url { return; }
        if can_forward && self.at > 0 && self.urls[self.at - 1] == url { self.at -= 1; return; }
        if can_back && self.urls.get(self.at + 1).is_some_and(|u| u == url) { self.at += 1; return; }
        self.urls.truncate(self.at + 1); self.urls.push(url.into());
        if self.urls.len() > 50 { self.urls.remove(0); }
        self.at = self.urls.len() - 1;
    }
    pub fn step(&self, by: isize) -> Option<usize> { self.at.checked_add_signed(by).filter(|i| *i < self.urls.len()) }
}

pub struct Page { pub url: String, pub title: String }
pub fn read(file: &str) -> String { fs::read_to_string(home().join(file)).unwrap_or_default() }
pub fn as_html(all: &[Page]) -> String { format!("<!DOCTYPE NETSCAPE-Bookmark-file-1>\n<META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n<TITLE>Bookmarks</TITLE>\n<H1>Bookmarks</H1>\n<DL><p>\n{}</DL><p>\n", all.iter().map(|p| format!("    <DT><A HREF=\"{}\">{}</A>\n", escape(&p.url), escape(&p.title))).collect::<String>()) }
pub fn escape(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;").replace('\'', "&#39;") }
fn pages(file: &str) -> Vec<Page> {
    read(file).lines().filter_map(|l| l.split_once('\t')).map(|(u, t)| Page { url: u.into(), title: t.into() }).collect()
}
/// Written beside the old file first, so a crash or power cut never leaves half a file.
pub fn replace(file: &str, text: &str) {
    let (new, old) = (home().join(format!("{file}.new")), home().join(file));
    if fs::File::create(&new).and_then(|mut f| { f.write_all(text.as_bytes())?; f.sync_all() }).is_ok() { let _ = fs::rename(new, old); }
}
/// Behind the title of a pinned tab in the session file; a title itself never holds a tab character.
pub const PIN: &str = "\tpin";
pub fn session() -> (Vec<Page>, usize) {
    let mut p = pages("session.txt");
    let at = if p.first().is_some_and(|f| f.url == "active") { p.remove(0).title.parse().unwrap_or(0) } else { 0 };
    let last = p.len().saturating_sub(1); (p, at.min(last))
}
pub fn save_session<'a>(tabs: impl Iterator<Item = (&'a str, &'a str, bool)>, at: usize) {
    let mut s = format!("active\t{at}\n");
    for (u, t, pin) in tabs { s += &format!("{}\t{}{}\n", clean(u), clean(t), if pin { PIN } else { "" }); }
    replace("session.txt", &s);
}
/// A page that came over the net without encryption. This PC itself does not count.
pub fn exposed(url: &str) -> bool { url.strip_prefix("http://").is_some_and(|r| { let h = r.split(['/', '?', '#']).next().unwrap_or("").rsplit('@').next().unwrap_or(""); let h = h.split(':').next().unwrap_or(""); !(h.eq_ignore_ascii_case("localhost") || h.ends_with(".localhost") || h.starts_with("127.") || h == "[") }) }
/// The encrypted address of a page on the open net; routers, other devices at home and special ports often have none.
pub fn encrypted(url: &str) -> Option<String> {
    if !exposed(url) { return None; } let rest = &url[7..]; let h = rest.split(['/', '?', '#']).next()?; let end = h.rsplit('.').next()?;
    (h.contains('.') && !h.contains([':', '@', '[']) && !end.chars().all(|c| c.is_ascii_digit()) && !["local", "lan", "home", "internal", "localdomain", "arpa"].contains(&end)).then(|| format!("https://{rest}"))
}
pub fn bookmarks() -> Vec<Page> { pages("bookmarks.txt") }
pub fn toggle_bookmark(url: &str, title: &str) -> bool {
    let mut b = bookmarks(); let had = b.len(); b.retain(|p| p.url != url);
    let added = b.len() == had; if added { b.push(Page { url: clean(url), title: clean(title) }); } else { own_icon(url, url, "-"); put_in(url, ""); }
    replace("bookmarks.txt", &b.iter().map(|p| format!("{}\t{}\n", p.url, p.title)).collect::<String>()); added
}
/// The pictures the user gave to bookmarks: the address and a small PNG in hex digits.
pub fn own_icons() -> std::collections::HashMap<String, String> { read("mark-icons.txt").lines().filter_map(|l| l.split_once('\t')).map(|(u, i)| (u.to_string(), i.to_string())).collect() }
/// Moves a bookmark's own picture to its new address. `icon`: a new one, empty for the one it has, "-" for none.
fn own_icon(old: &str, new: &str, icon: &str) {
    let mut all = own_icons(); let had = all.remove(old); let now = match icon { "" => had.clone(), "-" => None, i => Some(i.to_string()) }; if old == new && had == now { return; }
    if let Some(i) = now { all.insert(new.into(), i); } replace("mark-icons.txt", &all.iter().map(|(u, i)| format!("{u}\t{i}\n")).collect::<String>());
}
/// The folder of each bookmark that is in one. A folder is only a name here, so it is gone with its last bookmark.
pub fn folders() -> std::collections::HashMap<String, String> { read("mark-folders.txt").lines().filter_map(|l| l.split_once('\t')).map(|(u, f)| (u.to_string(), f.to_string())).collect() }
fn keep_folders(all: std::collections::HashMap<String, String>) { replace("mark-folders.txt", &all.iter().map(|(u, f)| format!("{u}\t{f}\n")).collect::<String>()); }
/// Puts a bookmark into a folder; an empty name takes it out.
pub fn put_in(url: &str, folder: &str) { let f: String = clean(folder.trim()).chars().take(40).collect(); let mut all = folders(); let had = all.remove(url); if !f.is_empty() { all.insert(url.into(), f.clone()); } if had.unwrap_or_default() != f { keep_folders(all); } }
/// Gives a folder another name; an empty one takes it apart.
pub fn name_folder(old: &str, new: &str) { let new: String = clean(new.trim()).chars().take(40).collect(); let mut all = folders(); if new.is_empty() { all.retain(|_, f| f != old); } else { for f in all.values_mut().filter(|f| *f == old) { *f = new.clone(); } } keep_folders(all); }
/// Changes a bookmark where it is; the new address comes back.
pub fn change_bookmark(old: &str, url: &str, title: &str, icon: &str, folder: &str) -> Result<String, &'static str> {
    let url = clean(url.trim()); let url = if url.contains("://") { url } else { format!("https://{url}") };
    if !(url.starts_with("https://") || url.starts_with("http://")) || url.contains(char::is_whitespace) || url.split('/').nth(2).and_then(|h| h.rsplit_once(':')).is_some_and(|(_, p)| !p.ends_with(']') && !p.chars().all(|c| c.is_ascii_digit())) || crate::panel::host(&url).is_empty() { return Err("That is not a web address."); }
    if !(icon.is_empty() || icon == "-" || icon.len() < 24_000 && icon.len() % 2 == 0 && icon.starts_with("89504e47") && icon.chars().all(|c| c.is_ascii_hexdigit())) { return Err("This picture cannot be used."); }
    let mut b = bookmarks(); if url != old && b.iter().any(|p| p.url == url) { return Err("You already have a bookmark with this address."); }
    let Some(p) = b.iter_mut().find(|p| p.url == old) else { return Err("This bookmark is not there any more.") }; *p = Page { url: url.clone(), title: clean(title.trim()) };
    replace("bookmarks.txt", &b.iter().map(|p| format!("{}\t{}\n", p.url, p.title)).collect::<String>()); own_icon(old, &url, icon); if old != url { put_in(old, ""); } put_in(&url, folder); Ok(url)
}
/// Adds those that are not there yet; says how many.
pub fn add_bookmarks(new: Vec<Page>) -> usize {
    let mut b = bookmarks(); let mut have: std::collections::HashSet<String> = b.iter().map(|p| p.url.clone()).collect(); let had = b.len();
    for p in new { let p = Page { url: clean(&p.url), title: clean(&p.title) }; if have.insert(p.url.clone()) { b.push(p); } }
    replace("bookmarks.txt", &b.iter().map(|p| format!("{}\t{}\n", p.url, p.title)).collect::<String>()); b.len() - had
}
pub fn add_history(new: Vec<(Page, u64)>) -> usize {
    let old = read("history.txt"); let have: std::collections::HashSet<&str> = old.lines().collect();
    let add: Vec<String> = new.iter().map(|(p, at)| format!("{}\t{}\t{at}", clean(&p.url), clean(&p.title))).filter(|l| !have.contains(&**l)).collect();
    let n = add.len(); replace("history.txt", &(add.join("\n") + if n > 0 { "\n" } else { "" } + &old)); n
}
/// Pages that did not open, to find out why later. The numbers: time, COREWEBVIEW2_WEB_ERROR_STATUS, HTTP status.
pub fn failed(url: &str, why: i32, code: i32) {
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs()); let old = read("errors.txt"); let site = url.split(['?', '#']).next().unwrap_or("");
    let keep: Vec<&str> = old.lines().collect(); let keep = keep[keep.len().saturating_sub(199)..].join("\n"); replace("errors.txt", &format!("{keep}\n{now}\t{why}\t{code}\t{}\n", clean(site)).trim_start());
}
pub fn visited(url: &str, title: &str) {
    if !(url.starts_with("http://") || url.starts_with("https://")) { return; }
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(home().join("history.txt")) {
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let _ = f.write_all(format!("{}\t{}\t{now}\n", clean(url), clean(title)).as_bytes());
    }
}
/// Newest first, each address once, with how often it was opened.
pub fn history() -> Vec<(Page, u32)> {
    let text = fs::read_to_string(home().join("history.txt")).unwrap_or_default();
    let mut seen = std::collections::HashMap::new(); let mut out: Vec<(Page, u32)> = vec![];
    for l in text.lines().rev() {
        let mut p = l.split('\t'); let (Some(u), Some(t)) = (p.next(), p.next()) else { continue };
        let i = *seen.entry(u).or_insert(out.len());
        if i == out.len() { out.push((Page { url: u.into(), title: t.into() }, 0)); }
        out[i].1 += 1;
    }
    out
}
/// Every visit, newest first, with its time; one after another to the same page count once.
pub fn visits(most: usize) -> Vec<(Page, u64)> {
    let text = read("history.txt"); let mut out: Vec<(Page, u64)> = vec![];
    for l in text.lines().rev() { let p: Vec<&str> = l.split('\t').collect(); if p.len() < 2 || out.last().is_some_and(|o| o.0.url == p[0]) { continue; } out.push((Page { url: p[0].into(), title: p[1].into() }, p.get(2).and_then(|t| t.parse().ok()).unwrap_or(0))); if out.len() >= most { break; } } out
}
pub fn forget(url: &str) { let old = read("history.txt"); replace("history.txt", &old.lines().filter(|l| l.split('\t').next() != Some(url)).map(|l| format!("{l}\n")).collect::<String>()); }
pub fn clear_history() { crate::photo::tidy(true); let _ = fs::remove_file(home().join("history.txt")); }
pub fn suggest(typed: &str, from: &[(Page, u32)]) -> Vec<(String, String)> {
    let words: Vec<String> = typed.to_lowercase().split_whitespace().map(String::from).collect();
    if words.is_empty() { return vec![]; }
    let mut hits: Vec<(i64, &Page)> = from.iter().enumerate().filter_map(|(age, (p, n))| {
        let (u, t) = (p.url.to_lowercase(), p.title.to_lowercase());
        if !words.iter().all(|w| u.contains(w) || t.contains(w)) { return None; }
        let bare = u.split_once("://").map_or(&*u, |x| x.1); let bare = bare.strip_prefix("www.").unwrap_or(bare);
        Some((i64::from(*n).min(40) * 5 - age as i64 / 20 + if bare.starts_with(&words[0]) { 200 } else { 0 } - u.len() as i64 / 4, p))
    }).collect();
    hits.sort_by_key(|h| -h.0); let mut had = std::collections::HashSet::new(); // the same page under other addresses is shown once
    hits.retain(|(_, p)| had.insert((p.title.to_lowercase(), p.url.split('/').nth(2).unwrap_or("").to_string()))); hits.into_iter().take(7).map(|(_, p)| (p.url.clone(), p.title.clone())).collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn addresses() {
        for (typed, url) in [("example.com", "https://example.com"), ("  youtube.com/watch?v=1 ", "https://youtube.com/watch?v=1"), ("localhost:3000/a", "http://localhost:3000/a"), ("192.168.1.1", "http://192.168.1.1"),
            ("https://a.b/c d", "https://a.b/c d"), (r"C:\a b\c.html", "file:///C:/a b/c.html"), ("what is 3.5", &*format!("https://www.google.com/search?q=what%20is%203.5&hl={}", language())), ("3.5", &*format!("https://www.google.com/search?q=3.5&hl={}", language())),
            ("c++ & č", &*format!("https://www.google.com/search?q=c%2B%2B%20%26%20%C4%8D&hl={}", language())), ("hello", &*format!("https://www.google.com/search?q=hello&hl={}", language())), ("javascript:alert(1)", &*format!("https://www.google.com/search?q=javascript%3Aalert%281%29&hl={}", language())), ("wait...", &*format!("https://www.google.com/search?q=wait...&hl={}", language()))] { assert_eq!(to_url(typed), url); }
    }
    #[test]
    fn trail() {
        let mut t = Trail::default(); for u in ["a", "b", "c"] { t.moved(u, true, false); }
        t.moved("b", true, true); assert_eq!(t.at, 1); t.moved("c", true, false); assert_eq!(t.at, 2);
        t.aim = t.step(-2); t.moved("a", false, false); assert_eq!((t.at, t.urls.len()), (0, 3)); assert_eq!(t.step(-1), None);
        t.moved("d", true, false); assert_eq!(t.urls, ["a", "d"]); t.moved("a", true, false); assert_eq!(t.urls, ["a", "d", "a"]);
        for i in 0..80 { t.moved(&i.to_string(), true, false); } assert_eq!((t.urls.len(), t.at), (50, 49));
    }
    #[test]
    fn disk() {
        let d = std::env::temp_dir().join(format!("feather-test-{}", std::process::id())); fs::create_dir_all(&d).unwrap(); std::env::set_var("FEATHER_DATA", &d);
        save_session([("https://a", "A\tx\ny", false), ("https://b", "", false)].into_iter(), 1); let (p, at) = session(); assert_eq!((p.len(), at, &*p[0].title, &*p[1].url), (2, 1, "A x y", "https://b"));
        assert!(exposed("http://a.com/") && exposed("http://192.168.1.1/") && !exposed("http://localhost:3000/") && !exposed("http://127.0.0.1:80/x") && !exposed("https://a.com/") && exposed("http://127.0.0.1@a.com/"));
        assert_eq!(encrypted("http://a.com/b?c").as_deref(), Some("https://a.com/b?c")); for u in ["http://192.168.1.1/", "http://a.com:8080/", "http://router.lan/", "http://router/", "https://a.com/", "http://localhost/"] { assert_eq!(encrypted(u), None, "{u}"); }
        assert!(toggle_bookmark("https://a", "A")); assert!(!toggle_bookmark("https://a", "A")); assert!(bookmarks().is_empty());
        for (u, t) in [("https://www.youtube.com/", "YouTube"), ("https://x.com/", "<b>"), ("https://www.youtube.com/", "YouTube"), ("file:///c", "no")] { visited(u, t); }
        let h = history(); assert_eq!((h.len(), h[0].1), (2, 2)); assert_eq!(suggest("you", &h)[0].0, "https://www.youtube.com/"); assert!(suggest("zzz", &h).is_empty()); assert_eq!(escape("<b>\""), "&lt;b>&quot;"); assert_eq!(visits(9).len(), 3); forget("https://x.com/"); assert_eq!(visits(9).len(), 1); visited("https://x.com/", "<b>");
        toggle_bookmark("https://f/1", "one"); put_in("https://f/1", " My\tthings "); assert_eq!(folders()["https://f/1"], "My things"); change_bookmark("https://f/1", "https://f/2", "", "", "My things").unwrap(); assert_eq!((folders().len(), &*folders()["https://f/2"], &*bookmarks()[0].title), (1, "My things", "")); name_folder("My things", "B"); assert_eq!(folders()["https://f/2"], "B"); name_folder("B", ""); assert!(folders().is_empty()); put_in("https://f/2", "C"); toggle_bookmark("https://f/2", ""); assert!(folders().is_empty() && bookmarks().is_empty());
        let png = "89504e470d0a"; toggle_bookmark("https://m/1", "one"); toggle_bookmark("https://m/2", "two");
        assert_eq!(change_bookmark("https://m/1", " m.rs/x ", " a\tb ", png, "").unwrap(), "https://m.rs/x"); assert_eq!((&*bookmarks()[0].url, &*bookmarks()[0].title, bookmarks().len()), ("https://m.rs/x", "a b", 2)); assert_eq!(own_icons()["https://m.rs/x"], png);
        assert_eq!(change_bookmark("https://m.rs/x", "https://m/3", "c", "", "").unwrap(), "https://m/3"); assert_eq!((own_icons().len(), &*own_icons()["https://m/3"]), (1, png));
        for (u, i) in [("https://m/2", ""), ("javascript:alert(1)", ""), ("javascript://x", ""), ("a b", ""), ("", ""), ("https://m/3", "89504e47zz"), ("https://m/3", "414243")] { assert!(change_bookmark("https://m/3", u, "t", i, "").is_err(), "{u} {i}"); } assert!(change_bookmark("https://gone", "https://g", "", "", "").is_err());
        assert_eq!(change_bookmark("https://m/3", "localhost:3000/a", "c", "", "").unwrap(), "https://localhost:3000/a"); change_bookmark("https://localhost:3000/a", "http://[::1]/", "c", "", "").unwrap(); change_bookmark("http://[::1]/", "https://m/3", "c", "", "").unwrap(); change_bookmark("https://m/3", "https://m/3", "c", "-", "").unwrap(); assert!(own_icons().is_empty()); change_bookmark("https://m/3", "https://m/3", "c", png, "").unwrap(); toggle_bookmark("https://m/3", ""); assert!(own_icons().is_empty()); toggle_bookmark("https://m/2", "");
        let p = |u: &str| Page { url: u.into(), title: "t".into() }; assert_eq!((add_bookmarks(vec![p("https://a"), p("https://a"), p("https://b")]), add_bookmarks(vec![p("https://b")])), (2, 0));
        assert_eq!((add_history(vec![(p("https://old"), 5)]), add_history(vec![(p("https://old"), 5)])), (1, 0)); assert_eq!(history().last().unwrap().0.url, "https://old"); assert_eq!(history().len(), 3);
        fs::remove_dir_all(d).unwrap();
    }
}
