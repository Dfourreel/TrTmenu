use eframe::egui::{self, ColorImage};
use image::AnimationDecoder;
use std::{
    fs::File,
    io::BufReader,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use windows::{
    core::{Interface, GUID, HSTRING, PROPVARIANT},
    Win32::{
        Foundation::{HMODULE, TRUE},
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_HARDWARE,
            Direct3D11::*,
            Dxgi::IDXGIAdapter,
        },
        Media::MediaFoundation::*,
        System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED},
    },
};

pub const VIDEO_EXTENSIONS: &[&str] = &["mp4", "m4v", "mov", "wmv", "avi", "mkv"];
pub const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "bmp", "webp", "gif"];

#[derive(Clone, Copy, PartialEq)]
pub struct Style {
    pub size: [usize; 2],
    pub grayscale: bool,
    pub blur: bool,
    pub fps: u32,
}

#[derive(Default)]
struct Shared {
    frame: Mutex<Option<ColorImage>>,
    error: Mutex<Option<String>>,
    published: AtomicUsize,
    quit: AtomicBool,
    playing: AtomicBool,
}

pub struct Background {
    shared: Arc<Shared>,
    texture: Option<egui::TextureHandle>,
}

impl Background {
    pub fn start(path: String, style: Style, ctx: egui::Context) -> Self {
        let shared = Arc::new(Shared::default());
        let worker = Worker { shared: shared.clone(), style, ctx };
        thread::spawn(move || {
            let extension = path.rsplit('.').next().unwrap_or("").to_lowercase();
            let result = if VIDEO_EXTENSIONS.contains(&extension.as_str()) {
                worker.video(&path)
            } else if extension == "gif" {
                worker.gif(&path)
            } else {
                worker.still(&path)
            };
            if let Err(message) = result {
                *worker.shared.error.lock().unwrap() = Some(message);
                worker.ctx.request_repaint();
            }
        });
        Self { shared, texture: None }
    }

    pub fn set_playing(&self, playing: bool) {
        self.shared.playing.store(playing, Ordering::Relaxed);
    }

    pub fn error(&self) -> Option<String> {
        self.shared.error.lock().unwrap().clone()
    }

    pub fn texture(&mut self, ctx: &egui::Context) -> Option<egui::TextureId> {
        if let Some(frame) = self.shared.frame.lock().unwrap().take() {
            let options = egui::TextureOptions::LINEAR;
            match &mut self.texture {
                Some(t) => t.set(frame, options),
                None => self.texture = Some(ctx.load_texture("fond", frame, options)),
            }
        }
        self.texture.as_ref().map(|t| t.id())
    }
}

impl Drop for Background {
    fn drop(&mut self) {
        self.shared.quit.store(true, Ordering::Relaxed);
    }
}

struct Worker {
    shared: Arc<Shared>,
    style: Style,
    ctx: egui::Context,
}

impl Worker {
    fn quitting(&self) -> bool {
        self.shared.quit.load(Ordering::Relaxed)
    }

    fn paused(&self) -> bool {
        self.shared.published.load(Ordering::Relaxed) > 0
            && !self.shared.playing.load(Ordering::Relaxed)
    }

    fn wait_while_paused(&self) {
        while self.paused() && !self.quitting() {
            thread::sleep(Duration::from_millis(80));
        }
    }

    fn publish(&self, frame: ColorImage) {
        *self.shared.frame.lock().unwrap() = Some(frame);
        self.shared.published.fetch_add(1, Ordering::Relaxed);
        self.ctx.request_repaint_after(Duration::from_millis(1));
    }

    fn publish_rgba(&self, image: &image::RgbaImage) {
        let (w, h, raw) = (image.width() as usize, image.height() as usize, image.as_raw());
        self.publish(compose(w, h, self.style, |x, y| {
            let i = (y * w + x) * 4;
            [raw[i], raw[i + 1], raw[i + 2], raw[i + 3]]
        }));
    }

