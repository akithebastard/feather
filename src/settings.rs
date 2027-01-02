//! What the user can change. Kept as "name<tab>value" lines in settings.txt.
use crate::{rgb, store, Look};
use windows::Win32::Foundation::COLORREF;

pub const THEMES: [(&str, Look); 7] = [
    ("Dark", look(0x15181b, 0x212529, 0x16191c, 0xc6cbcf, 0x858f96, 0x32383d, 0x6cb6ff)), ("Black", look(0x0c0c0e, 0x19191c, 0x202024, 0xc4c4c8, 0x838389, 0x26262a, 0xb79cff)),
    ("Midnight", look(0x0c1222, 0x172036, 0x0e1527, 0xc2c9da, 0x7f8bab, 0x26314f, 0x7da2ff)), ("Forest", look(0x0f1a15, 0x1a2822, 0x111d17, 0xc0cdc6, 0x7d9689, 0x293b32, 0x5fd39a)),
    ("Plum", look(0x1a1020, 0x291b31, 0x1c1223, 0xcfc3d4, 0x9883a1, 0x3c2947, 0xe58bd6)), ("Crimson", look(0x0d0708, 0x1c0f12, 0x261418, 0xd0c4c6, 0x998084, 0x371b20, 0xd0384a)), ("Light", look(0xe3e5e8, 0xfafafb, 0xeceef0, 0x1b1f23, 0x616a72, 0xd2d6da, 0x2467d1)) ];
pub const FONTS: [&str; 7] = ["Segoe UI Variable Text", "Segoe UI", "Bahnschrift", "Calibri", "Verdana", "Tahoma", "Arial"];
pub const SEARCH: [(&str, &str); 5] = [("Google", "https://www.google.com/search?q="), ("DuckDuckGo", "https://duckduckgo.com/?q="), ("Bing", "https://www.bing.com/search?q="), ("Brave", "https://search.brave.com/search?q="), ("Startpage", "https://www.startpage.com/do/search?query=")];
const fn look(back: u32, front: u32, field: u32, ink: u32, soft: u32, hot: u32, mark: u32) -> Look { Look { back: rgb(back), front: rgb(front), field: rgb(field), ink: rgb(ink), soft: rgb(soft), hot: rgb(hot), mark: rgb(mark) } }

#[derive(Clone, PartialEq, Debug)]
pub struct Prefs { pub theme: String, pub accent: Option<u32>, pub font: String, pub size: i32, pub search: usize, pub youtube: bool, pub film: bool, /** The bookmarks under the address: 0 never, 1 on the start page, 2 always. */ pub marks: u8, pub plain: bool, pub offer: bool, /** What the list under the address offers while typing. */ pub hint_past: bool, pub hint_marks: bool, /** Encrypted connections first, with a question before the others. */ pub safe: bool, pub picture: String, pub tint: u32, pub force_dark: bool, pub sleep: u64, /** The step the first-start questions are at, from 1; 0 when they are over. */ pub setup: u8, pub btroblox: bool,
    /// How much lighter or darker each theme is, -100 to 100; one that is not here is as it came.
    pub bright: std::collections::BTreeMap<String, i32> }
