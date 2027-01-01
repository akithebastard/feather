//! Logins, in one file that Windows opens only for this user. The engine's own password store is not used.
use crate::store;
use std::{fs, io::Write, path::Path, time::SystemTime};
use windows::Win32::{Foundation::*, Security::Cryptography::*};

#[derive(Clone)]
pub struct Login { pub id: u64, pub site: String, pub user: String, pub pass: String }
pub const LOCKED: &str = "The saved passwords could not be opened, so nothing was changed. They can only be read by the Windows user who saved them.";

/// "https://host" or "https://host:81", the part a password belongs to.
pub fn site(url: &str) -> Option<String> {
    let (scheme, rest) = url.trim().split_once("://")?; let scheme = scheme.to_ascii_lowercase(); let host = rest.split(['/', '?', '#']).next()?.rsplit('@').next()?.to_lowercase();
    let host = host.strip_suffix(if scheme == "https" { ":443" } else { ":80" }).unwrap_or(&host);
    (matches!(&*scheme, "http" | "https") && !host.is_empty() && !host.contains(char::is_whitespace)).then(|| format!("{scheme}://{host}"))
}
fn same(a: &str, b: &str) -> bool { a.replacen("://www.", "://", 1) == b.replacen("://www.", "://", 1) }
pub fn of<'a>(all: &'a [Login], site: &str) -> Vec<&'a Login> { all.iter().filter(|l| same(&l.site, site)).collect() }