    fn interval(&self) -> Duration {
        Duration::from_secs_f64(1.0 / self.style.fps as f64)
    }

    fn still(&self, path: &str) -> Result<(), String> {
        let image = image::open(path).map_err(|e| format!("Image illisible : {e}"))?;
        self.publish_rgba(&image.to_rgba8());
        Ok(())
    }

    fn gif(&self, path: &str) -> Result<(), String> {
        let fail = |e: &dyn std::fmt::Display| format!("GIF illisible : {e}");
        while !self.quitting() {
            let file = BufReader::new(File::open(path).map_err(|e| fail(&e))?);
            let decoder = image::codecs::gif::GifDecoder::new(file).map_err(|e| fail(&e))?;
            let mut count = 0;
            for frame in decoder.into_frames() {
                self.wait_while_paused();
                if self.quitting() {
                    break;
                }
                let frame = frame.map_err(|e| fail(&e))?;
                let delay = Duration::from(frame.delay()).max(self.interval());
                self.publish_rgba(frame.buffer());
                thread::sleep(delay);
                count += 1;
            }
            if count <= 1 {
                break;
            }
        }
        Ok(())
    }

    fn video(&self, path: &str) -> Result<(), String> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let result = MFStartup(MF_VERSION, MFSTARTUP_FULL).and_then(|()| {
                let played = self
                    .open(path, true)
                    .or_else(|_| self.open(path, false))
                    .and_then(|reader| self.play(reader));
                let _ = MFShutdown();
                played
            });
            CoUninitialize();
            result.map_err(|e| format!("Vidéo illisible : {}", e.message()))
        }
    }

    unsafe fn open(&self, path: &str, hardware: bool) -> windows::core::Result<IMFSourceReader> {
        let mut attributes = None;
        MFCreateAttributes(&mut attributes, 3)?;
        let attributes = attributes.ok_or_else(windows::core::Error::from_win32)?;
        attributes.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)?;
        if hardware {
            attributes.SetUnknown(&MF_SOURCE_READER_D3D_MANAGER, &device_manager()?)?;
        }
        let reader = MFCreateSourceReaderFromURL(&HSTRING::from(path), &attributes)?;
        let stream = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

        let native = reader.GetNativeMediaType(stream, 0)?;
        let size = native.GetUINT64(&MF_MT_FRAME_SIZE)?;
        let (mut w, mut h) = ((size >> 32) as u32, size as u32);
        if matches!(native.GetUINT32(&MF_MT_VIDEO_ROTATION), Ok(90 | 270)) {
            std::mem::swap(&mut w, &mut h);
        }
        let [tw, th] = self.style.size;
        let scale = (tw as f32 / w.max(1) as f32).max(th as f32 / h.max(1) as f32).min(1.0);
        let even = |v: u32| (((v as f32 * scale).ceil() as u32).max(16) + 1) & !1;

        let wanted = MFCreateMediaType()?;
        wanted.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        wanted.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
        wanted.SetUINT64(&MF_MT_FRAME_SIZE, ((even(w) as u64) << 32) | even(h) as u64)?;
        if reader.SetCurrentMediaType(stream, None, &wanted).is_err() {
            wanted.DeleteItem(&MF_MT_FRAME_SIZE)?;
            reader.SetCurrentMediaType(stream, None, &wanted)?;
        }
        Ok(reader)
    }

    unsafe fn play(&self, reader: IMFSourceReader) -> windows::core::Result<()> {
        let stream = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
        let step = self.interval().as_nanos() as i64 / 100;
        let mut clock = Instant::now();
        let mut next = 0i64;
        let mut decoded = 0u32;
        while !self.quitting() {
            if self.paused() {
                self.wait_while_paused();
                clock = Instant::now() - Duration::from_secs(3600);
            }
            let (mut flags, mut timestamp, mut sample) = (0u32, 0i64, None);
            reader.ReadSample(
                stream, 0, None, Some(&mut flags), Some(&mut timestamp), Some(&mut sample),
            )?;
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                if decoded <= 1 {
                    break;
                }
                reader.SetCurrentPosition(&GUID::zeroed(), &PROPVARIANT::from(0i64))?;
                clock = Instant::now();
                next = 0;
                continue;
            }
            let Some(sample) = sample else { continue };
            decoded += 1;

            let due = Duration::from_nanos(timestamp.max(0) as u64 * 100);
            let elapsed = clock.elapsed();
            if due > elapsed {
                thread::sleep((due - elapsed).min(Duration::from_millis(500)));
            } else if elapsed - due > Duration::from_millis(500) {
                clock = Instant::now() - due;
            }
            if timestamp + step / 4 < next {
                continue;
            }
            next = (next + step).max(timestamp + step * 3 / 4);

            let format = reader.GetCurrentMediaType(stream)?;
            let size = format.GetUINT64(&MF_MT_FRAME_SIZE)?;
            let (w, h) = ((size >> 32) as usize, size as u32 as usize);
            let buffer = sample.ConvertToContiguousBuffer()?;
            if let Ok(planar) = buffer.cast::<IMF2DBuffer>() {
                let (mut row, mut pitch) = (std::ptr::null_mut(), 0i32);
                planar.Lock2D(&mut row, &mut pitch)?;
                let frame = from_bgrx(row, pitch as isize, w, h, self.style);
                planar.Unlock2D()?;
                self.publish(frame);
            } else {
                let stride = format
                    .GetUINT32(&MF_MT_DEFAULT_STRIDE)
                    .map_or(w as isize * 4, |s| s as i32 as isize);
                let (mut data, mut length) = (std::ptr::null_mut(), 0u32);
                buffer.Lock(&mut data, None, Some(&mut length))?;
                let fits = stride.unsigned_abs() >= w * 4
                    && stride.unsigned_abs() * h <= length as usize;
                let frame = fits.then(|| {
                    let first = if stride < 0 { (h as isize - 1) * -stride } else { 0 };
                    from_bgrx(data.offset(first), stride, w, h, self.style)
                });
                buffer.Unlock()?;
                if let Some(frame) = frame {
                    self.publish(frame);
                }
            }
        }
        Ok(())
    }
}

