//! What the installer does to the PC: the checks, the files, the shortcuts, and all of it backwards.
use std::{fs, os::windows::process::CommandExt, path::{Path, PathBuf}, process::Command};
use windows::{core::*, Win32::{Foundation::*, Security::{Cryptography::*, WinTrust::*}, Storage::FileSystem::GetDiskFreeSpaceExW, System::{Com::*, Registry::*, SystemInformation::*}, UI::Shell::*}};

const APP: &[u8] = include_bytes!("../../target/release/feather.exe");
const LOADER: &[u8] = include_bytes!("../../res/WebView2Loader.dll");
const LICENCE: &[u8] = include_bytes!("../../res/WebView2-LICENSE.txt");
const PAGE: &str = "https://github.com/akithebastard/feather";
/// Microsoft's own small installer for the newest WebView2.
const WEBVIEW: &str = "https://go.microsoft.com/fwlink/p/?LinkId=2124703";
const CLIENT: &str = r"Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
const REMOVE: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Feather";
const MB: u64 = 1 << 20;

/// `trial`: only the files, into a folder of its own. Shortcuts and registry stay as they are.
pub struct Place { pub dir: PathBuf, pub trial: bool }
impl Place {
    /// Beside Feather's data. It was called Wraith once, and such a folder is kept.
    pub fn usual() -> Place {
        let all = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()); let old = all.join("Wraith");
        Place { dir: if old.join("engine").exists() { old } else { all.join("Feather") }, trial: false }
    }
    pub fn app(&self) -> PathBuf { self.dir.join("Feather.exe") }
}

