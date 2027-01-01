//! Add-ons: installed from the "extensions" folder and kept up to date from their makers' own releases.
//! The check is a separate short run of this program (`--update-addons`), so it costs the browser no memory.
use crate::store::home;
use std::{fs, os::windows::process::CommandExt, path::{Path, PathBuf}, process::Command, time::{Duration, SystemTime}};
use windows::Win32::Security::Cryptography::*;

enum From { GitHub(&'static str, &'static str), Store(&'static str) }
const KNOWN: [(&str, From); 3] = [
    ("uBlock Origin Lite", From::GitHub("uBlockOrigin/uBOL-home", ".edge.zip")), ("SponsorBlock", From::GitHub("ajayyy/SponsorBlock", "/EdgeExtension.zip")), ("BTRoblox", From::Store("hbkpclpemjeibhioopcebchdmohaieln")) ];

pub fn folder() -> PathBuf { home().join("extensions") }
fn tool(name: &str) -> Command { let mut c = Command::new(PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into())).join("System32").join(name)); c.creation_flags(0x0800_0000); c }
fn get(url: &str, to: &Path) -> Option<()> { (url.starts_with("https://") && tool("curl.exe").args(["-sSfL", "--proto", "=https", "--proto-redir", "=https", "--max-time", "120", "--max-filesize", "80000000", "-A", "Mozilla/5.0", "-o"]).arg(to).arg(url).status().ok()?.success()).then_some(()) }
pub fn value(json: &str, key: &str) -> Option<String> { let r = json.split(&format!("\"{key}\"")).nth(1)?.trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?; Some(r.split('"').next()?.into()) }
fn version(dir: &Path) -> Option<String> { value(&fs::read_to_string(dir.join("manifest.json")).ok()?, "version") }
fn sha256(b: &[u8]) -> String { let mut h = [0u8; 32]; unsafe { let _ = BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, b, &mut h); } h.iter().map(|x| format!("{x:02x}")).collect() }
/// Address and checksum of the release file with this ending.
fn asset(json: &str, end: &str) -> Option<(String, String)> {
    let mut at = 0; while let Some(i) = json[at..].find("\"browser_download_url\"") { let i = at + i; let url = value(&json[i..], "browser_download_url")?; at = i + 20;
        if url.ends_with(end) { let d = json[..i].rfind("\"digest\"")?; return Some((url, value(&json[d..], "digest")?.strip_prefix("sha256:")?.into())); } } None
}
fn fetch(name: &str, from: &From, tmp: &Path) -> Option<()> {
    let have = version(&folder().join(name)).unwrap_or_default(); let (file, zip) = (tmp.join("answer"), tmp.join("file.zip"));
    match from {
        From::GitHub(repo, end) => {
            get(&format!("https://api.github.com/repos/{repo}/releases/latest"), &file)?; let j = fs::read_to_string(&file).ok()?; let tag = value(&j, "tag_name")?; if tag.trim_start_matches('v') == have { return None; }
            let (url, sum) = asset(&j, end)?; if !url.starts_with(&format!("https://github.com/{repo}/releases/download/")) { return None; }
            get(&url, &zip)?; if sha256(&fs::read(&zip).ok()?) != sum { return None; }
        }
        From::Store(id) => {
            let ask = |r: &str| format!("https://clients2.google.com/service/update2/crx?response={r}&prodversion=140.0&acceptformat=crx2,crx3&x=id%3D{id}%26v%3D0%26uc");
            get(&ask("updatecheck"), &file)?; let x = fs::read_to_string(&file).ok()?; if !have.is_empty() && x.contains(&format!(" version=\"{have}\"")) { return None; }
            get(&ask("redirect"), &zip)?; let b = fs::read(&zip).ok()?; if b.get(..4)? != b"Cr24" { return None; } let head = u32::from_le_bytes(b.get(8..12)?.try_into().ok()?) as usize; fs::write(&zip, b.get(12 + head..)?).ok()?;
        }
    }
    let new = tmp.join("new"); fs::create_dir(&new).ok()?; if !tool("tar.exe").arg("-xf").arg(&zip).arg("-C").arg(&new).status().ok()?.success() { return None; }
    if version(&new)? == have { return None; } let _ = fs::remove_dir_all(new.join("_metadata")); // the store's own checksums, refused in an unpacked add-on
    // Windows keeps the files compressed from here on: a third of the space, and they read just as fast. No harm if it cannot.
    let mut all = std::ffi::OsString::from("/s:"); all.push(&new); let _ = tool("compact.exe").args(["/c", "/a", "/i", "/q", "/exe:lzx"]).arg(all).stdout(std::process::Stdio::null()).status();
    // Only laid ready here; the browser puts it in place before it starts the engine.
    let ready = folder().join("ready"); let _ = fs::create_dir_all(&ready); let to = ready.join(name); let _ = fs::remove_dir_all(&to); fs::rename(&new, to).ok()
}
/// BTRoblox only comes when asked for; the other two belong to Feather.
fn wanted(name: &str) -> bool { name != "BTRoblox" || folder().join(name).exists() || crate::settings::Prefs::load().btroblox }
pub fn update() {
    let tmp = folder().join(format!("download-{}", std::process::id()));
    for (name, from) in KNOWN.iter().filter(|k| wanted(k.0)) { let _ = fs::remove_dir_all(&tmp); if fs::create_dir_all(&tmp).is_ok() { fetch(name, from, &tmp); } }
    let _ = fs::remove_dir_all(&tmp); if finder().is_some() || crate::settings::Prefs::load().film { get_finder(); }
    // One that did not arrive is tried again at the next start, not tomorrow.
    if KNOWN.iter().filter(|k| wanted(k.0)).all(|k| [folder(), folder().join("ready")].iter().any(|d| d.join(k.0).join("manifest.json").exists())) { let _ = fs::write(folder().join("checked.txt"), ""); }
}
/// yt-dlp, which finds the address of a YouTube video for the small player.
pub fn finder() -> Option<PathBuf> { Some(home().join("finder").join("yt-dlp.exe")).filter(|p| p.exists()) }
pub fn get_finder() -> Option<()> {
    let tmp = home().join(format!("finder-{}", std::process::id())); let _ = fs::remove_dir_all(&tmp); fs::create_dir_all(&tmp).ok()?;
    let done = (|| { let (file, zip, new) = (tmp.join("answer"), tmp.join("file.zip"), tmp.join("new")); get("https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest", &file)?; let j = fs::read_to_string(&file).ok()?; let tag = value(&j, "tag_name")?; let to = home().join("finder"); if fs::read_to_string(to.join("version.txt")).is_ok_and(|v| v == tag) { return None; }
        let (url, sum) = asset(&j, "/yt-dlp_win.zip")?; if !url.starts_with("https://github.com/yt-dlp/yt-dlp/releases/download/") { return None; } get(&url, &zip)?; if sha256(&fs::read(&zip).ok()?) != sum { return None; }
        fs::create_dir(&new).ok()?; if !tool("tar.exe").arg("-xf").arg(&zip).arg("-C").arg(&new).status().ok()?.success() { return None; } fs::write(new.join("version.txt"), tag).ok()?; let old = tmp.join("old"); if to.exists() { fs::rename(&to, &old).ok()?; } if fs::rename(&new, &to).is_err() { let _ = fs::rename(&old, &to); return None; } Some(()) })();
    let _ = fs::remove_dir_all(&tmp); done
}
/// True when the check is due; the caller then looks for a new Feather too.
pub fn update_daily() -> bool {
    let fresh = fs::metadata(folder().join("checked.txt")).and_then(|m| m.modified()).ok().and_then(|t| SystemTime::now().duration_since(t).ok()).is_some_and(|d| d < Duration::from_secs(86400));
    let due = !fresh && std::env::var_os("FEATHER_DATA").is_none(); if due { update_soon(); } due
}
pub fn update_soon() { if let Ok(me) = std::env::current_exe() { let _ = Command::new(me).arg("--update-addons").spawn(); } }
/// The same, telling when it is over, on another thread.
pub fn update_now(done: impl FnOnce() + Send + 'static) { std::thread::spawn(move || { if let Ok(me) = std::env::current_exe() { let _ = Command::new(me).arg("--update-addons").status(); } done() }); }
/// How each of them stands, as name and 0: on its way, 1: in, 2: did not arrive, 3: not asked for.
pub fn states(busy: bool) -> String {
    let added = fs::read_to_string(folder().join("added.txt")).unwrap_or_default();
    KNOWN.iter().map(|(n, _)| format!("{n}\t{}\n", if added.lines().any(|l| l.split('\t').next() == Some(n)) { 1 } else if !wanted(n) { 3 } else if busy { 0 } else { 2 })).collect()
}
/// Looks for a new Feather in a short run of its own; `done` gets the answer of `update_self`, on another thread.
pub fn look(done: impl FnOnce(i32) + Send + 'static) { std::thread::spawn(move || done(std::env::current_exe().and_then(|me| Command::new(me).arg("--update").status()).ok().and_then(|s| s.code()).unwrap_or(2))); }
/// Where new versions of Feather itself come from: a GitHub repository as owner/name.
const OWN: &str = "akithebastard/feather";
fn numbers(v: &str) -> Vec<u32> { v.trim().trim_start_matches('v').split('.').map(|n| n.parse().unwrap_or(0)).collect() }
fn newer(v: &str) -> bool { numbers(v) > numbers(env!("CARGO_PKG_VERSION")) }
/// What changed: each version, newest first, and under it its changes with a tab in front. Every release needs its own.
const NEWS: &str = include_str!("../res/news.txt");
/// The patch notes, once after an update. 1.0.2 and older did not note which version ran here last.
pub fn news() -> Option<&'static str> {
    let f = home().join("seen.txt"); let seen = fs::read_to_string(&f).unwrap_or_default(); let own = env!("CARGO_PKG_VERSION");
    if numbers(&seen) >= numbers(own) { return None; } fs::write(f, own).ok().map(|_| NEWS)
}
fn laid() -> PathBuf { home().join("update") }
/// The version that lies ready to be installed.
pub fn ready() -> Option<String> { let t = fs::read_to_string(laid().join("version.txt")).ok()?; let v = t.lines().next()?.to_string(); (newer(&v) && laid().join("Feather.exe").exists()).then_some(v) }
/// 0: a new version is ready, 1: this is the newest, 2: could not find out, 3: there is no place to look yet.
pub fn update_self() -> i32 {
    if ready().is_some() { return 0; }
    (|| { let test = std::env::var("FEATHER_UPDATES").ok().filter(|_| std::env::var_os("FEATHER_DATA").is_some()).map(PathBuf::from); // a folder, for tests
        if OWN.is_empty() && test.is_none() { return Some(3); } let _ = fs::remove_dir_all(laid()); fs::create_dir_all(laid()).ok()?; let (file, exe) = (laid().join("answer"), laid().join("Feather.exe"));
        match &test { Some(t) => { fs::copy(t.join("latest.json"), &file).ok()?; } None => get(&format!("https://api.github.com/repos/{OWN}/releases/latest"), &file)? }
        let j = fs::read_to_string(&file).ok()?; let v = value(&j, "tag_name")?; if !newer(&v) { return Some(1); }
        let (url, sum) = asset(&j, "/Feather.exe")?; if !url.starts_with(&format!("https://github.com/{OWN}/releases/download/")) { return None; }
        match &test { Some(t) => { fs::copy(t.join("Feather.exe"), &exe).ok()?; } None => get(&url, &exe)? }
        let b = fs::read(&exe).ok()?; if !b.starts_with(b"MZ") || sha256(&b) != sum { let _ = fs::remove_file(exe); return None; }
        fs::write(laid().join("version.txt"), format!("{}\n{sum}\n", v.trim_start_matches('v'))).ok()?; Some(0)
    })().unwrap_or(2)
}
/// Puts the new program in the place of this one. The running file cannot be replaced, only renamed.
pub fn install() -> Option<()> {
    ready()?; let exe = laid().join("Feather.exe"); let sum = fs::read_to_string(laid().join("version.txt")).ok()?.lines().nth(1)?.to_string(); if sha256(&fs::read(&exe).ok()?) != sum { let _ = fs::remove_dir_all(laid()); return None; }
    let me = std::env::current_exe().ok()?; let old = me.with_extension("old"); let _ = fs::remove_file(&old); fs::rename(&me, &old).ok()?;
    if fs::rename(&exe, &me).or_else(|_| fs::copy(&exe, &me).map(|_| ())).is_err() { let _ = fs::remove_file(&me); let _ = fs::rename(&old, &me); return None; }
    let _ = fs::remove_dir_all(laid()); Some(())
}
pub fn random() -> String { let mut b = [0u8; 16]; unsafe { let _ = BCryptGenRandom(None, &mut b, BCRYPT_USE_SYSTEM_PREFERRED_RNG); } b.iter().map(|x| format!("{x:02x}")).collect() }
/// `new`: only those that are not there yet, as the engine may be using the others.
pub fn put_in_place(new: bool) {
    let Ok(all) = fs::read_dir(folder().join("ready")) else { return };
    for d in all.flatten() { let (to, old) = (folder().join(d.file_name()), folder().join("old")); let _ = fs::remove_dir_all(&old); let had = to.exists();
        if had && (new || fs::rename(&to, &old).is_err()) { continue; } if fs::rename(d.path(), &to).is_err() && had { let _ = fs::rename(&old, &to); } let _ = fs::remove_dir_all(&old); }
}
pub fn installed() -> Vec<PathBuf> { fs::read_dir(folder()).map(|d| d.flatten().map(|d| d.path()).filter(|d| d.join("manifest.json").exists()).collect()).unwrap_or_default() }
/// Name, version and settings page of each, for the settings page. The id is noted when the engine takes one in.
pub fn listed() -> Vec<(String, String, Option<String>)> {
    let ids = fs::read_to_string(folder().join("added.txt")).unwrap_or_default();
    installed().iter().map(|d| { let n = d.file_name().unwrap_or_default().to_string_lossy().into_owned(); let m = fs::read_to_string(d.join("manifest.json")).unwrap_or_default();
        let page = m.split("\"options_ui\"").nth(1).and_then(|o| value(o, "page")).or_else(|| value(&m, "options_page")).or_else(|| value(&m, "default_popup"));
        let id = ids.lines().rev().find_map(|l| l.split_once('\t').filter(|x| x.0 == n).map(|x| x.1.to_string())); (n, value(&m, "version").unwrap_or_default(), id.zip(page).map(|(i, p)| format!("chrome-extension://{i}/{}", p.trim_start_matches('/')))) }).collect()
}
#[cfg(test)]
mod tests { use super::*;
    #[test] fn versions() { assert!(newer("v99.0") && newer("1.10000.0") && !newer(env!("CARGO_PKG_VERSION")) && !newer("0.1.9") && !newer("")); }
    #[test] fn every_version_has_news() { let mut l = NEWS.lines(); assert_eq!(l.next(), Some(env!("CARGO_PKG_VERSION"))); assert!(l.next().is_some_and(|l| l.starts_with('\t'))); }
    #[test] fn release() { let j = r#"{"tag_name":"v1.2","assets":[{"name":"a.zip","digest":"sha256:aa","browser_download_url":"https://x/a.zip"},{"name":"E.zip","digest": "sha256:bb","browser_download_url": "https://x/E.zip"}]}"#; assert_eq!(asset(j, "/E.zip"), Some(("https://x/E.zip".into(), "bb".into()))); assert_eq!(asset(j, "/F.zip"), None); assert_eq!(value(j, "tag_name").unwrap(), "v1.2"); assert_eq!(sha256(b"abc")[..8], *"ba7816bf"); }
}
