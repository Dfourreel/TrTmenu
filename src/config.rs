use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Theme {
    Noir,
    Blanc,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pin {
    pub name: String,
    pub target: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomTab {
    pub name: String,
    pub pins: Vec<Pin>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Slot {
    Desktop,
    Apps,
    Custom(usize),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Source {
    pub id: String,
    pub volume: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub launch_at_startup: bool,
    pub auto_hide: bool,
    pub show_media: bool,
    pub theme: Theme,
    pub accent: Option<[u8; 3]>,
    pub media_path: Option<String>,
    pub blur: bool,
    pub grayscale: bool,
    pub opacity: f32,
    pub veil: f32,
    pub radius: f32,
    pub menu_width: f32,
    pub menu_height: f32,
    pub tile_size: f32,
    pub pill_width: f32,
    pub position: f32,
    pub title: String,
    pub show_title: bool,
    pub show_clock: bool,
    pub animation_speed: f32,
    pub hover_delay: f32,
    pub hide_delay: f32,
    pub video_in_pill: bool,
    pub video_fps: u32,
    pub max_fps: f32,
    pub tabs: Vec<CustomTab>,
    pub order: Vec<Slot>,
    pub sources: Vec<Source>,
    pub audio_sink: Option<String>,
    #[serde(skip_serializing)]
    pub audio_source: Option<String>,
    pub hotkey_mods: u32,
    pub hotkey_vk: u32,
    pub menu_mods: u32,
    pub menu_vk: u32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            launch_at_startup: true,
            auto_hide: false,
            show_media: true,
            theme: Theme::Noir,
            accent: None,
            media_path: None,
            blur: true,
            grayscale: false,
            opacity: 0.82,
            veil: 0.42,
            radius: 26.0,
            menu_width: 720.0,
            menu_height: 500.0,
            tile_size: 96.0,
            pill_width: 250.0,
            position: 0.5,
            title: "trtmenu".into(),
            show_title: true,
            show_clock: true,
            animation_speed: 1.0,
            hover_delay: 0.12,
            hide_delay: 2.0,
            video_in_pill: false,
            video_fps: 24,
            max_fps: 75.0,
            tabs: vec![CustomTab { name: "Perso".into(), pins: Vec::new() }],
            order: vec![Slot::Desktop, Slot::Apps, Slot::Custom(0)],
            sources: Vec::new(),
            audio_sink: None,
            audio_source: None,
            hotkey_mods: crate::hotkey::MOD_CTRL | crate::hotkey::MOD_ALT_KEY,
            hotkey_vk: b'S' as u32,
            menu_mods: 0,
            menu_vk: 0,
        }
    }
}

impl Config {
    pub fn load() -> Self {
        let Ok(text) = std::fs::read_to_string(path()) else {
            return Self::default();
        };
        Self::parse(&text).unwrap_or_else(|| {
            let _ = std::fs::rename(path(), path().with_extension("json.bak"));
            Self::default()
        })
    }

    fn parse(text: &str) -> Option<Self> {
        let mut cfg: Self = serde_json::from_str(text).ok()?;
        if let Some(id) = cfg.audio_source.take() {
            if cfg.sources.is_empty() {
                cfg.sources.push(Source { id, volume: 1.0 });
            }
        }
        cfg.sanitize();
        Some(cfg)
    }

    pub fn sanitize(&mut self) {
        self.opacity = self.opacity.clamp(0.25, 1.0);
        self.veil = self.veil.clamp(0.0, 0.9);
        self.radius = self.radius.clamp(0.0, 44.0);
        self.menu_width = self.menu_width.clamp(580.0, 1200.0);
        self.menu_height = self.menu_height.clamp(380.0, 860.0);
        self.tile_size = self.tile_size.clamp(76.0, 140.0);
        self.pill_width = self.pill_width.clamp(170.0, 460.0);
        self.position = self.position.clamp(0.0, 1.0);
        self.animation_speed = self.animation_speed.clamp(0.4, 2.5);
        self.hover_delay = self.hover_delay.clamp(0.0, 1.0);
        self.hide_delay = self.hide_delay.clamp(0.3, 15.0);
        self.video_fps = self.video_fps.clamp(10, 60);
        self.max_fps = self.max_fps.clamp(30.0, 240.0);
        self.normalize_order();
    }

    fn normalize_order(&mut self) {
        let mut wanted = vec![Slot::Desktop, Slot::Apps];
        wanted.extend((0..self.tabs.len()).map(Slot::Custom));
        let mut order = Vec::new();
        for slot in self.order.iter().chain(&wanted) {
            if wanted.contains(slot) && !order.contains(slot) {
                order.push(*slot);
            }
        }
        self.order = order;
    }

    pub fn add_tab(&mut self, name: String) -> usize {
        self.tabs.push(CustomTab { name, pins: Vec::new() });
        self.normalize_order();
        self.tabs.len() - 1
    }

    pub fn remove_tab(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        self.tabs.remove(index);
        self.order.retain(|s| *s != Slot::Custom(index));
        for slot in &mut self.order {
            if let Slot::Custom(i) = slot {
                if *i > index {
                    *i -= 1;
                }
            }
        }
        self.normalize_order();
    }

    pub fn move_slot(&mut self, slot: Slot, to: usize) {
        let Some(from) = self.order.iter().position(|s| *s == slot) else { return };
        let moved = self.order.remove(from);
        self.order.insert(to.min(self.order.len()), moved);
    }

    pub fn pin(&mut self, tab: usize, pin: Pin) -> bool {
        let Some(tab) = self.tabs.get_mut(tab) else { return false };
        if tab.pins.iter().any(|p| p.target.eq_ignore_ascii_case(&pin.target)) {
            return false;
        }
        tab.pins.push(pin);
        true
    }

    pub fn save(&self) -> std::io::Result<()> {
        let temporary = path().with_extension("json.tmp");
        std::fs::write(&temporary, serde_json::to_string_pretty(self)?)?;
        std::fs::rename(temporary, path())
    }
}

fn path() -> PathBuf {
    dirs::home_dir().unwrap_or_default().join(".trtmenu.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_old_settings() {
        let old = r#"{"theme":"Blanc","audio_source":"abc","hotkey_mods":0,"hotkey_vk":113,"media_path":"x.mov"}"#;
        let cfg = Config::parse(old).unwrap();
        assert_eq!(cfg.sources, vec![Source { id: "abc".into(), volume: 1.0 }]);
        assert_eq!((cfg.hotkey_mods, cfg.hotkey_vk), (0, 113));
        assert_eq!(cfg.theme, Theme::Blanc);
        assert_eq!(cfg.media_path.as_deref(), Some("x.mov"));
        assert!(!serde_json::to_string(&cfg).unwrap().contains("audio_source"));
    }

    #[test]
    fn reorders_tabs_and_keeps_them_consistent() {
        use Slot::{Apps, Custom, Desktop};
        let mut cfg = Config::parse(r#"{"tabs":[{"name":"A"},{"name":"B"}]}"#).unwrap();
        assert_eq!(cfg.order, vec![Desktop, Apps, Custom(0), Custom(1)]);
        cfg.move_slot(Custom(1), 0);
        assert_eq!(cfg.order, vec![Custom(1), Desktop, Apps, Custom(0)]);
        cfg.remove_tab(0);
        assert_eq!(cfg.order, vec![Custom(0), Desktop, Apps]);
        assert_eq!(cfg.tabs[0].name, "B");
        cfg.add_tab("C".into());
        cfg.move_slot(Apps, 99);
        let saved = serde_json::to_string(&cfg).unwrap();
        assert_eq!(Config::parse(&saved).unwrap().order, vec![Custom(0), Desktop, Custom(1), Apps]);
    }

    #[test]
    fn pins_once() {
        let mut cfg = Config::default();
        let pin = Pin { name: "A".into(), target: "C:\\a.exe".into() };
        assert!(cfg.pin(0, pin.clone()));
        assert!(!cfg.pin(0, pin.clone()));
        assert!(!cfg.pin(9, pin));
    }
}