fn hidden(program: &Path) -> Command { let mut c = Command::new(program); c.creation_flags(0x0800_0000); c }
fn windows_tool(name: &str) -> PathBuf { PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into())).join("System32").join(name) }
pub fn build() -> u32 { read(HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", "CurrentBuildNumber").and_then(|b| b.parse().ok()).unwrap_or(0) }

// ---- checks ----
pub fn check_windows() -> std::result::Result<(), String> {
    let mut i = SYSTEM_INFO::default(); unsafe { GetNativeSystemInfo(&mut i) }; let kind = unsafe { i.Anonymous.Anonymous.wProcessorArchitecture };
    if build() < 17763 || ![PROCESSOR_ARCHITECTURE_AMD64, PROCESSOR_ARCHITECTURE_ARM64].contains(&kind) { return Err("Feather needs Windows 10 (version 1809 or newer) or Windows 11, 64-bit.".into()); } Ok(())
}
pub fn check_space(p: &Place, webview: bool) -> std::result::Result<(), String> {
    let _ = fs::create_dir_all(&p.dir); let mut free = 0; let need = if webview { 300 } else { 1000 } * MB;
    if unsafe { GetDiskFreeSpaceExW(&HSTRING::from(p.dir.as_path()), Some(&mut free), None, None) }.is_ok() && free < need { return Err(format!("There is too little free space. Feather needs {} MB, and {} MB are left.", need / MB, free / MB)); } Ok(())
}
/// The installed WebView2, for this user or for everyone.
pub fn webview() -> Option<String> {
    [(HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\"), (HKEY_LOCAL_MACHINE, r"SOFTWARE\"), (HKEY_CURRENT_USER, r"Software\")].iter().find_map(|(root, at)| read(*root, &format!("{at}{CLIENT}"), "pv")).filter(|v| !v.is_empty() && v != "0.0.0.0")
}
/// Downloads Microsoft's installer and makes sure that it really is Microsoft's.
fn fetch_webview(to: &Path) -> std::result::Result<(), String> {
    let got = hidden(&windows_tool("curl.exe")).args(["-sSfL", "--proto", "=https", "--proto-redir", "=https", "--max-time", "300", "--max-filesize", "20000000", "-o"]).arg(to).arg(WEBVIEW).status().is_ok_and(|s| s.success());
    if !got { return Err("Microsoft WebView2 is missing and could not be downloaded. Check your internet connection and try again.".into()); }
    if signer(to).as_deref() != Some("Microsoft Corporation") { let _ = fs::remove_file(to); return Err("The download of Microsoft WebView2 was damaged. Please try again.".into()); } Ok(())
}
pub fn add_webview() -> std::result::Result<(), String> {
    let dir = std::env::temp_dir().join(format!("feather-setup-{}", std::process::id())); fs::create_dir_all(&dir).map_err(|e| e.to_string())?; let file = dir.join("MicrosoftEdgeWebview2Setup.exe");
    let r = fetch_webview(&file).and_then(|_| { let _ = hidden(&file).args(["/silent", "/install"]).status(); webview().map(|_| ()).ok_or_else(|| "Microsoft WebView2 could not be installed. Install it from microsoft.com (search for WebView2 Runtime), then try again.".into()) });
    let _ = fs::remove_dir_all(dir); r
}
/// Functions of libraries that Windows would also take from the folder the setup lies in, often the downloads folder, before the first line of it runs. Asked for by name, they only come from Windows itself.
macro_rules! late { ($dll:literal $(fn $n:ident($($a:ident: $t:ty),*) -> $r:ty = $none:expr;)*) => { $(#[allow(non_snake_case)] pub unsafe fn $n($($a: $t),*) -> $r { unsafe {
    use windows::Win32::System::LibraryLoader::*; let Some(p) = LoadLibraryExW(w!($dll), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok().and_then(|m| GetProcAddress(m, PCSTR(concat!(stringify!($n), "\0").as_ptr()))) else { return $none };
    std::mem::transmute::<_, unsafe extern "system" fn($($t),*) -> $r>(p)($($a),*)
} })* } }
late! { "dwmapi.dll" fn DwmSetWindowAttribute(h: HWND, what: i32, to: *const u32, size: u32) -> i32 = -1; }
late! { "crypt32.dll" fn CertGetNameStringW(c: *const CERT_CONTEXT, kind: u32, flags: u32, more: *const u8, to: *mut u16, room: u32) -> u32 = 0; }
late! { "wintrust.dll"
    fn WinVerifyTrust(h: HWND, how: *mut GUID, d: *mut WINTRUST_DATA) -> i32 = -1;
    fn WTHelperProvDataFromStateData(h: HANDLE) -> *mut CRYPT_PROVIDER_DATA = std::ptr::null_mut();
    fn WTHelperGetProvSignerFromChain(d: *mut CRYPT_PROVIDER_DATA, i: u32, counter: BOOL, n: u32) -> *mut CRYPT_PROVIDER_SGNR = std::ptr::null_mut();
    fn WTHelperGetProvCertFromChain(s: *mut CRYPT_PROVIDER_SGNR, i: u32) -> *mut CRYPT_PROVIDER_CERT = std::ptr::null_mut();
}
/// Who signed a program, if Windows trusts the signature.
fn signer(file: &Path) -> Option<String> { unsafe {
    let name = HSTRING::from(file); let mut f = WINTRUST_FILE_INFO { cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32, pcwszFilePath: PCWSTR(name.as_ptr()), ..Default::default() };
    let mut d = WINTRUST_DATA { cbStruct: size_of::<WINTRUST_DATA>() as u32, dwUIChoice: WTD_UI_NONE, fdwRevocationChecks: WTD_REVOKE_NONE, dwUnionChoice: WTD_CHOICE_FILE, dwStateAction: WTD_STATEACTION_VERIFY, ..Default::default() }; d.Anonymous.pFile = &mut f;
    let mut how = WINTRUST_ACTION_GENERIC_VERIFY_V2; let good = WinVerifyTrust(HWND(-1isize as _), &mut how, &mut d) == 0;
    let who = if good { let p = WTHelperProvDataFromStateData(d.hWVTStateData); let s = WTHelperGetProvSignerFromChain(p, 0, false.into(), 0); let c = WTHelperGetProvCertFromChain(s, 0); (!c.is_null()).then(|| { let mut b = [0u16; 200]; let n = CertGetNameStringW((*c).pCert, CERT_NAME_SIMPLE_DISPLAY_TYPE, 0, std::ptr::null(), b.as_mut_ptr(), b.len() as u32) as usize; String::from_utf16_lossy(&b[..n.saturating_sub(1)]) }) } else { None };
    d.dwStateAction = WTD_STATEACTION_CLOSE; WinVerifyTrust(HWND(-1isize as _), &mut how, &mut d); who
} }

// ---- registry ----
fn read(root: HKEY, key: &str, name: &str) -> Option<String> { let mut b = [0u16; 300]; let mut n = 600; unsafe { RegGetValueW(root, &HSTRING::from(key), &HSTRING::from(name), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as _), Some(&mut n)) }.is_ok().then(|| String::from_utf16_lossy(&b[..(n as usize / 2).saturating_sub(1)])) }
fn write(key: &str, name: &str, v: &str) { let b: Vec<u16> = v.encode_utf16().chain([0]).collect(); unsafe { let _ = RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), REG_SZ.0, Some(b.as_ptr() as _), (b.len() * 2) as u32); } }
fn number(key: &str, name: &str, v: u32) { unsafe { let _ = RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), REG_DWORD.0, Some(&v as *const _ as _), 4); } }