impl Default for Prefs { fn default() -> Self { Prefs { theme: "Black".into(), accent: Some(0xffffff), font: FONTS[0].into(), size: 14, search: 0, youtube: false, film: false, marks: 1, plain: true, offer: true, hint_past: true, hint_marks: true, safe: true, picture: String::new(), tint: 0x808080, force_dark: false, sleep: 30, setup: 0, btroblox: false, bright: [("Black".to_string(), 45)].into() } } }
impl Prefs {
    pub fn load() -> Prefs { let mut p = Prefs::default(); for l in store::read("settings.txt").lines() { if let Some((k, v)) = l.split_once('\t') { p.set(k, v); } } p }
    /// Anything unknown or out of range is left as it was.
    pub fn set(&mut self, name: &str, v: &str) {
        match name {
            // Our own copy in our own folder; never a path from anywhere else.
            "picture" if v.is_empty() || (v.starts_with("start.") && v[6..].chars().all(|c| c.is_ascii_alphanumeric())) => { self.picture = v.into(); if v.is_empty() && self.theme == "Picture" { self.theme = "Black".into(); self.accent = Prefs::default().accent; } }
            "tint" => if let Some(c) = v.strip_prefix('#').filter(|h| h.len() == 6).and_then(|h| u32::from_str_radix(h, 16).ok()) { self.tint = c },
            "theme" if v == "Like Windows" || v == "Picture" || THEMES.iter().any(|t| t.0 == v) => self.theme = v.into(),
            "accent" if v.is_empty() => self.accent = None, "accent" => if let Some(c) = v.strip_prefix('#').filter(|h| h.len() == 6).and_then(|h| u32::from_str_radix(h, 16).ok()) { self.accent = Some(c) },
            "font" if FONTS.contains(&v) => self.font = v.into(), "size" => if let Ok(n @ 11..=20) = v.parse() { self.size = n },
            "search" => if let Some(i) = SEARCH.iter().position(|s| s.0 == v) { self.search = i },
            "bright" => for (t, n) in v.split(',').filter_map(|x| x.split_once('=')) { if let (true, Ok(n @ -100..=100)) = (["Like Windows", "Picture"].contains(&t) || THEMES.iter().any(|x| x.0 == t), n.parse()) { self.bright.insert(t.into(), n); } },
            "youtube" => self.youtube = v == "1", "film" => self.film = v == "1", "marks" => if let Ok(n @ 0..=2) = v.parse() { self.marks = n }, "plain" => self.plain = v == "1", "offer" => self.offer = v == "1", "hint_past" => self.hint_past = v == "1", "hint_marks" => self.hint_marks = v == "1", "safe" => self.safe = v == "1", "force_dark" => self.force_dark = v == "1", "sleep" => if let Ok(n) = v.parse() { self.sleep = n }, "setup" => if let Ok(n @ 0..=20) = v.parse() { self.setup = n }, "btroblox" => self.btroblox = v == "1", _ => {}
        }
    }
    pub fn save(&self) {
        let accent = self.accent.map_or(String::new(), |a| format!("#{a:06x}")); let b = |on| if on { "1" } else { "0" }.to_string();
        store::replace("settings.txt", &[("theme", self.theme.clone()), ("accent", accent), ("font", self.font.clone()), ("size", self.size.to_string()), ("search", SEARCH[self.search].0.into()), ("film", b(self.film)), ("marks", self.marks.to_string()), ("youtube", b(self.youtube)), ("plain", b(self.plain)), ("offer", b(self.offer)), ("hint_past", b(self.hint_past)), ("hint_marks", b(self.hint_marks)), ("safe", b(self.safe)), ("picture", self.picture.clone()), ("tint", format!("#{:06x}", self.tint)), ("force_dark", b(self.force_dark)), ("sleep", self.sleep.to_string()), ("setup", self.setup.to_string()), ("btroblox", b(self.btroblox)), ("bright", self.bright.iter().map(|(t, n)| format!("{t}={n}")).collect::<Vec<_>>().join(","))].map(|(k, v)| format!("{k}\t{v}\n")).concat());
    }
}

