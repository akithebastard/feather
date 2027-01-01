//! Brings in what other browsers saved: password lists (CSV from Google, Firefox, Edge, Bitwarden...), bookmark files,
//! and the bookmarks and history of Firefox, Brave, Chrome and Edge on this PC. Also reads the engine's own files.
use crate::{store::{self, Page}, vault::{self, Login}};
use std::{ffi::{c_char, c_int, c_void, CString}, fs, path::{Path, PathBuf}, ptr::null_mut};
use windows::{core::*, Data::Json::JsonObject, Win32::{Foundation::*, Security::Cryptography::*}};

#[link(name = "winsqlite3", kind = "raw-dylib")]
extern "C" {
    fn sqlite3_open_v2(f: *const c_char, db: *mut *mut c_void, flags: c_int, vfs: *const c_char) -> c_int;
    fn sqlite3_close(db: *mut c_void) -> c_int;
    fn sqlite3_prepare_v2(db: *mut c_void, sql: *const c_char, n: c_int, s: *mut *mut c_void, tail: *mut *const c_char) -> c_int;
    fn sqlite3_step(s: *mut c_void) -> c_int;
    fn sqlite3_finalize(s: *mut c_void) -> c_int;
    fn sqlite3_bind_text(s: *mut c_void, i: c_int, p: *const c_char, n: c_int, free: isize) -> c_int;
    fn sqlite3_bind_int64(s: *mut c_void, i: c_int, v: i64) -> c_int;
    fn sqlite3_column_text(s: *mut c_void, i: c_int) -> *const c_char;
    fn sqlite3_column_bytes(s: *mut c_void, i: c_int) -> c_int;
}
enum Val<'a> { Text(&'a str), Int(i64) }
struct Db(*mut c_void);
impl Drop for Db { fn drop(&mut self) { unsafe { sqlite3_close(self.0); } } }
impl Db {
    fn open(p: &Path, write: bool) -> Option<Db> {
        let f = CString::new(p.to_str()?).ok()?; let mut d = null_mut();
        let ok = unsafe { sqlite3_open_v2(f.as_ptr(), &mut d, if write { 2 } else { 1 }, std::ptr::null()) } == 0; let db = Db(d); ok.then_some(db)
    }
    /// Reads a file the engine has open. It sees what was on disk last, without locks.
    fn peek(p: &Path) -> Option<Db> {
        let f = CString::new(format!("file:///{}?immutable=1", p.to_str()?.replace('\\', "/").replace('%', "%25").replace('?', "%3f").replace('#', "%23"))).ok()?; let mut d = null_mut();
        let ok = p.exists() && unsafe { sqlite3_open_v2(f.as_ptr(), &mut d, 1 | 0x40, std::ptr::null()) } == 0; let db = Db(d); ok.then_some(db)
    }
    /// Every row as text, or None when the database refused.
    fn run(&self, sql: &str, with: &[Val]) -> Option<Vec<Vec<String>>> { unsafe {
        let q = CString::new(sql).ok()?; let mut s = null_mut(); if sqlite3_prepare_v2(self.0, q.as_ptr(), -1, &mut s, null_mut()) != 0 { return None; }
        for (i, v) in with.iter().enumerate() { let i = i as c_int + 1; match v { // -1: the database keeps its own copy
            Val::Text(t) => sqlite3_bind_text(s, i, t.as_ptr() as _, t.len() as _, -1), Val::Int(n) => sqlite3_bind_int64(s, i, *n) }; }
        let columns = sql.split(" FROM ").next().map_or(0, |h| if sql.starts_with("SELECT") { h.split(',').count() } else { 0 }) as c_int; let mut out = vec![];
        let end = loop { match sqlite3_step(s) { 100 => out.push((0..columns).map(|i| { let p = sqlite3_column_text(s, i); if p.is_null() { String::new() } else { String::from_utf8_lossy(std::slice::from_raw_parts(p as *const u8, sqlite3_column_bytes(s, i) as usize)).into_owned() } }).collect()), r => break r } };
        sqlite3_finalize(s); (end == 101).then_some(out)
    } }
}

