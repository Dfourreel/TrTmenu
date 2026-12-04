use crate::config::Source;
use std::{
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        Arc,
    },
    thread::{self, JoinHandle},
    time::Duration,
};
use windows::{
    core::{Result, GUID, HSTRING, PWSTR},
    Win32::{
        Devices::FunctionDiscovery::{PKEY_DeviceInterface_FriendlyName, PKEY_Device_FriendlyName},
        Media::Audio::*,
        System::Com::*,
        UI::Shell::PropertiesSystem::PROPERTYKEY,
    },
};

#[derive(Clone, Debug)]
pub struct AudioDevice {
    pub id: String,
    pub name: String,
    pub adapter: String,
    pub input: bool,
}

#[derive(Debug, PartialEq)]
struct Route {
    id: String,
    input: bool,
    volume: f32,
}

#[derive(Default)]
struct Meter {
    stop: AtomicBool,
    volume: AtomicU32,
    level: AtomicU32,
}

impl Meter {
    fn set(slot: &AtomicU32, value: f32) {
        slot.store(value.to_bits(), Ordering::Relaxed);
    }

    fn get(slot: &AtomicU32) -> f32 {
        f32::from_bits(slot.load(Ordering::Relaxed))
    }
}

struct Channel {
    id: String,
    meter: Arc<Meter>,
    handle: JoinHandle<Result<()>>,
}

#[derive(Default)]
pub struct AudioRouter {
    pub devices: Vec<AudioDevice>,
    pub error: Option<String>,
    default_id: Option<String>,
    channels: Vec<Channel>,
}

impl AudioRouter {
    pub fn new() -> Self {
        let mut router = Self::default();
        router.refresh();
        router
    }

    pub fn refresh(&mut self) {
        match unsafe { enumerate() } {
            Ok((devices, default_id)) => {
                self.devices = devices;
                self.default_id = default_id;
            }
            Err(e) => self.error = Some(format!("Liste des périphériques : {}", e.message())),
        }
    }

    pub fn active(&self) -> bool {
        !self.channels.is_empty()
    }

    pub fn start(&mut self, sources: &[Source], sink: Option<&str>) {
        self.stop();
        self.refresh();
        match plan(sources, &self.devices, sink, self.default_id.as_deref()) {
            Err(message) => self.error = Some(message),
            Ok((routes, sink, warning)) => {
                self.error = warning;
                self.channels = routes.into_iter().map(|route| spawn(route, sink.clone())).collect();
            }
        }
    }

    pub fn stop(&mut self) {
        for channel in &self.channels {
            channel.meter.stop.store(true, Ordering::Relaxed);
        }
        for channel in self.channels.drain(..) {
            let _ = channel.handle.join();
        }
    }

    pub fn set_volume(&self, id: &str, volume: f32) {
        for c in self.channels.iter().filter(|c| c.id == id) {
            Meter::set(&c.meter.volume, volume);
        }
    }

    pub fn level(&self, id: &str) -> f32 {
        self.channels
            .iter()
            .find(|c| c.id == id)
            .map_or(0.0, |c| Meter::get(&c.meter.level))
    }

    pub fn peak(&self) -> f32 {
        self.channels.iter().map(|c| Meter::get(&c.meter.level)).fold(0.0, f32::max)
    }

    pub fn poll(&mut self) {
        let mut index = 0;
        while index < self.channels.len() {
            if !self.channels[index].handle.is_finished() {
                index += 1;
                continue;
            }
            let channel = self.channels.remove(index);
            let name = self
                .devices
                .iter()
                .find(|d| d.id == channel.id)
                .map_or("Source", |d| d.name.as_str())
                .to_owned();
            if let Ok(Err(e)) = channel.handle.join() {
                self.error = Some(format!("{name} interrompu : {}", e.message()));
            }
        }
    }
}

impl Drop for AudioRouter {
    fn drop(&mut self) {
        self.stop();
    }
}

fn is_virtual(adapter: &str) -> bool {
    let a = adapter.to_lowercase();
    ["virtual", "cable", "voicemeeter"].iter().any(|k| a.contains(k))
}

