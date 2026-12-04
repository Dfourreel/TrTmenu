use eframe::egui::{self, ColorImage};
use image::{imageops::FilterType, RgbaImage};
use std::{
    sync::{mpsc, Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
use windows::{
    core::Result,
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    },
    Storage::Streams::{DataReader, IRandomAccessStreamReference},
    Win32::System::{
        Com::{CoInitializeEx, COINIT_MULTITHREADED},
        SystemInformation::GetSystemTimeAsFileTime,
    },
};

const ART_SIZE: u32 = 112;
const TICKS: f64 = 10_000_000.0;

#[derive(Clone)]
pub struct Track {
    pub app: String,
    pub title: String,
    pub artist: String,
    pub playing: bool,
    pub duration: f64,
    pub art: Option<Arc<ColorImage>>,
    art_version: u64,
    position: f64,
    read_at: Instant,
}

impl Track {
    pub fn position_now(&self) -> f64 {
        let drift = if self.playing { self.read_at.elapsed().as_secs_f64() } else { 0.0 };
        (self.position + drift).clamp(0.0, self.duration.max(0.0))
    }

    fn differs(&self, other: &Track) -> bool {
        self.app != other.app
            || self.title != other.title
            || self.artist != other.artist
            || self.playing != other.playing
            || self.art_version != other.art_version
            || (self.duration - other.duration).abs() > 0.5
            || (self.position_now() - other.position_now()).abs() > 1.5
    }
}

#[derive(Clone, Copy)]
pub enum Command {
    Toggle,
    Next,
    Previous,
    Seek(f64),
}

pub struct Media {
    shared: Arc<Mutex<Option<Track>>>,
    commands: mpsc::Sender<Command>,
    texture: Option<(u64, egui::TextureHandle)>,
}

impl Media {
    pub fn spawn(ctx: egui::Context) -> Self {
        let shared = Arc::new(Mutex::new(None));
        let (commands, received) = mpsc::channel();
        let output = shared.clone();
        thread::spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            let _ = watch(&output, &received, &ctx);
        });
        Self { shared, commands, texture: None }
    }

    pub fn track(&self) -> Option<Track> {
        self.shared.lock().unwrap().clone()
    }

    pub fn send(&self, command: Command) {
        let _ = self.commands.send(command);
    }

    pub fn art(&mut self, ctx: &egui::Context, track: &Track) -> Option<egui::TextureId> {
        let art = track.art.as_ref()?;
        if self.texture.as_ref().map(|t| t.0) != Some(track.art_version) {
            let handle = ctx.load_texture("pochette", (**art).clone(), egui::TextureOptions::LINEAR);
            self.texture = Some((track.art_version, handle));
        }
        self.texture.as_ref().map(|t| t.1.id())
    }
}

