use crate::bus::*;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::Endpoints::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::core::{implement, Result};

pub enum Cmd { Vol(f32), Mute, Meter(bool), Changed }

/// Windows tells us when the volume or mute changes, so nobody has to keep asking.
#[implement(IAudioEndpointVolumeCallback)]
struct Note(Sender<Cmd>);
impl IAudioEndpointVolumeCallback_Impl for Note_Impl {
    fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> { let _ = self.0.send(Cmd::Changed); Ok(()) }
}

struct Dev { id: String, name: String, v: IAudioEndpointVolume, m: IAudioMeterInformation, note: Option<IAudioEndpointVolumeCallback> }
impl Drop for Dev { fn drop(&mut self) { if let Some(n) = &self.note { unsafe { let _ = self.v.UnregisterControlChangeNotify(n); } } } }
unsafe fn id_of(d: &IMMDevice) -> Result<String> { unsafe { let p = d.GetId()?; let s = p.to_string().unwrap_or_default(); CoTaskMemFree(Some(p.0 as *const _)); Ok(s) } }
fn open(e: &IMMDeviceEnumerator, flow: EDataFlow, tx: &Sender<Cmd>) -> Result<Dev> {
    unsafe {
        let d = e.GetDefaultAudioEndpoint(flow, eMultimedia)?;
        let id = id_of(&d)?;
        let name = d.OpenPropertyStore(STGM_READ).and_then(|s| s.GetValue(&PKEY_Device_FriendlyName)).map(|v| v.to_string()).unwrap_or_default();
        let v: IAudioEndpointVolume = d.Activate(CLSCTX_ALL, None)?;
        let n: IAudioEndpointVolumeCallback = Note(tx.clone()).into();
        let note = v.RegisterControlChangeNotify(&n).is_ok().then_some(n);
        Ok(Dev { id, name, v, m: d.Activate(CLSCTX_ALL, None)?, note })
    }
}
/// The default device now, opened anew only when it is another one. true: it changed.
fn follow(cur: &mut Option<Dev>, e: &IMMDeviceEnumerator, flow: EDataFlow, tx: &Sender<Cmd>) -> bool {
    match unsafe { e.GetDefaultAudioEndpoint(flow, eMultimedia).and_then(|d| id_of(&d)) } {
        Ok(id) => {
            if cur.as_ref().map(|c| c.id == id).unwrap_or(false) { return false }
            match open(e, flow, tx) { Ok(d) => { *cur = Some(d); true } Err(_) => { *cur = None; false } }
        }
        Err(_) => { *cur = None; false }
    }
}
pub fn start(bus: Bus) -> Sender<Cmd> {
    let (tx, rx) = channel();
    let tx2 = tx.clone();
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let Ok(en) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) else { return };
        let mut out = open(&en, eRender, &tx2).ok();
        let mut mic = open(&en, eCapture, &tx2).ok();
        let mut last = Audio { vol: -1., ..Default::default() };
        let (mut meter, mut chk, mut own) = (false, Instant::now(), Instant::now() - Duration::from_secs(9));
        let mut first = true;
        loop {
            // the meter wants a steady beat; otherwise sleep until Windows calls (or ask now and then if it won't)
            let deaf = |d: &Option<Dev>| d.as_ref().map(|d| d.note.is_none()).unwrap_or(false);
            let wait = if meter { 40 } else if last.vol < 0. { 60 } else if deaf(&out) || deaf(&mic) { 150 } else { 2000 };
            let cmd = match rx.recv_timeout(Duration::from_millis(wait)) { Ok(c) => Some(c), Err(RecvTimeoutError::Timeout) => None, Err(_) => return };
            if let Some(c) = cmd {
                match c {
                    Cmd::Vol(v) => if let Some(o) = &out { own = Instant::now(); let _ = o.v.SetMasterVolumeLevelScalar(v.clamp(0., 1.), std::ptr::null()); if v > 0. && last.mute { let _ = o.v.SetMute(false, std::ptr::null()); } },
                    Cmd::Mute => if let Some(o) = &out { own = Instant::now(); let _ = o.v.SetMute(!last.mute, std::ptr::null()); },
                    Cmd::Meter(b) => meter = b,
                    Cmd::Changed => {}
                }
                // several at once (a slider, a held volume key): do them all, then look once
                if !matches!(c, Cmd::Changed) && !matches!(c, Cmd::Meter(_)) { continue }
            }
            if chk.elapsed() >= Duration::from_millis(1900) {
                chk = Instant::now();
                if follow(&mut out, &en, eRender, &tx2) { let n = out.as_ref().map(|o| o.name.clone()).unwrap_or_default(); last.vol = -1.; own = Instant::now(); bus.send(Ev::Device(n)); }
                follow(&mut mic, &en, eCapture, &tx2);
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