pub fn windows_seal(b: &[u8], on: bool) -> Option<Vec<u8>> { unsafe {
    let i = CRYPT_INTEGER_BLOB { cbData: b.len() as u32, pbData: b.as_ptr() as _ }; let mut o = CRYPT_INTEGER_BLOB::default(); const QUIET: u32 = 1; // never asks anything
    if on { CryptProtectData(&i, None, None, None, None, QUIET, &mut o) } else { CryptUnprotectData(&i, None, None, None, None, QUIET, &mut o) }.ok()?;
    let v = std::slice::from_raw_parts(o.pbData, o.cbData as usize).to_vec(); std::ptr::write_bytes(o.pbData, 0, o.cbData as usize); let _ = LocalFree(Some(HLOCAL(o.pbData as _))); Some(v)
} }
fn pack(all: &[Login]) -> String { let e = |s: &str| s.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n").replace('\r', "\\r"); all.iter().map(|l| format!("{}\t{}\t{}\t{}\n", l.id, e(&l.site), e(&l.user), e(&l.pass))).collect() }
fn unpack(t: &str) -> Option<Vec<Login>> {
    let u = |s: &str| { let mut o = String::new(); let mut c = s.chars(); while let Some(x) = c.next() { o.push(if x == '\\' { match c.next() { Some('t') => '\t', Some('n') => '\n', Some('r') => '\r', _ => '\\' } } else { x }); } o };
    t.lines().map(|l| { let p: Vec<&str> = l.split('\t').collect(); (p.len() == 4).then(|| Some(Login { id: p[0].parse().ok()?, site: u(p[1]), user: u(p[2]), pass: u(p[3]) })).flatten() }).collect()
}
/// None when there is a file that cannot be read: then nothing may be written over it.
pub fn load() -> Option<Vec<Login>> {
    match fs::read(store::home().join("passwords.dat")) { Ok(b) => unpack(&String::from_utf8(windows_seal(&b, false)?).ok()?), Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(vec![]), Err(_) => None }
}
fn save(all: &[Login]) -> bool {
    let (new, file) = (store::home().join("passwords.new"), store::home().join("passwords.dat")); let Some(b) = windows_seal(pack(all).as_bytes(), true) else { return false };
    fs::File::create(&new).and_then(|mut f| { f.write_all(&b)?; f.sync_all() }).and_then(|_| fs::rename(&new, &file)).is_ok() && fs::read(&file).is_ok_and(|x| x == b)
}
/// Changes the list and writes it, or leaves everything as it was.
pub fn change<R>(f: impl FnOnce(&mut Vec<Login>) -> R) -> Result<R, &'static str> { let mut all = load().ok_or(LOCKED)?; let r = f(&mut all); if save(&all) { Ok(r) } else { Err("The passwords could not be saved. Nothing was changed.") } }
fn fresh(all: &[Login]) -> u64 { let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64); all.iter().map(|l| l.id + 1).max().unwrap_or(0).max(now) }
/// Adds a login, or gives the one with that site and name the new password.
pub fn put(all: &mut Vec<Login>, site: &str, user: &str, pass: &str) {
    if let Some(l) = all.iter_mut().find(|l| same(&l.site, site) && l.user == user) { l.pass = pass.into(); return; }
    let id = fresh(all); all.push(Login { id, site: site.into(), user: user.into(), pass: pass.into() });
}
/// Adds those that are not there; what is there stays. Says how many were new.
pub fn add(new: Vec<Login>) -> Result<usize, &'static str> { change(|all| { let had = all.len(); for l in new { if !all.iter().any(|o| same(&o.site, &l.site) && o.user == l.user) { put(all, &l.site, &l.user, &l.pass); } } all.len() - had }) }
/// Twenty letters, digits and signs, without the ones that look alike.
pub fn invent() -> String {
    const SETS: [&[u8]; 4] = [b"abcdefghijkmnpqrstuvwxyz", b"ABCDEFGHJKLMNPQRSTUVWXYZ", b"23456789", b"!#%+-=?_"]; let all = SETS.concat();
    loop { let mut b = [0u8; 64]; if unsafe { BCryptGenRandom(None, &mut b, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.is_err() { return String::new(); }
        let s: Vec<u8> = b.iter().map(|x| *x as usize).filter(|x| *x < 256 / all.len() * all.len()).map(|x| all[x % all.len()]).take(20).collect(); if s.len() == 20 && SETS.iter().all(|k| s.iter().any(|c| k.contains(c))) { return String::from_utf8(s).unwrap_or_default(); } }
}
/// What the engine saved before Feather had its own store moves over once. Its file is copied aside first.
pub fn adopt(engine: &Path) {
    let mark = store::home().join("passwords-moved.txt"); let file = engine.join("Default").join("Login Data"); if mark.exists() || !file.exists() { return; }
    let Some((found, unread)) = crate::import::engine_logins(engine) else { return }; let ids: Vec<i64> = found.iter().map(|f| f.0).collect();
    if !found.is_empty() { if add(found.into_iter().map(|f| f.1).collect()).is_err() || fs::copy(&file, store::home().join("engine-passwords-backup.db")).is_err() || !crate::import::engine_forget(engine, &ids) { return; } }
    let _ = fs::write(mark, format!("{} moved, {unread} could not be read\n", ids.len()));
}
#[cfg(test)]
mod tests { use super::*;
    #[test] fn logins() {
        let l = vec![Login { id: 1, site: "https://a.com".into(), user: "me\t\\n".into(), pass: "p\\\n\r\tš".into() }]; let s = windows_seal(pack(&l).as_bytes(), true).unwrap(); assert!(!s.windows(5).any(|w| w == b"a.com"));
        let b = unpack(&String::from_utf8(windows_seal(&s, false).unwrap()).unwrap()).unwrap(); assert_eq!((&*b[0].user, &*b[0].pass, b[0].id), ("me\t\\n", "p\\\n\r\tš", 1)); assert!(unpack("broken").is_none());
        assert_eq!((site("https://U@Ex.com:443/x?y"), site("ftp://a"), site("http://1.1.1.1:81/")), (Some("https://ex.com".into()), None, Some("http://1.1.1.1:81".into())));
        for (o, n) in [("https://www.a.com", 1), ("http://a.com", 0), ("https://b.a.com", 0), ("https://a.com.evil.com", 0)] { assert_eq!(of(&l, o).len(), n, "{o}"); }
        let mut v = l; put(&mut v, "https://www.a.com", "me\t\\n", "new"); put(&mut v, "https://a.com", "other", "x"); assert_eq!((v.len(), &*v[0].pass), (2, "new")); assert!(v[1].id > 1); let g = invent(); assert!(g.len() == 20 && g != invent());
    }
}