unsafe fn device_manager() -> windows::core::Result<IMFDXGIDeviceManager> {
    let mut device = None;
    D3D11CreateDevice(
        None::<&IDXGIAdapter>,
        D3D_DRIVER_TYPE_HARDWARE,
        HMODULE::default(),
        D3D11_CREATE_DEVICE_VIDEO_SUPPORT | D3D11_CREATE_DEVICE_BGRA_SUPPORT,
        None,
        D3D11_SDK_VERSION,
        Some(&mut device),
        None,
        None,
    )?;
    let device: ID3D11Device = device.ok_or_else(windows::core::Error::from_win32)?;
    let _ = device.cast::<ID3D11Multithread>()?.SetMultithreadProtected(TRUE);
    let (mut token, mut manager) = (0, None);
    MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
    let manager = manager.ok_or_else(windows::core::Error::from_win32)?;
    manager.ResetDevice(&device, token)?;
    Ok(manager)
}

unsafe fn from_bgrx(first: *const u8, pitch: isize, w: usize, h: usize, style: Style) -> ColorImage {
    compose(w, h, style, |x, y| {
        let p = first.offset(y as isize * pitch + x as isize * 4);
        [*p.add(2), *p.add(1), *p, 255]
    })
}

fn compose(sw: usize, sh: usize, style: Style, read: impl Fn(usize, usize) -> [u8; 4]) -> ColorImage {
    let [w, h] = style.size;
    let scale = (w as f32 / sw as f32).max(h as f32 / sh as f32);
    let ox = (sw as f32 - w as f32 / scale) / 2.0;
    let oy = (sh as f32 - h as f32 / scale) / 2.0;
    let offsets: &[(f32, f32)] = if style.blur || scale > 0.7 {
        &[(0.5, 0.5)]
    } else {
        &[(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)]
    };
    let mut out = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let mut sum = [0u32; 4];
            for (dx, dy) in offsets {
                let sx = ((ox + (x as f32 + dx) / scale) as usize).min(sw - 1);
                let sy = ((oy + (y as f32 + dy) / scale) as usize).min(sh - 1);
                for (total, value) in sum.iter_mut().zip(read(sx, sy)) {
                    *total += value as u32;
                }
            }
            let mut p = sum.map(|v| (v / offsets.len() as u32) as u8);
            if style.grayscale {
                let l = ((p[0] as u32 * 54 + p[1] as u32 * 183 + p[2] as u32 * 19) / 256) as u8;
                p = [l, l, l, p[3]];
            }
            out[(y * w + x) * 4..][..4].copy_from_slice(&p);
        }
    }
    if style.blur {
        let mut tmp = vec![0u8; out.len()];
        for _ in 0..3 {
            box_pass(&out, &mut tmp, w, h, 4, w * 4, 2);
            box_pass(&tmp, &mut out, h, w, w * 4, 4, 2);
        }
    }
    ColorImage::from_rgba_unmultiplied([w, h], &out)
}