/// Rows of a CSV file; quotes may hold commas, quotes and line breaks.
fn csv(t: &str) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut cell, mut quoted) = (vec![], vec![], String::new(), false); let mut c = t.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(x) = c.next() { match x {
        '"' if quoted => if c.peek() == Some(&'"') { c.next(); cell.push('"') } else { quoted = false }, '"' if cell.is_empty() => quoted = true,
        ',' if !quoted => row.push(std::mem::take(&mut cell)), '\r' if !quoted => {}
        '\n' if !quoted => { row.push(std::mem::take(&mut cell)); rows.push(std::mem::take(&mut row)); } _ => cell.push(x) } }
    if !cell.is_empty() || !row.is_empty() { row.push(cell); rows.push(row); }
    rows
}
pub fn logins(text: &str) -> Option<Vec<Login>> {
    let mut rows = csv(text).into_iter(); let head: Vec<String> = rows.next()?.iter().map(|h| h.trim().to_lowercase()).collect();
    let find = |names: &[&str]| names.iter().find_map(|n| head.iter().position(|h| h == n));
    let (u, n, p) = (find(&["url", "login_uri", "website", "web site", "origin"])?, find(&["username", "login_username", "login", "user"])?, find(&["password", "login_password"])?);
    Some(rows.filter_map(|r| {
        let (url, user, pass) = (r.get(u)?.trim(), r.get(n)?, r.get(p)?); let url = if url.contains("://") { url.to_string() } else { format!("https://{url}") };
        (!pass.is_empty()).then(|| Some(Login { id: 0, site: vault::site(&url)?, user: user.clone(), pass: pass.clone() })).flatten() // phone app entries (android://) have no page to fill
    }).collect())
}

/// The same list as a file every browser and password manager can import.
pub fn as_csv(all: &[Login]) -> String {
    let q = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
    std::iter::once("name,url,username,password\r\n".to_string()).chain(all.iter().map(|l| format!("{},{},{},{}\r\n", q(l.site.split("://").last().unwrap_or("")), q(&l.site), q(&l.user), q(&l.pass)))).collect()
}
fn unbase64(s: &str) -> Option<Vec<u8>> { unsafe {
    let mut n = 0; let w: Vec<u16> = s.encode_utf16().collect(); CryptStringToBinaryW(&w, CRYPT_STRING_BASE64, None, &mut n, None, None).ok()?;
    let mut b = vec![0; n as usize]; CryptStringToBinaryW(&w, CRYPT_STRING_BASE64, Some(b.as_mut_ptr()), &mut n, None, None).ok()?; b.truncate(n as usize); Some(b)
} }
/// The engine's own key for this profile, which Windows unlocks only for this user.
fn key(engine: &Path) -> Option<Vec<u8>> { unsafe {
    let state = fs::read_to_string(engine.join("Local State")).ok()?; let raw = unbase64(state.split("\"encrypted_key\":\"").nth(1)?.split('"').next()?)?;
    let mut d = raw.strip_prefix(b"DPAPI")?.to_vec(); let i = CRYPT_INTEGER_BLOB { cbData: d.len() as u32, pbData: d.as_mut_ptr() }; let mut o = CRYPT_INTEGER_BLOB::default();
    CryptUnprotectData(&i, None, None, None, None, 0, &mut o).ok()?; let k = std::slice::from_raw_parts(o.pbData, o.cbData as usize).to_vec(); let _ = LocalFree(Some(HLOCAL(o.pbData as _))); (k.len() == 32).then_some(k)
} }
/// "v10", 12 random bytes, AES-256-GCM: how the engine writes them.
fn unseal(key: &[u8], b: &[u8]) -> Option<String> { unsafe {
    let b = b.strip_prefix(b"v10")?; if b.len() < 28 { return None; } let (nonce, rest) = b.split_at(12); let (text, tag) = rest.split_at(rest.len() - 16);
    let mut k = BCRYPT_KEY_HANDLE::default(); BCryptGenerateSymmetricKey(BCRYPT_AES_GCM_ALG_HANDLE, &mut k, None, key, 0).ok().ok()?; let mut out = vec![0; text.len()]; let mut n = 0;
    let i = BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO { cbSize: size_of::<BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO>() as u32, dwInfoVersion: 1, pbNonce: nonce.as_ptr() as _, cbNonce: 12, pbTag: tag.as_ptr() as _, cbTag: 16, ..Default::default() };
    let ok = BCryptDecrypt(k, Some(text), Some(&i as *const _ as _), None, Some(&mut out), &mut n, BCRYPT_FLAGS(0)).is_ok(); let _ = BCryptDestroyKey(k); ok.then(|| String::from_utf8(out).ok()).flatten()
} }
fn unhex(s: &str) -> Vec<u8> { s.as_bytes().chunks_exact(2).filter_map(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok()).collect() }
/// What the engine saved itself, with its row numbers, and how many could not be read.
pub fn engine_logins(engine: &Path) -> Option<(Vec<(i64, Login)>, usize)> {
    let db = Db::peek(&engine.join("Default").join("Login Data"))?; let rows = db.run("SELECT id,origin_url,username_value,hex(password_value) FROM logins WHERE blacklisted_by_user=0", &[])?; if rows.is_empty() { return Some((vec![], 0)); }
    let key = key(engine)?; let all = rows.len();
    let got: Vec<_> = rows.into_iter().filter_map(|r| { let (id, site, pass) = (r[0].parse().ok()?, vault::site(&r[1])?, unseal(&key, &unhex(&r[3])).filter(|p| !p.is_empty())?); Some((id, Login { id: 0, site, user: r[2].clone(), pass })) }).collect(); let unread = all - got.len(); Some((got, unread))
}
/// Takes those rows out of the engine's store, all or none. The engine must not be running.
pub fn engine_forget(engine: &Path, ids: &[i64]) -> bool {
    let Some(db) = Db::open(&engine.join("Default").join("Login Data"), true) else { return false }; if db.run("BEGIN IMMEDIATE", &[]).is_none() { return false; }
    let ok = ids.iter().all(|i| db.run("DELETE FROM logins WHERE id=?", &[Val::Int(*i)]).is_some()); db.run(if ok { "COMMIT" } else { "ROLLBACK" }, &[]).is_some() && ok
}
/// The picture the engine keeps for a site, as it is on disk. Read without disturbing the engine.
pub struct Icons(Option<Db>, String);
impl Icons {
    pub fn open() -> Icons { Icons(Db::peek(&store::home().join("engine").join("EBWebView").join("Default").join("Favicons")), format!("\n{}", store::read("icons.txt"))) }
    /// The engine's icon for a site, else the one Firefox had.
    pub fn of(&self, host: &str) -> Option<String> { self.engine(host).or_else(|| { let at = format!("\n{host}\t"); let i = self.1.find(&at)? + at.len(); Some(self.1[i..].split('\n').next()?.to_string()) }) }
    fn engine(&self, host: &str) -> Option<String> {
        let get = |like: &str| self.0.as_ref()?.run("SELECT hex(b.image_data) FROM icon_mapping m JOIN favicon_bitmaps b ON b.icon_id=m.icon_id WHERE m.page_url LIKE ? AND length(b.image_data) BETWEEN 1 AND 40000 ORDER BY abs(b.width-32),m.id DESC LIMIT 1", &[Val::Text(like)])?.pop()?.pop();
        let short: Vec<&str> = host.rsplit('.').take(2).collect(); get(&format!("http%://{host}/%")).or_else(|| (short.len() == 2 && short[1].len() > 3).then(|| get(&format!("http%://%{}.{}/%", short[1], short[0]))).flatten())
    }
}
pub fn picture(hex: &str) -> Option<crate::icon::Icon> { unsafe { windows::Win32::UI::Shell::SHCreateMemStream(Some(&unhex(hex))) }.and_then(|s| crate::icon::read(&s)) }

