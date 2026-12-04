use eframe::egui::{self, Color32, ColorImage};
use image::{imageops::FilterType, RgbaImage};
use std::{
    collections::{HashMap, HashSet},
    ffi::c_void,
    mem::size_of,
    sync::mpsc,
    thread,
    time::Duration,
};
use windows::{
    core::HSTRING,
    Win32::{
        Foundation::{HWND, SIZE},
        Graphics::Gdi::*,
        System::Com::{CoInitializeEx, IBindCtx, COINIT_APARTMENTTHREADED},
        UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_ICONONLY},
    },
};

const SOURCE: i32 = 256;
const CLASSIC: i32 = 48;

pub struct Icons {
    requests: mpsc::Sender<(String, u32)>,
    results: mpsc::Receiver<(String, u32, Option<ColorImage>)>,
    cache: HashMap<String, Option<egui::TextureHandle>>,
    pending: HashSet<String>,
    size: u32,
}

impl Icons {
    pub fn spawn(ctx: egui::Context) -> Self {
        let (requests, jobs) = mpsc::channel::<(String, u32)>();
        let (done, results) = mpsc::channel();
        thread::spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            }
            for (target, size) in jobs {
                let image = extract(&target, size);
                if done.send((target, size, image)).is_err() {
                    break;
                }
                ctx.request_repaint_after(Duration::from_millis(1));
            }
        });
        Self { requests, results, cache: HashMap::new(), pending: HashSet::new(), size: 44 }
    }

    pub fn clear(&mut self) {
        self.cache.clear();
        self.pending.clear();
    }

    pub fn pump(&mut self, ctx: &egui::Context, size: u32) {
        if self.size != size && size > 0 {
            self.size = size;
            self.clear();
        }
        while let Ok((target, size, image)) = self.results.try_recv() {
            if size != self.size || !self.pending.remove(&target) {
                continue;
            }
            let texture =
                image.map(|i| ctx.load_texture(&target, i, egui::TextureOptions::LINEAR));
            self.cache.insert(target, texture);
        }
    }

    pub fn get(&mut self, target: &str) -> Option<Option<egui::TextureId>> {
        if let Some(found) = self.cache.get(target) {
            return Some(found.as_ref().map(|t| t.id()));
        }
        if self.pending.insert(target.to_owned()) {
            let _ = self.requests.send((target.to_owned(), self.size));
        }
        None
    }
}

pub fn extract(target: &str, size: u32) -> Option<ColorImage> {
    let mut raw = fetch(target, SOURCE)?;
    if framed(&raw) {
        raw = fetch(target, CLASSIC).unwrap_or(raw);
    }
    Some(polish(raw, size))
}

fn fetch(target: &str, side: i32) -> Option<RgbaImage> {
    unsafe {
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(&HSTRING::from(target), None::<&IBindCtx>).ok()?;
        let bitmap = factory.GetImage(SIZE { cx: side, cy: side }, SIIGBF_ICONONLY).ok()?;
        let image = read_bitmap(bitmap);
        let _ = DeleteObject(bitmap);
        image
    }
}

fn bounds(raw: &RgbaImage) -> (u32, u32, u32, u32, u32) {
    let (mut left, mut top, mut right, mut bottom) = (raw.width(), raw.height(), 0, 0);
    let mut covered = 0;
    for (x, y, p) in raw.enumerate_pixels() {
        if p[3] > 24 {
            left = left.min(x);
            top = top.min(y);
            right = right.max(x + 1);
            bottom = bottom.max(y + 1);
            covered += 1;
        }
    }
    if right <= left || bottom <= top {
        (left, top, right, bottom) = (0, 0, raw.width(), raw.height());
    }
    (left, top, right, bottom, covered)
}

fn framed(raw: &RgbaImage) -> bool {
    let (left, top, right, bottom, covered) = bounds(raw);
    covered * 100 < (right - left) * (bottom - top) * 14
}