fn box_pass(src: &[u8], dst: &mut [u8], len: usize, lines: usize, step: usize, line_step: usize, r: usize) {
    let window = (2 * r + 1) as u32;
    for line in 0..lines {
        let base = line * line_step;
        for c in 0..4 {
            let at = |i: isize| src[base + i.clamp(0, len as isize - 1) as usize * step + c] as u32;
            let mut sum: u32 = (-(r as isize)..=r as isize).map(at).sum();
            for i in 0..len {
                dst[base + i * step + c] = (sum / window) as u8;
                sum = sum + at(i as isize + r as isize + 1) - at(i as isize - r as isize);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn composes_cover_grayscale_blur() {
        let style = Style { size: [40, 40], grayscale: true, blur: true, fps: 24 };
        let out = compose(100, 50, style, |_, _| [200, 0, 0, 255]);
        assert_eq!(out.size, [40, 40]);
        let first = out.pixels[0];
        assert!(first.r() == first.g() && first.g() == first.b() && first.r() > 0);
        assert!(out.pixels.iter().all(|p| *p == first));
    }

    fn cpu_time() -> Duration {
        use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
        let mut t = [Default::default(); 4];
        let [created, exited, kernel, user] = &mut t;
        unsafe { GetProcessTimes(GetCurrentProcess(), created, exited, kernel, user).unwrap() };
        let ticks = |f: &windows::Win32::Foundation::FILETIME| {
            ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64
        };
        Duration::from_nanos((ticks(kernel) + ticks(user)) * 100)
    }

    #[test]
    #[ignore]
    fn decodes_a_real_video_cheaply() {
        let path = std::env::var("TRTMENU_VIDEO").expect("TRTMENU_VIDEO");
        for blur in [true, false] {
            let size = if blur { [240, 166] } else { [720, 500] };
            let style = Style { size, grayscale: false, blur, fps: 24 };
            let background = Background::start(path.clone(), style, egui::Context::default());
            background.set_playing(true);
            thread::sleep(Duration::from_secs(2));
            let (before, frames) = (cpu_time(), background.shared.published.load(Ordering::Relaxed));
            thread::sleep(Duration::from_secs(4));
            let used = (cpu_time() - before).as_secs_f32() / 4.0 * 100.0;
            let shown = (background.shared.published.load(Ordering::Relaxed) - frames) / 4;
            println!("flou={blur} cpu={used:.1}% d'un coeur images/s={shown}");
            assert_eq!(background.error(), None);
            assert!(background.shared.published.load(Ordering::Relaxed) > 0);
        }
    }
}