fn watch(
    output: &Mutex<Option<Track>>,
    commands: &mpsc::Receiver<Command>,
    ctx: &egui::Context,
) -> Result<()> {
    let manager = Manager::RequestAsync()?.get()?;
    let mut version = 0u64;
    let mut art_tries = 0u32;
    loop {
        match commands.recv_timeout(Duration::from_millis(900)) {
            Ok(command) => {
                if let Some(session) = pick(&manager) {
                    let _ = run(&session, command);
                    thread::sleep(Duration::from_millis(220));
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
        }
        let previous = output.lock().unwrap().clone();
        let mut next = pick(&manager).and_then(|s| read(&s).ok().map(|t| (s, t)));
        if let Some((session, track)) = &mut next {
            let same = previous.as_ref().filter(|p| {
                p.app == track.app && p.title == track.title && p.artist == track.artist
            });
            match same {
                Some(p) if p.art.is_some() && art_tries == 0 => {
                    track.art = p.art.clone();
                    track.art_version = p.art_version;
                }
                _ => {
                    if same.is_none() {
                        art_tries = 3;
                    }
                    let fresh = artwork(session, &track.app).ok().map(Arc::new);
                    let kept = same.and_then(|p| p.art.clone());
                    let changed = match (&fresh, &kept) {
                        (Some(a), Some(b)) => a.pixels != b.pixels,
                        (a, b) => a.is_some() != b.is_some(),
                    };
                    if changed || same.is_none() {
                        version += 1;
                    }
                    track.art_version = version;
                    track.art = fresh.or(kept);
                    art_tries = art_tries.saturating_sub(1);
                }
            }
        }
        let next = next.map(|(_, t)| t);
        let changed = match (&previous, &next) {
            (Some(a), Some(b)) => a.differs(b),
            (a, b) => a.is_some() != b.is_some(),
        };
        *output.lock().unwrap() = next;
        if changed {
            ctx.request_repaint_after(Duration::from_millis(1));
        }
    }
}

fn playing(session: &Session) -> bool {
    session
        .GetPlaybackInfo()
        .and_then(|i| i.PlaybackStatus())
        .is_ok_and(|s| s == Status::Playing)
}

fn app_id(session: &Session) -> String {
    session.SourceAppUserModelId().map(|s| s.to_string()).unwrap_or_default()
}

fn pick(manager: &Manager) -> Option<Session> {
    let sessions: Vec<Session> = manager.GetSessions().ok()?.into_iter().collect();
    let spotify = |s: &Session| app_id(s).to_lowercase().contains("spotify");
    sessions
        .iter()
        .find(|s| spotify(s) && playing(s))
        .or_else(|| sessions.iter().find(|s| playing(s)))
        .or_else(|| sessions.iter().find(|s| spotify(s)))
        .cloned()
        .or_else(|| manager.GetCurrentSession().ok())
}

fn app_name(id: &str) -> String {
    let lower = id.to_lowercase();
    let known = [
        ("spotify", "Spotify"),
        ("floorp", "Floorp"),
        ("firefox", "Firefox"),
        ("308046b0af4a39cb", "Firefox"),
        ("chrome", "Chrome"),
        ("msedge", "Edge"),
        ("vlc", "VLC"),
        ("zunemusic", "Lecteur multimédia"),
    ];
    match known.iter().find(|(key, _)| lower.contains(key)) {
        Some((_, name)) => (*name).into(),
        None => id.split(['!', '\\']).next_back().unwrap_or(id).trim_end_matches(".exe").into(),
    }
}

fn read(session: &Session) -> Result<Track> {
    let properties = session.TryGetMediaPropertiesAsync()?.get()?;
    let timeline = session.GetTimelineProperties()?;
    let start = timeline.StartTime()?.Duration;
    let duration = (timeline.EndTime()?.Duration - start).max(0) as f64 / TICKS;
    let mut position = (timeline.Position()?.Duration - start).max(0) as f64 / TICKS;
    let playing = playing(session);
    let updated = timeline.LastUpdatedTime()?.UniversalTime;
    if playing && updated > 0 {
        let t = unsafe { GetSystemTimeAsFileTime() };
        let now = ((t.dwHighDateTime as i64) << 32) | t.dwLowDateTime as i64;
        position += (now - updated).max(0) as f64 / TICKS;
    }
    Ok(Track {
        app: app_name(&app_id(session)),
        title: properties.Title()?.to_string(),
        artist: properties.Artist()?.to_string(),
        playing,
        duration,
        art: None,
        art_version: 0,
        position,
        read_at: Instant::now(),
    })
}

fn run(session: &Session, command: Command) -> Result<()> {
    match command {
        Command::Toggle => session.TryTogglePlayPauseAsync()?.get()?,
        Command::Next => session.TrySkipNextAsync()?.get()?,
        Command::Previous => session.TrySkipPreviousAsync()?.get()?,
        Command::Seek(seconds) => {
            let start = session.GetTimelineProperties()?.StartTime()?.Duration;
            session.TryChangePlaybackPositionAsync(start + (seconds * TICKS) as i64)?.get()?
        }
    };
    Ok(())
}

fn artwork(session: &Session, app: &str) -> Result<ColorImage> {
    let thumbnail: IRandomAccessStreamReference =
        session.TryGetMediaPropertiesAsync()?.get()?.Thumbnail()?;
    let stream = thumbnail.OpenReadAsync()?.get()?;
    let size = stream.Size()?.min(8_000_000) as u32;
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    reader.LoadAsync(size)?.get()?;
    let mut bytes = vec![0u8; size as usize];
    reader.ReadBytes(&mut bytes)?;
    let decoded = image::load_from_memory(&bytes)
        .map_err(|_| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?;
    Ok(cover(decoded.to_rgba8(), app == "Spotify"))
}

fn cover(mut art: RgbaImage, spotify: bool) -> ColorImage {
    if spotify && art.dimensions() == (300, 300) && art.get_pixel(8, 100)[3] < 8 {
        art = image::imageops::crop_imm(&art, 33, 0, 234, 234).to_image();
    }
    let side = art.width().min(art.height()).max(1);
    let (x, y) = ((art.width() - side) / 2, (art.height() - side) / 2);
    let square = image::imageops::crop_imm(&art, x, y, side, side).to_image();
    let mut small = image::imageops::resize(&square, ART_SIZE, ART_SIZE, FilterType::Triangle);
    crate::icons::round_corners(&mut small, 0.2);
    ColorImage::from_rgba_unmultiplied([ART_SIZE as usize; 2], small.as_raw())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_players_and_squares_covers() {
        assert_eq!(app_name("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"), "Spotify");
        assert_eq!(app_name("C:\\x\\foobar.exe"), "foobar");
        let wide = RgbaImage::from_pixel(200, 100, image::Rgba([9, 9, 9, 255]));
        let out = cover(wide, false);
        assert_eq!(out.size, [ART_SIZE as usize; 2]);
        assert_eq!(out.pixels[0].a(), 0);
        assert_eq!(out.pixels[(ART_SIZE * ART_SIZE / 2 + ART_SIZE / 2) as usize].a(), 255);
    }

    #[test]
    #[ignore]
    fn reads_the_current_media_session() {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap() };
        let manager = Manager::RequestAsync().unwrap().get().unwrap();
        match pick(&manager) {
            None => println!("aucune lecture en cours"),
            Some(session) => {
                let track = read(&session).unwrap();
                let art = artwork(&session, &track.app);
                println!(
                    "lecteur={} lecture={} duree={:.0}s titre_present={} pochette={}",
                    track.app, track.playing, track.duration, !track.title.is_empty(), art.is_ok()
                );
            }
        }
    }
}