/// Links of a bookmark file every browser can export.
pub fn bookmark_file(t: &str) -> Vec<Page> {
    let un = |s: &str| s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&");
    t.split("<A ").chain(t.split("<a ").skip(1)).skip(1).filter_map(|a| { let h = a.find("HREF=\"").or_else(|| a.find("href=\""))?; let u = a[h + 6..].split('"').next()?; let n = a.split_once('>')?.1.split('<').next()?; u.starts_with("http").then(|| Page { url: un(u), title: un(n) }) }).collect()
}
/// Bookmarks and history of the Firefox profile used last, read from a copy so Firefox may stay open.
pub fn firefox() -> Option<(Vec<Page>, Vec<(Page, u64)>)> {
    copied(firefox_file("places.sqlite")?, |db| {
        let page = |r: &Vec<String>| Page { url: r[0].clone(), title: r[1].clone() };
        let b = db.run("SELECT p.url,b.title FROM moz_bookmarks b JOIN moz_places p ON p.id=b.fk WHERE b.type=1 AND p.url LIKE 'http%' ORDER BY b.dateAdded", &[])?;
        let h = db.run("SELECT url,title,last_visit_date/1000000 FROM moz_places WHERE last_visit_date>0 AND hidden=0 AND url LIKE 'http%' ORDER BY last_visit_date DESC LIMIT 5000", &[])?;
        Some((b.iter().map(page).collect(), h.iter().rev().map(|r| (page(r), r[2].parse().unwrap_or(0))).collect()))
    })
}
/// Keeps one small picture for each site Firefox knows, for the address list and our pages.
pub fn firefox_icons() {
    let text = firefox_file("favicons.sqlite").and_then(|p| copied(p, |db| {
        let small = "substr(i.data,1,4)=x'89504E47' AND length(i.data)<12000 AND i.width<=64 ORDER BY abs(i.width-32)"; let mut best = std::collections::HashMap::new();
        for r in db.run(&format!("SELECT p.page_url,i.id FROM moz_pages_w_icons p JOIN moz_icons_to_pages t ON t.page_id=p.id JOIN moz_icons i ON i.id=t.icon_id WHERE {small}"), &[])?.into_iter().chain(db.run(&format!("SELECT i.icon_url,i.id FROM moz_icons i WHERE i.root=1 AND {small}"), &[])?) { best.entry(crate::panel::host(&r[0])).or_insert(r[1].clone()); }
        Some(best.into_iter().take(3000).filter_map(|(h, id)| Some(format!("{h}\t{}\n", db.run("SELECT hex(data) FROM moz_icons WHERE id=?", &[Val::Text(&id)])?.pop()?.pop()?))).collect::<String>())
    })); if let Some(t) = text { store::replace("icons.txt", &t); }
}
/// Browsers built on Chromium, and where they keep their profiles.
pub const OTHERS: [(&str, &str); 3] = [("Brave", r"BraveSoftware\Brave-Browser\User Data"), ("Chrome", r"Google\Chrome\User Data"), ("Edge", r"Microsoft\Edge\User Data")];
/// The History file of the profile used last.
pub fn chromium_file(name: &str) -> Option<PathBuf> { newest(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(OTHERS.iter().find(|o| o.0 == name)?.1), "History") }
/// Bookmarks and history of one of OTHERS. That browser may stay open.
pub fn chromium(name: &str) -> Option<(Vec<Page>, Vec<(Page, u64)>)> {
    let history = chromium_file(name)?; let dir = history.parent()?.to_path_buf();
    // Chromium counts microseconds since 1601.
    let h = copied(history, |db| db.run("SELECT url,title,last_visit_time/1000000-11644473600 FROM urls WHERE last_visit_time>0 AND hidden=0 AND url LIKE 'http%' ORDER BY last_visit_time DESC LIMIT 5000", &[]))?;
    // The second file holds what belongs to a signed-in account.
    let b = ["Bookmarks", "AccountBookmarks"].iter().filter_map(|f| fs::read_to_string(dir.join(f)).ok()).flat_map(|t| chromium_bookmarks(&t)).collect();
    chromium_icons(dir.join("Favicons"));
    Some((b, h.into_iter().rev().map(|r| (Page { url: r[0].clone(), title: r[1].clone() }, r[2].parse().unwrap_or(0))).collect()))
}
fn chromium_bookmarks(json: &str) -> Vec<Page> {
    fn walk(o: &JsonObject, out: &mut Vec<Page>) {
        let s = |k: PCWSTR| unsafe { k.to_hstring() }; let text = |k| o.GetNamedString(&s(k)).map(|t| t.to_string()).unwrap_or_default(); let url = text(w!("url"));
        if url.starts_with("http") { out.push(Page { url, title: text(w!("name")) }); }
        if let Ok(all) = o.GetNamedArray(&s(w!("children"))) { for v in all { if let Ok(o) = v.GetObject() { walk(&o, out); } } }
    }
    let mut out = vec![]; let Ok(roots) = JsonObject::Parse(&HSTRING::from(json)).and_then(|o| o.GetNamedObject(&HSTRING::from("roots"))) else { return out };
    for k in ["bookmark_bar", "other", "synced"] { if let Ok(o) = roots.GetNamedObject(&HSTRING::from(k)) { walk(&o, &mut out); } } out
}
/// Adds that browser's site pictures to the ones already kept.
fn chromium_icons(file: PathBuf) {
    let old = store::read("icons.txt"); let mut have: std::collections::HashSet<String> = old.lines().filter_map(|l| Some(l.split_once('\t')?.0.to_string())).collect();
    let new = copied(file, |db| {
        let mut new = String::new();
        for r in db.run("SELECT m.page_url,b.id FROM icon_mapping m JOIN favicon_bitmaps b ON b.icon_id=m.icon_id WHERE substr(b.image_data,1,4)=x'89504E47' AND length(b.image_data)<12000 AND b.width<=64 ORDER BY abs(b.width-32),m.id DESC", &[])? {
            let host = crate::panel::host(&r[0]).to_string(); if have.len() >= 3000 { break; }
            if have.insert(host.clone()) { if let Some(hex) = db.run("SELECT hex(image_data) FROM favicon_bitmaps WHERE id=?", &[Val::Text(&r[1])])?.pop()?.pop() { new += &format!("{host}\t{hex}\n"); } }
        } Some(new)
    }); if let Some(n) = new { store::replace("icons.txt", &(n + &old)); }
}
/// That file from the profile used last, of all the profiles in a folder.
fn newest(all: PathBuf, name: &str) -> Option<PathBuf> { Some(fs::read_dir(all).ok()?.flatten().map(|d| d.path().join(name)).filter_map(|p| Some((p.metadata().ok()?.modified().ok()?, p))).max()?.1) }
pub fn firefox_file(name: &str) -> Option<PathBuf> { newest(PathBuf::from(std::env::var_os("APPDATA")?).join(r"Mozilla\Firefox\Profiles"), name) }
/// Opens a copy of another browser's file.
fn copied<T>(from: PathBuf, f: impl FnOnce(&Db) -> Option<T>) -> Option<T> {
    let to = store::home().join("import-copy.sqlite"); let wal = |p: &Path| PathBuf::from(format!("{}-wal", p.display()));
    let clear = || for f in [to.clone(), wal(&to), PathBuf::from(format!("{}-shm", to.display()))] { let _ = fs::remove_file(f); };
    clear(); let ok = fs::copy(&from, &to).is_ok(); if wal(&from).exists() { let _ = fs::copy(wal(&from), wal(&to)); }
    let got = ok.then(|| Db::open(&to, true)).flatten().and_then(|db| f(&db)); clear(); got
}