// ---- installing ----
/// Writes a program file. One that is running cannot be written over, but it can be renamed.
fn lay(to: &Path, b: &[u8]) -> std::io::Result<()> {
    if fs::read(to).is_ok_and(|old| old == b) { return Ok(()); }
    let new = to.with_extension("new"); fs::write(&new, b)?; if fs::rename(&new, to).is_ok() { return Ok(()); }
    let name = to.file_stem().unwrap_or_default().to_string_lossy().into_owned(); let end = to.extension().unwrap_or_default().to_string_lossy().into_owned();
    let old = (0..9).map(|i| to.with_file_name(format!("{name}-old{}.{end}", if i == 0 { String::new() } else { i.to_string() }))).find(|o| { let _ = fs::remove_file(o); !o.exists() }).ok_or(std::io::ErrorKind::PermissionDenied)?;
    fs::rename(to, &old)?; fs::rename(&new, to).inspect_err(|_| { let _ = fs::rename(&old, to); })
}
pub fn files(p: &Place) -> std::result::Result<(), String> {
    let me = std::env::current_exe().and_then(fs::read);
    fs::create_dir_all(&p.dir).and_then(|_| lay(&p.app(), APP)).and_then(|_| lay(&p.dir.join("WebView2Loader.dll"), LOADER)).and_then(|_| lay(&p.dir.join("WebView2-LICENSE.txt"), LICENCE)).and_then(|_| lay(&p.dir.join("Uninstall.exe"), &me?)).map_err(|e| format!("The files could not be written. Close Feather and try again. ({e})"))
}
fn known(id: &GUID) -> Option<PathBuf> { unsafe { let s = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?; let p = s.to_string().ok(); CoTaskMemFree(Some(s.0 as _)); p.map(PathBuf::from) } }
fn links() -> [Option<PathBuf>; 2] { [known(&FOLDERID_Programs), known(&FOLDERID_Desktop)].map(|d| d.map(|d| d.join("Feather.lnk"))) }
fn link(at: &Path, app: &Path) -> Result<()> { unsafe {
    let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?; l.SetPath(&HSTRING::from(app))?; l.SetWorkingDirectory(&HSTRING::from(app.parent().unwrap_or(app)))?; l.SetDescription(w!("The lightweight browser"))?; l.cast::<IPersistFile>()?.Save(&HSTRING::from(at), true)
} }
/// Start menu, desktop (only the first time), and the list of installed apps.
pub fn announce(p: &Place, first: bool) -> std::result::Result<(), String> {
    if p.trial { return Ok(()); } let [menu, desk] = links();
    let menu = menu.ok_or("The Start menu was not found.")?; link(&menu, &p.app()).map_err(|e| format!("The Start menu entry could not be made. ({e})"))?;
    if let (true, Some(d)) = (first, desk) { let _ = link(&d, &p.app()); }
    let gone = p.dir.join("Uninstall.exe"); for (k, v) in [("DisplayName", "Feather"), ("DisplayVersion", env!("CARGO_PKG_VERSION")), ("Publisher", "akithebastard"), ("URLInfoAbout", PAGE), ("DisplayIcon", &p.app().to_string_lossy()), ("InstallLocation", &p.dir.to_string_lossy()), ("UninstallString", &format!("\"{}\"", gone.display()))] { write(REMOVE, k, v); }
    number(REMOVE, "NoModify", 1); number(REMOVE, "NoRepair", 1); number(REMOVE, "EstimatedSize", (APP.len() * 2 + LOADER.len()) as u32 / 1024); Ok(())
}