/// A whole dark look around one colour.
pub fn look_of(tint: u32) -> Look {
    let (h, s, _) = crate::icon::hsv((tint >> 16 & 255) as f64, (tint >> 8 & 255) as f64, (tint & 255) as f64); let grey = s < 0.1;
    let c = |s: f64, l: f64| { let f = |n: f64| { let k = (n + h / 30.0) % 12.0; let a = s * l.min(1.0 - l); ((l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)) * 255.0).round() as u32 }; f(0.0) << 16 | f(8.0) << 8 | f(4.0) }; let t = if grey { 0.0 } else { 0.18 + s * 0.22 };
    look(c(t, 0.06), c(t, 0.105), c(t, 0.14), c(t * 0.4, 0.79), c(t * 0.4, 0.57), c(t, 0.19), if grey { c(0.0, 0.8) } else { c(0.45 + s * 0.4, 0.68) })
}
/// How well one colour can be read on another: 1 is not at all, 21 the most.
fn far(a: COLORREF, b: COLORREF) -> f64 {
    let lum = |c: COLORREF| (0..3).map(|i| { let v = (c.0 >> (8 * i) & 255) as f64 / 255.0; [0.2126, 0.7152, 0.0722][i] * if v <= 0.04 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } }).sum::<f64>() + 0.05;
    let (a, b) = (lum(a), lum(b)); if a > b { a / b } else { b / a }
}
/// A theme with the user's accent and brightness. An accent that cannot be seen on it (black on a dark one) is skipped.
pub fn dressed(mut k: Look, accent: Option<u32>, n: i32) -> Look { if let Some(c) = accent.map(rgb).filter(|c| far(*c, k.front) > 1.8) { k.mark = c; } brighter(k, n) }
/// The same theme lighter or darker. Text on a dark one goes along, so it stays readable.
pub fn brighter(k: Look, n: i32) -> Look {
    let mix = |c: COLORREF, most: i32| COLORREF((0..3).map(|i| { let v = (c.0 >> (8 * i) & 255) as i32; ((v + if n > 0 { (255 - v) * most * n / 10000 } else { v * most * n / 10000 }) as u32) << (8 * i) }).sum());
    let (lit, text) = if n > 0 { if k.dark() { (18, 38) } else { (45, 0) } } else if k.dark() { (75, 0) } else { (18, 25) };
    let mut to = Look { back: mix(k.back, lit), front: mix(k.front, lit), field: mix(k.field, lit), hot: mix(k.hot, lit), ink: mix(k.ink, text), soft: mix(k.soft, text), mark: k.mark };
    // The accent stays readable on the new background.
    let least = far(k.mark, k.front).min(far(k.mark, k.back)).clamp(3.0, 4.0); for _ in 0..20 { if far(to.mark, to.front).min(far(to.mark, to.back)) >= least { break; } to.mark = COLORREF((0..3).map(|i| { let v = to.mark.0 >> (8 * i) & 255; (if k.dark() { v + (255 - v).div_ceil(12) } else { v - v / 12 }) << (8 * i) }).sum()); }
    to
}
#[cfg(test)]
mod tests { use super::*;
    #[test] fn every_theme_can_be_read() {
        let accents = [None].into_iter().chain([0, 0xffffff, 0x808080, 0x0000ff, 0x400000, 0xffff00, 0xc93444, 0xff8a5c, 0xe0b33f, 0x5fd39a, 0x6cb6ff, 0xb79cff, 0xe58bd6].map(Some)).collect::<Vec<_>>();
        let pictures = [0x808080, 0x2040c0, 0xffee00, 0x00ff00, 0xff0000, 0x000000, 0xffffff].map(|t| ("Picture", look_of(t))); let mut worst = [("", 0, None, 99.0); 4];
        for (name, k) in THEMES.into_iter().chain(pictures) { for &a in &accents { for n in (-100..=100).step_by(5) {
            let b = dressed(k, a, n); assert_eq!(b.dark(), k.dark());
            // Links on Google are the accent with some of the text colour in it, as in google.js.
            let link = COLORREF((0..3).map(|i| { let v = |c: COLORREF| c.0 >> (8 * i) & 255; ((v(b.mark) * 6 + v(b.ink) * 4) / 10) << (8 * i) }).sum());
            for on in [b.back, b.front] { for (i, (c, least)) in [(b.ink, 6.0), (b.soft, 3.6), (link, 3.0), (b.mark, 2.9)].into_iter().enumerate() { let f = far(c, on); if f < worst[i].3 { worst[i] = (name, n, a, f); } assert!(f >= least, "{name} {n} {a:x?} text {i}: {f:.2}"); } }
        } } }
        println!("worst {worst:x?}");
        let mut p = Prefs::default(); p.set("bright", "Dark=40,Nope=5,Plum=900"); assert_eq!(p.bright.into_iter().collect::<Vec<_>>(), [("Black".to_string(), 45), ("Dark".to_string(), 40)]);
    }
    #[test] fn bad_values_change_nothing() { let mut p = Prefs::default(); for (k, v) in [("theme", "x'><script>"), ("font", "Comic"), ("size", "900"), ("search", "?"), ("sleep", "-1"), ("setup", "900"), ("accent", "red"), ("picture", "..\\x.png"), ("picture", "start.a/b"), ("tint", "blue")] { p.set(k, v); } assert_eq!(p, Prefs::default()); p.set("accent", "#00ff7f"); p.set("theme", "Plum"); assert_eq!((p.accent, &*p.theme), (Some(0xff7f), "Plum")); let k = look_of(0x2040c0); assert!(k.dark() && k.mark.0 >> 16 > k.mark.0 & 255); }
}
