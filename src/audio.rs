use crate::bus::*;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::Endpoints::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::core::Result;

pub enum Cmd { Vol(f32), Mute, Mic, Meter(bool) }

struct Dev { id: String, name: String, v: IAudioEndpointVolume, m: IAudioMeterInformation }
fn open(e: &IMMDeviceEnumerator, flow: EDataFlow) -> Result<Dev> {
    unsafe {
        let d = e.GetDefaultAudioEndpoint(flow, eMultimedia)?;
        let p = d.GetId()?; let id = p.to_string().unwrap_or_default(); CoTaskMemFree(Some(p.0 as *const _));
        let name = d.OpenPropertyStore(STGM_READ).and_then(|s| s.GetValue(&PKEY_Device_FriendlyName)).map(|v| v.to_string()).unwrap_or_default();
        Ok(Dev { id, name, v: d.Activate(CLSCTX_ALL, None)?, m: d.Activate(CLSCTX_ALL, None)? })
    }
}
pub fn start(bus: Bus) -> Sender<Cmd> {
    let (tx, rx) = channel();
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let Ok(en) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) else { return };
        let mut out = open(&en, eRender).ok();
        let mut mic = open(&en, eCapture).ok();
        let mut last = Audio { vol: -1., ..Default::default() };
        let (mut meter, mut chk, mut own) = (false, Instant::now(), Instant::now() - Duration::from_secs(9));
        let mut first = true;
        loop {
            let cmd = match rx.recv_timeout(Duration::from_millis(if meter { 33 } else { 90 })) { Ok(c) => Some(c), Err(RecvTimeoutError::Timeout) => None, Err(_) => return };
            if let Some(c) = cmd {
                match c {
                    Cmd::Vol(v) => if let Some(o) = &out { own = Instant::now(); let _ = o.v.SetMasterVolumeLevelScalar(v.clamp(0., 1.), std::ptr::null()); if v > 0. && last.mute { let _ = o.v.SetMute(false, std::ptr::null()); } },
                    Cmd::Mute => if let Some(o) = &out { own = Instant::now(); let _ = o.v.SetMute(!last.mute, std::ptr::null()); },
                    Cmd::Mic => if let Some(o) = &mic { own = Instant::now(); let _ = o.v.SetMute(!last.mic_mute, std::ptr::null()); },
                    Cmd::Meter(b) => meter = b,
                }
                // drain slider spam
                continue;
            }
            if chk.elapsed() > Duration::from_secs(2) {
                chk = Instant::now();
                if let Ok(d) = open(&en, eRender) {
                    if out.as_ref().map(|o| o.id != d.id).unwrap_or(true) { let n = d.name.clone(); out = Some(d); last.vol = -1.; own = Instant::now(); bus.send(Ev::Device(n)); }
                } else { out = None }
                if let Ok(d) = open(&en, eCapture) { if mic.as_ref().map(|o| o.id != d.id).unwrap_or(true) { mic = Some(d) } } else { mic = None }
            }
            let mut a = last.clone();
            if let Some(o) = &out { a.vol = o.v.GetMasterVolumeLevelScalar().unwrap_or(0.); a.mute = o.v.GetMute().map(|b| b.as_bool()).unwrap_or(false); a.device = o.name.clone(); } else { a.vol = 0.; a.device.clear(); }
            a.has_mic = mic.is_some();
            if let Some(o) = &mic { a.mic_mute = o.v.GetMute().map(|b| b.as_bool()).unwrap_or(false); }
            if (a.vol - last.vol).abs() > 0.004 || a.mute != last.mute || a.mic_mute != last.mic_mute || a.device != last.device || a.has_mic != last.has_mic {
                let ext = !first && last.vol >= 0. && own.elapsed() > Duration::from_millis(600) && ((a.vol - last.vol).abs() > 0.004 || a.mute != last.mute);
                last = a.clone(); first = false;
                bus.send(Ev::Audio(a, ext));
            }
            if meter { if let Some(o) = &out { bus.send(Ev::Peak(o.m.GetPeakValue().unwrap_or(0.))); } }
        }
    });
    tx
}
