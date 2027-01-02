//! A copy of what cannot be made again, one folder a day for the last week. Written only when the window has closed
//! and only if something changed, so it costs nothing while browsing. Outside our own folder, so it outlives that one.
use crate::store::home;
use std::{fs, path::PathBuf};

const FILES: [&str; 7] = ["bookmarks.txt", "mark-icons.txt", "mark-folders.txt", "settings.txt", "history.txt", "session.txt", "passwords.dat"];
/// What was there just before a backup was put back.
pub const BEFORE: &str = "before the last restore";

pub fn folder() -> PathBuf { if std::env::var_os("FEATHER_DATA").is_some() { home().join("backups") } else { { let all = PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()); let (old, new) = (all.join("Wraith backups"), all.join("Feather backups")); if old.exists() && !new.exists() { let _ = fs::rename(old, &new); } new } } }
fn is_day(s: &str) -> bool { s.len() == 10 && s.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() }) }
/// Newest first.
pub fn list() -> Vec<String> {
    let mut all: Vec<String> = fs::read_dir(folder()).into_iter().flatten().flatten().filter_map(|f| f.file_name().into_string().ok()).filter(|n| is_day(n)).collect(); all.sort(); all.reverse();
    if folder().join(BEFORE).exists() { all.push(BEFORE.into()); } all
}
fn copy(name: &str) -> std::io::Result<()> {
    let (new, to) = (folder().join("new"), folder().join(name)); let _ = fs::remove_dir_all(&new); fs::create_dir_all(&new)?;
    for f in FILES { if home().join(f).exists() { fs::copy(home().join(f), new.join(f))?; } } // whole before it replaces anything
    if to.exists() { fs::remove_dir_all(&to)?; } fs::rename(new, to)
}
pub fn save(today: &str) {
    let all: Vec<String> = list().into_iter().filter(|n| is_day(n)).collect(); let same = |d: &String| FILES.iter().all(|f| fs::read(home().join(f)).ok() == fs::read(folder().join(d).join(f)).ok());
    if all.first().is_some_and(same) || !home().join("settings.txt").exists() && !home().join("bookmarks.txt").exists() && !home().join("history.txt").exists() { return; }
    if copy(today).is_ok() { for old in list().iter().filter(|n| is_day(n)).skip(7) { let _ = fs::remove_dir_all(folder().join(old)); } }
}
/// Puts that day back. Files the backup does not have stay as they are.
pub fn restore(name: &str) -> std::io::Result<()> {
    if !list().iter().any(|n| n == name) { return Err(std::io::ErrorKind::NotFound.into()); }
    let from: Vec<(&str, Vec<u8>)> = FILES.iter().filter_map(|f| fs::read(folder().join(name).join(f)).ok().map(|b| (*f, b))).collect(); // read first: it may be the one about to be replaced
    copy(BEFORE)?; for (f, b) in from { let new = home().join(format!("{f}.new")); fs::write(&new, b)?; fs::rename(new, home().join(f))?; } Ok(())
}
#[cfg(test)]
mod tests { #[test] fn days() { assert!(super::is_day("2026-12-31")); for s in ["2026-12-3", "..", "2026-12-31x", "new", super::BEFORE] { assert!(!super::is_day(s)); } } }