fn plan(
    sources: &[Source],
    devices: &[AudioDevice],
    sink: Option<&str>,
    default_id: Option<&str>,
) -> std::result::Result<(Vec<Route>, String, Option<String>), String> {
    if sources.is_empty() {
        return Err("Coche au moins un micro ou une sortie à écouter.".into());
    }
    let sink = sink.or(default_id).ok_or("Aucune sortie audio disponible.")?;
    let target = devices.iter().find(|d| d.id == sink);
    let mut routes = Vec::new();
    let mut refused = Vec::new();
    for source in sources {
        let Some(device) = devices.iter().find(|d| d.id == source.id) else { continue };
        let same_cable = device.input
            && is_virtual(&device.adapter)
            && target.is_some_and(|t| t.adapter == device.adapter);
        if device.id == sink || same_cable {
            refused.push(device.name.clone());
        } else {
            routes.push(Route { id: device.id.clone(), input: device.input, volume: source.volume });
        }
    }
    let warning = (!refused.is_empty())
        .then(|| format!("Ignoré pour éviter une boucle d'écho : {}", refused.join(", ")));
    if routes.is_empty() {
        return Err(warning.unwrap_or_else(|| "Les sources choisies sont débranchées.".into()));
    }
    Ok((routes, sink.to_owned(), warning))
}

fn spawn(route: Route, sink: String) -> Channel {
    let meter = Arc::new(Meter::default());
    Meter::set(&meter.volume, route.volume);
    let shared = meter.clone();
    let id = route.id.clone();
    let handle = thread::spawn(move || unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let result = stream(&route, &sink, &shared);
        CoUninitialize();
        result
    });
    Channel { id, meter, handle }
}

unsafe fn take_string(p: PWSTR) -> String {
    let s = p.to_string().unwrap_or_default();
    CoTaskMemFree(Some(p.0 as *const _));
    s
}

unsafe fn property(device: &IMMDevice, key: &PROPERTYKEY) -> String {
    device
        .OpenPropertyStore(STGM_READ)
        .and_then(|store| store.GetValue(key))
        .map(|value| value.to_string())
        .unwrap_or_default()
}

unsafe fn enumerate() -> Result<(Vec<AudioDevice>, Option<String>)> {
    let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let default_id = match enumerator.GetDefaultAudioEndpoint(eRender, eConsole) {
        Ok(d) => Some(take_string(d.GetId()?)),
        Err(_) => None,
    };
    let mut devices = Vec::new();
    for (flow, input) in [(eCapture, true), (eRender, false)] {
        let list = enumerator.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
        for i in 0..list.GetCount()? {
            let device = list.Item(i)?;
            let id = take_string(device.GetId()?);
            let mut name = property(&device, &PKEY_Device_FriendlyName);
            if name.is_empty() {
                name = format!("Périphérique {}", i + 1);
            }
            let adapter = property(&device, &PKEY_DeviceInterface_FriendlyName);
            devices.push(AudioDevice { id, name, adapter, input });
        }
    }
    Ok((devices, default_id))
}

