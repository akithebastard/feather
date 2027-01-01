//! Site icons as 16 point pictures.
use windows::{core::*, Win32::{Graphics::{Gdi::*, Imaging::*}, System::Com::*}};

pub struct Icon { pub bits: Vec<u8>, pub size: u32 }
pub fn read(s: &IStream) -> Option<Icon> { unsafe { decode(s).ok() } }
unsafe fn decode(s: &IStream) -> Result<Icon> {
    let size = crate::px(16) as u32;
    let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
    let frame = f.CreateDecoderFromStream(s, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
    let c = f.CreateFormatConverter()?; c.Initialize(&frame, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
    let z = f.CreateBitmapScaler()?; z.Initialize(&c, size, size, WICBitmapInterpolationModeFant)?;
    let mut bits = vec![0u8; (size * size * 4) as usize]; z.CopyPixels(std::ptr::null(), size * 4, &mut bits)?;
    Ok(Icon { bits, size })
}
pub fn draw(d: HDC, i: &Icon, x: i32, y: i32) { unsafe {
    let mut h = BITMAPINFO::default(); let n = i.size as i32;
    h.bmiHeader = BITMAPINFOHEADER { biSize: 40, biWidth: n, biHeight: -n, biPlanes: 1, biBitCount: 32, ..Default::default() };
    let mut p = std::ptr::null_mut();
    if let Ok(b) = CreateDIBSection(None, &h, DIB_RGB_COLORS, &mut p, None, 0) {
        std::ptr::copy_nonoverlapping(i.bits.as_ptr(), p as *mut u8, i.bits.len());
        let m = CreateCompatibleDC(None); let old = SelectObject(m, b.into());
        let _ = AlphaBlend(d, x, y, n, n, m, 0, 0, n, n, BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 });
        SelectObject(m, old); let _ = DeleteDC(m); let _ = DeleteObject(b.into());
    }
} }
/// A picture file cut and scaled to fill w × h, as rows of blue, green, red, nothing.
pub fn picture(file: &std::path::Path, w: i32, h: i32) -> Option<Vec<u8>> { unsafe { (|| -> Result<Vec<u8>> {
    let (w, h) = (w.max(1) as u32, h.max(1) as u32); let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
    fit(&f, &f.CreateDecoderFromFilename(&HSTRING::from(file), None, windows::Win32::Foundation::GENERIC_READ, WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?, w as i32, h as i32)
})().ok() } }
pub fn fit(f: &IWICImagingFactory, frame: &IWICBitmapFrameDecode, w: i32, h: i32) -> Result<Vec<u8>> { unsafe {
    let (w, h) = (w.max(1) as u32, h.max(1) as u32); let (mut iw, mut ih) = (0, 0); frame.GetSize(&mut iw, &mut ih)?;
    let k = (w as f64 / iw.max(1) as f64).max(h as f64 / ih.max(1) as f64); let (sw, sh) = (((iw as f64 * k).round() as u32).max(w), ((ih as f64 * k).round() as u32).max(h));
    let z = f.CreateBitmapScaler()?; z.Initialize(frame, sw, sh, WICBitmapInterpolationModeFant)?; let c = f.CreateFormatConverter()?; c.Initialize(&z, &GUID_WICPixelFormat32bppBGR, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
    let mut bits = vec![0u8; (w * h * 4) as usize]; c.CopyPixels(&WICRect { X: ((sw - w) / 2) as i32, Y: ((sh - h) / 2) as i32, Width: w as i32, Height: h as i32 }, w * 4, &mut bits)?; Ok(bits)
} }
/// The colour a picture is mostly about: the strongest hue, or its grey.
pub fn main_colour(bits: &[u8]) -> u32 {
    let mut hues = [[0f64; 4]; 24]; let mut grey = [0f64; 4];
    for p in bits.chunks_exact(4) { let (b, g, r) = (p[0] as f64, p[1] as f64, p[2] as f64); let (hue, s, v) = hsv(r, g, b); let k = s * s * v; for (o, x) in hues[(hue / 15.0) as usize % 24].iter_mut().zip([r * k, g * k, b * k, k]) { *o += x; } for (o, x) in grey.iter_mut().zip([r, g, b, 1.0]) { *o += x; } }
    let near = |i: usize| hues[i][3] + (hues[(i + 1) % 24][3] + hues[(i + 23) % 24][3]) / 2.0; let best = (0..24).max_by(|a, b| near(*a).total_cmp(&near(*b))).unwrap_or(0); let c = if near(best) > grey[3] * 0.012 { hues[best] } else { grey };
    let n = |i: usize| (c[i] / c[3].max(1e-9)).round() as u32; n(0) << 16 | n(1) << 8 | n(2)
}
/// Hue in degrees, strength and brightness from 0 to 1.
pub fn hsv(r: f64, g: f64, b: f64) -> (f64, f64, f64) { let (hi, lo) = (r.max(g).max(b), r.min(g).min(b)); let d = hi - lo; let h = if d == 0.0 { 0.0 } else if hi == r { 60.0 * ((g - b) / d).rem_euclid(6.0) } else if hi == g { 60.0 * ((b - r) / d + 2.0) } else { 60.0 * ((r - g) / d + 4.0) }; (h, if hi == 0.0 { 0.0 } else { d / hi }, hi / 255.0) }
#[cfg(test)]
mod tests { use super::*;
    #[test] fn colours() { let paint = |a: [u8; 4], n: usize, b: [u8; 4], m: usize| [a.repeat(n), b.repeat(m)].concat(); let (h, _, _) = { let c = main_colour(&paint([200, 40, 20, 0], 30, [128, 128, 128, 0], 70)); hsv((c >> 16) as f64, (c >> 8 & 255) as f64, (c & 255) as f64) }; assert!((210.0..245.0).contains(&h), "{h}"); assert_eq!(main_colour(&paint([90, 90, 90, 0], 9, [90, 90, 90, 0], 1)), 0x5a5a5a); }
}