// ---- removing ----
/// The program files only; with `data`, the whole folder with bookmarks, passwords and logins.
pub fn remove(p: &Place, data: bool) -> std::result::Result<(), String> {
    let ours: Vec<PathBuf> = fs::read_dir(&p.dir).map_err(|_| "Feather was not found.")?.flatten().map(|f| f.path()).filter(|f| { let n = f.file_name().unwrap_or_default().to_string_lossy().to_lowercase(); n == "webview2loader.dll" || n == "webview2-license.txt" || n == "uninstall.exe" || n == "feather.exe" || ["feather-old", "uninstall-old", "webview2loader-old"].iter().any(|s| n.starts_with(s)) }).collect();
    // A running program cannot be opened for writing: nothing is touched then.
    if ours.iter().any(|f| fs::OpenOptions::new().write(true).open(f).is_err()) { return Err("Feather is still open. Close it and try again.".into()); }
    for f in &ours { fs::remove_file(f).map_err(|e| format!("{} could not be removed. ({e})", f.display()))?; }
    if data { fs::remove_dir_all(&p.dir).map_err(|e| format!("Feather is removed, but some of its data could not be. ({e})"))?; } else { let _ = fs::remove_dir(&p.dir); }
    if p.trial { return Ok(()); }
    if let (true, Some(all)) = (data, std::env::var_os("APPDATA").filter(|a| !a.is_empty())) { let _ = fs::remove_dir_all(PathBuf::from(all).join("Feather backups")); } // the daily copies hold the same things
    for l in links().into_iter().flatten() { let _ = fs::remove_file(l); }
    unsafe { for k in [REMOVE, r"Software\Clients\StartMenuInternet\Feather", r"Software\Classes\FeatherURL"] { let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(k)); } let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, w!(r"Software\RegisteredApplications"), w!("Feather")); SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None); } Ok(())
}
/// A program cannot delete itself, so the removal runs from a copy in the temporary folder.
pub fn from_elsewhere(p: &Place) -> bool {
    let Ok(me) = std::env::current_exe() else { return false }; if me.parent() != Some(&p.dir) { return false; }
    let to = std::env::temp_dir().join("Feather-Uninstall.exe"); if fs::copy(&me, &to).is_err() { return false; }
    let mut c = Command::new(to); c.arg("--uninstall"); if p.trial { c.arg("--into").arg(&p.dir); } c.current_dir(std::env::temp_dir()).spawn().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn place(n: &str) -> Place { let dir = std::env::temp_dir().join(format!("feather-setup-test-{n}-{}", std::process::id())); fs::create_dir_all(&dir).unwrap(); Place { dir, trial: true } }
    #[test] fn this_pc_is_fine() { assert!(check_windows().is_ok()); assert!(webview().is_some()); }
    #[test] fn installs_and_keeps_data() { let p = place("keep"); files(&p).unwrap(); assert_eq!(fs::read(p.app()).unwrap(), APP); fs::write(p.dir.join("bookmarks.txt"), "x").unwrap(); files(&p).unwrap(); remove(&p, false).unwrap(); let left: Vec<_> = fs::read_dir(&p.dir).unwrap().flatten().map(|f| f.file_name()).collect(); assert_eq!(left, ["bookmarks.txt"]); files(&p).unwrap(); remove(&p, true).unwrap(); assert!(!p.dir.exists()); }
    #[test] fn replaces_a_running_program() { let p = place("run"); fs::copy(windows_tool("ping.exe"), p.app()).unwrap(); let mut c = hidden(&p.app()).args(["-n", "20", "127.0.0.1"]).spawn().unwrap(); files(&p).unwrap(); assert_eq!(fs::read(p.app()).unwrap(), APP); assert!(remove(&p, true).unwrap_err().contains("still open")); assert!(p.app().exists()); c.kill().unwrap(); c.wait().unwrap(); remove(&p, true).unwrap(); }
    #[test] fn webview_comes_from_microsoft() { let p = place("web"); let f = p.dir.join("w.exe"); fetch_webview(&f).unwrap(); let mut b = fs::read(&f).unwrap(); let i = b.len() / 2; b[i] ^= 1; fs::write(&f, b).unwrap(); assert_eq!(signer(&f), None); fs::write(&f, APP).unwrap(); assert_eq!(signer(&f), None); fs::remove_dir_all(p.dir).unwrap(); }
}