unsafe fn stream(route: &Route, sink: &str, meter: &Meter) -> Result<()> {
    const BUFFER: i64 = 2_000_000;
    const FLOAT: u16 = 3;
    const CONVERT: u32 = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;

    let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let source = enumerator.GetDevice(&HSTRING::from(route.id.as_str()))?;
    let sink = enumerator.GetDevice(&HSTRING::from(sink))?;
    let input: IAudioClient = source.Activate(CLSCTX_ALL, None)?;
    let mix = input.GetMixFormat()?;
    let rate = { (*mix).nSamplesPerSec };
    CoTaskMemFree(Some(mix as *const _));
    let format = WAVEFORMATEX {
        wFormatTag: FLOAT,
        nChannels: 2,
        nSamplesPerSec: rate,
        nAvgBytesPerSec: rate * 8,
        nBlockAlign: 8,
        wBitsPerSample: 32,
        cbSize: 0,
    };
    let loopback = if route.input { 0 } else { AUDCLNT_STREAMFLAGS_LOOPBACK };
    let session: Option<*const GUID> = None;
    input.Initialize(AUDCLNT_SHAREMODE_SHARED, CONVERT | loopback, BUFFER, 0, &format, session)?;
    let capture: IAudioCaptureClient = input.GetService()?;
    let output: IAudioClient = sink.Activate(CLSCTX_ALL, None)?;
    output.Initialize(AUDCLNT_SHAREMODE_SHARED, CONVERT, BUFFER, 0, &format, session)?;
    let render: IAudioRenderClient = output.GetService()?;
    let capacity = output.GetBufferSize()?;
    let max_queued = rate * 70 / 1000;
    let silent_flag = AUDCLNT_BUFFERFLAGS_SILENT.0 as u32;

    input.Start()?;
    output.Start()?;
    let mut level = 0.0f32;
    while !meter.stop.load(Ordering::Relaxed) {
        let mut peak = 0.0f32;
        while capture.GetNextPacketSize()? > 0 {
            let mut data = std::ptr::null_mut();
            let (mut frames, mut flags) = (0u32, 0u32);
            capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
            let queued = output.GetCurrentPadding()?;
            if frames > 0 && queued < max_queued && frames <= capacity - queued {
                let target = render.GetBuffer(frames)?;
                let silent = flags & silent_flag != 0;
                if !silent {
                    let volume = Meter::get(&meter.volume);
                    let samples = frames as usize * 2;
                    let from = std::slice::from_raw_parts(data as *const f32, samples);
                    let to = std::slice::from_raw_parts_mut(target as *mut f32, samples);
                    for (out, sample) in to.iter_mut().zip(from) {
                        *out = (sample * volume).clamp(-1.0, 1.0);
                        peak = peak.max(sample.abs());
                    }
                }
                render.ReleaseBuffer(frames, if silent { silent_flag } else { 0 })?;
            }
            capture.ReleaseBuffer(frames)?;
        }
        level = peak.max(level * 0.93);
        Meter::set(&meter.level, level);
        thread::sleep(Duration::from_millis(4));
    }
    input.Stop()?;
    output.Stop()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(id: &str, adapter: &str, input: bool) -> AudioDevice {
        AudioDevice { id: id.into(), name: id.into(), adapter: adapter.into(), input }
    }

    fn source(id: &str) -> Source {
        Source { id: id.into(), volume: 1.0 }
    }

    #[test]
    fn plans_routes_without_loops() {
        let devices = [
            device("speakers", "Interface", false),
            device("mic", "Interface", true),
            device("cable_in", "VB-Audio Virtual Cable", false),
            device("cable_out", "VB-Audio Virtual Cable", true),
        ];
        assert!(plan(&[], &devices, None, Some("speakers")).is_err());
        assert!(plan(&[source("speakers")], &devices, None, Some("speakers")).is_err());
        assert!(plan(&[source("cable_out")], &devices, Some("cable_in"), None).is_err());
        let (routes, sink, warning) =
            plan(&[source("mic"), source("speakers")], &devices, None, Some("speakers")).unwrap();
        assert_eq!(sink, "speakers");
        assert_eq!(routes.len(), 1);
        assert!(routes[0].input && warning.is_some());
    }

    #[test]
    #[ignore]
    fn streams_microphone_and_loopback_silently() {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap() };
        let mut router = AudioRouter::new();
        for d in &router.devices {
            println!("{} : {}", if d.input { "entrée" } else { "sortie" }, d.name);
        }
        let default = router.default_id.clone().expect("sortie par défaut");
        let mut chosen = Vec::new();
        for input in [true, false] {
            let found = router.devices.iter().find(|d| {
                d.input == input && d.id != default && !is_virtual(&d.adapter)
            });
            chosen.extend(found.map(|d| Source { id: d.id.clone(), volume: 0.0 }));
        }
        assert_eq!(chosen.len(), 2);
        router.start(&chosen, None);
        thread::sleep(Duration::from_millis(900));
        router.poll();
        assert_eq!(router.channels.len(), 2, "{:?}", router.error);
        router.stop();
    }
}