fn polish(raw: RgbaImage, size: u32) -> ColorImage {
    let (left, top, right, bottom, _) = bounds(&raw);
    let (w, h) = (right - left, bottom - top);
    let side = w.max(h);
    let content = image::imageops::crop_imm(&raw, left, top, w, h).to_image();
    let mut square = RgbaImage::new(side, side);
    image::imageops::replace(&mut square, &content, ((side - w) / 2) as i64, ((side - h) / 2) as i64);
    let plated = [(0, 0), (side - 1, 0), (0, side - 1), (side - 1, side - 1)]
        .iter()
        .all(|&(x, y)| square.get_pixel(x, y)[3] > 245);
    let mut out = image::imageops::resize(&square, size, size, FilterType::CatmullRom);
    if plated {
        for p in out.pixels_mut() {
            p[3] = 255;
        }
        round_corners(&mut out, 0.24);
        for p in out.pixels_mut() {
            let a = p[3] as u32;
            for c in 0..3 {
                p[c] = (p[c] as u32 * a / 255) as u8;
            }
        }
    }
    let pixels = out
        .pixels()
        .map(|p| Color32::from_rgba_premultiplied(p[0].min(p[3]), p[1].min(p[3]), p[2].min(p[3]), p[3]))
        .collect();
    ColorImage { size: [size as usize; 2], pixels }
}

pub fn round_corners(image: &mut RgbaImage, ratio: f32) {
    let (w, h) = (image.width() as f32, image.height() as f32);
    let radius = w.min(h) * ratio;
    for (x, y, p) in image.enumerate_pixels_mut() {
        let dx = ((x as f32 + 0.5 - w / 2.0).abs() - (w / 2.0 - radius)).max(0.0);
        let dy = ((y as f32 + 0.5 - h / 2.0).abs() - (h / 2.0 - radius)).max(0.0);
        let cover = (radius - dx.hypot(dy) + 0.5).clamp(0.0, 1.0);
        p[3] = (p[3] as f32 * cover).round() as u8;
    }
}

unsafe fn read_bitmap(bitmap: HBITMAP) -> Option<RgbaImage> {
    let mut info = BITMAP::default();
    let size = size_of::<BITMAP>() as i32;
    if GetObjectW(bitmap, size, Some(&mut info as *mut _ as *mut c_void)) == 0 {
        return None;
    }
    let (w, h) = (info.bmWidth, info.bmHeight.abs());
    let mut header = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    let dc = GetDC(HWND::default());
    let lines = GetDIBits(
        dc, bitmap, 0, h as u32,
        Some(pixels.as_mut_ptr() as *mut c_void), &mut header, DIB_RGB_COLORS,
    );
    ReleaseDC(HWND::default(), dc);
    if lines == 0 {
        return None;
    }
    let opaque = pixels.chunks_exact(4).all(|p| p[3] == 0);
    for p in pixels.chunks_exact_mut(4) {
        p.swap(0, 2);
        if opaque {
            p[3] = 255;
        }
    }
    RgbaImage::from_raw(w as u32, h as u32, pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spots_tiny_icons_lost_in_a_frame() {
        let mut boxed = RgbaImage::new(256, 256);
        for i in 0..256 {
            for (x, y) in [(i, 0), (i, 255), (0, i), (255, i)] {
                boxed.put_pixel(x, y, image::Rgba([90, 90, 90, 255]));
            }
        }
        assert!(framed(&boxed));
        let solid = RgbaImage::from_pixel(256, 256, image::Rgba([9, 9, 9, 255]));
        assert!(!framed(&solid));
    }

    #[test]
    fn trims_padding_and_rounds_plates() {
        let mut padded = RgbaImage::new(256, 256);
        for y in 4..52 {
            for x in 4..52 {
                padded.put_pixel(x, y, image::Rgba([0, 90, 200, 255]));
            }
        }
        let out = polish(padded, 48);
        assert_eq!(out.size, [48, 48]);
        assert_eq!(out.pixels[0].a(), 0);
        assert_eq!(out.pixels[48 * 24 + 1].a(), 255);
        assert_eq!(out.pixels[48 * 24 + 46].a(), 255);
    }
}