#[cfg(test)]
mod tests {
    #[test] fn bookmarks_out_and_in() { let all = [crate::store::Page { url: "https://a.b/?x=1&y=\"2\"".into(), title: "<b> & 'c'".into() }, crate::store::Page { url: "http://č.rs/".into(), title: "Š".into() }]; let back = super::bookmark_file(&crate::store::as_html(&all)); assert_eq!(back.iter().map(|p| (&*p.url, &*p.title)).collect::<Vec<_>>(), all.iter().map(|p| (&*p.url, &*p.title)).collect::<Vec<_>>()); }
    use super::*;
    #[test]
    fn password_lists() {
        let odd = vec![Login { id: 0, site: "https://ex.com".into(), user: "a,\"b\"".into(), pass: " =x,\"\n\r\nš ".into() }, Login { id: 0, site: "https://b.com".into(), user: "".into(), pass: "p".into() }];
        let back = logins(&as_csv(&odd)).unwrap(); assert_eq!(back.iter().map(|l| (&l.site, &l.user, &l.pass)).collect::<Vec<_>>(), odd.iter().map(|l| (&l.site, &l.user, &l.pass)).collect::<Vec<_>>());
        let g = logins("\u{feff}name,url,username,password,note\r\nx,https://Ex.com/login?a=1,me,\"a,\"\"b\nc\",\r\napp,android://k@com.x/,me,p,\nempty,https://e.com/,me,,\n").unwrap();
        assert_eq!((g.len(), &*g[0].site, &*g[0].pass), (1, "https://ex.com", "a,\"b\nc"));
        let f = logins("\"url\",\"username\",\"password\",\"httpRealm\"\n\"http://a.b:81\",\"\",\"š\",\n").unwrap(); assert_eq!((&*f[0].site, &*f[0].pass), ("http://a.b:81", "š"));
        assert!(logins("a,b\n1,2").is_none() && logins("").is_none());
    }
    #[test]
    fn chromium_marks() {
        let b = super::chromium_bookmarks(r#"{"checksum":"x","roots":{"bookmark_bar":{"children":[{"name":"Š \"1\" \u0107","type":"url","url":"https://a.b/?x=1&y"},{"name":"F","type":"folder","children":[{"name":"in","type":"url","url":"http://c/"},{"name":"js","type":"url","url":"javascript:1"}]}],"type":"folder"},"other":{"children":[{"name":"o","type":"url","url":"https://o/"}]}},"version":1}"#);
        assert_eq!(b.iter().map(|p| format!("{} {}", p.url, p.title)).collect::<Vec<_>>(), ["https://a.b/?x=1&y Š \"1\" ć", "http://c/ in", "https://o/ o"]); assert!(super::chromium_bookmarks("broken").is_empty());
    }
    #[test]
    fn links() { let b = bookmark_file("<DT><H3>F</H3><DT><A HREF=\"https://a/?x=1&amp;y\" ADD_DATE=\"1\">A &amp; B</A><DT><A HREF=\"javascript:1\">no</A>"); assert_eq!((b.len(), &*b[0].url, &*b[0].title), (1, "https://a/?x=1&y", "A & B")); }
}
