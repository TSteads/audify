//! The sound of the players inside Audify's window, as Windows sees it: the
//! volume of those without a volume control, and a name for all of them.
//!
//! Spotify's player can only be started and stopped. Its sound comes out of
//! the browser inside Audify's window, though, and Windows lets a program turn
//! its own sound up and down, as in the volume mixer.
//!
//! Windows remembers that volume for the next sound of the browser. The players
//! of the other services do have a control, so for them it has to be full again.
//!
//! In the volume mixer, the browser would show up as "msedgewebview2". It is
//! given the name and icon of Audify instead. EarTrumpet, a popular mixer, reads
//! the icon only once, when a sound is new. So Windows tells Audify about new
//! sounds, and they get their name before anything else happens.

use std::collections::HashSet;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use windows::core::{implement, Interface, Ref, Result, HSTRING, PWSTR};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::Media::Audio::{
    eMultimedia, eRender, IAudioSessionControl, IAudioSessionControl2, IAudioSessionManager2,
    IAudioSessionNotification, IAudioSessionNotification_Impl, IMMDevice, IMMDeviceEnumerator,
    ISimpleAudioVolume, MMDeviceEnumerator,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};

use crate::player::PlayerState;

/// How often to look for the player's sound until it is there, so that a song
/// is not heard at full volume first.
const SEARCH: Duration = Duration::from_millis(40);
/// Afterwards. The sound can move to another device, or start anew.
const WATCH: Duration = Duration::from_millis(400);
/// The browser names a new sound itself, a moment after it started. For this long
/// it is looked at as often as `HURRY` says.
const FRESH: Duration = Duration::from_millis(1500);
const HURRY: Duration = Duration::from_millis(15);

/// What the volume mixer shows.
const NAME: &str = "Audify";

enum Message {
    /// The volume from 0 to 1, or nothing while no such player is in use.
    Set(Option<f32>),
    /// Something new makes a sound.
    Sound,
    /// Audify closes: full volume, then answer.
    Leave(Sender<()>),
}

pub struct Loudness {
    wanted: Mutex<Option<f32>>,
    sender: Sender<Message>,
}

impl Loudness {
    pub fn start() -> Self {
        let (sender, messages) = mpsc::channel::<Message>();
        let sounds = sender.clone();
        let started = std::thread::Builder::new().name("loudness".into()).spawn(move || {
            // SAFETY: this thread uses COM for nothing else.
            if let Err(error) = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok() {
                return log::error!("the volume of players cannot be set: {error}");
            }
            let mut wanted: Option<f32> = None;
            // The sounds that are at full volume. From then on it is up to the
            // user, who may have changed it in the mixer of Windows.
            let mut full = HashSet::new();
            let mut found = false;
            let mut fresh_until = Instant::now();
            let mut listener = Listener { sounds, active: None };
            loop {
                let message = match wanted {
                    None => messages.recv().map_err(|_| RecvTimeoutError::Disconnected),
                    Some(_) if Instant::now() < fresh_until => messages.recv_timeout(HURRY),
                    Some(_) => messages.recv_timeout(if found { WATCH } else { SEARCH }),
                };
                match message {
                    Ok(Message::Sound) => fresh_until = Instant::now() + FRESH,
                    Ok(Message::Set(wish)) => {
                        wanted = wish;
                        full.clear();
                    }
                    Ok(Message::Leave(done)) => {
                        full.clear();
                        let _ = apply(1.0, &mut full, &mut listener);
                        listener.stop();
                        let _ = done.send(());
                        return;
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return,
                }
                let Some(volume) = wanted else { continue };
                found = apply(volume, &mut full, &mut listener).unwrap_or_else(|error| {
                    log::debug!("volume of the players: {error}");
                    true // Try again, but not in a hurry.
                });
            }
        });
        if let Err(error) = started {
            log::error!("the volume of players cannot be set: {error}");
        }
        Self { wanted: Mutex::new(None), sender }
    }

    pub fn update(&self, state: &PlayerState) {
        let wish = state.online.as_ref().map(|online| match online.service.as_str() {
            "spotify" if state.muted => 0.0,
            "spotify" => (state.volume * state.volume) as f32,
            _ => 1.0,
        });
        let mut wanted = self.wanted.lock();
        if *wanted != wish {
            *wanted = wish;
            let _ = self.sender.send(Message::Set(wish));
        }
    }

    /// Leaves everything as it was. Waits until that is done, but not for long.
    pub fn leave(&self) {
        let (done, answer) = mpsc::channel();
        if self.wanted.lock().take().is_some() && self.sender.send(Message::Leave(done)).is_ok() {
            let _ = answer.recv_timeout(Duration::from_millis(500));
        }
    }
}

/// Hears from Windows about new sounds of the device in use.
struct Listener {
    sounds: Sender<Message>,
    active: Option<(String, IAudioSessionManager2, IAudioSessionNotification)>,
}

impl Listener {
    /// Moves on to another device if that is in use now.
    unsafe fn follow(&mut self, device: &IMMDevice) -> Result<IAudioSessionManager2> {
        let id = take_text(device.GetId()?);
        if let Some((_, manager, _)) = self.active.as_ref().filter(|(active, ..)| *active == id) {
            return Ok(manager.clone());
        }
        self.stop();
        let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
        let notify: IAudioSessionNotification = NewSounds { sounds: self.sounds.clone() }.into();
        // Windows only reports new sounds after the list was asked for once.
        manager.GetSessionEnumerator()?.GetCount()?;
        manager.RegisterSessionNotification(&notify)?;
        self.active = Some((id, manager.clone(), notify));
        Ok(manager)
    }

    fn stop(&mut self) {
        if let Some((_, manager, notify)) = self.active.take() {
            // SAFETY: registered above, with the same manager.
            let _ = unsafe { manager.UnregisterSessionNotification(&notify) };
        }
    }
}

#[implement(IAudioSessionNotification)]
struct NewSounds {
    sounds: Sender<Message>,
}

impl IAudioSessionNotification_Impl for NewSounds_Impl {
    fn OnSessionCreated(&self, sound: Ref<IAudioSessionControl>) -> Result<()> {
        // SAFETY: Windows hands over a valid sound, on a thread where COM is ready.
        unsafe {
            let control: IAudioSessionControl2 = sound.ok()?.cast()?;
            if descendants(std::process::id()).contains(&control.GetProcessId().unwrap_or(0)) {
                label(&control)?;
                let _ = self.sounds.send(Message::Sound);
            }
        }
        Ok(())
    }
}

/// Sets the volume of the browser's sound. Returns whether there is any.
fn apply(wanted: f32, full: &mut HashSet<String>, listener: &mut Listener) -> Result<bool> {
    let mut found = false;
    // SAFETY: plain COM calls on interfaces that live as long as this function.
    // The text comes from Windows and is freed after copying.
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        let manager = listener.follow(&device)?;
        let sessions = manager.GetSessionEnumerator()?;
        let own = std::process::id();
        let mut browser = None;
        for index in 0..sessions.GetCount()? {
            let control: IAudioSessionControl2 = sessions.GetSession(index)?.cast()?;
            let process = control.GetProcessId().unwrap_or(0);
            if !browser.get_or_insert_with(|| descendants(own)).contains(&process) {
                continue;
            }
            found = true;
            label(&control)?;
            if wanted == 1.0 {
                let name = take_text(control.GetSessionInstanceIdentifier()?);
                if !full.insert(name) {
                    continue;
                }
            }
            let volume: ISimpleAudioVolume = control.cast()?;
            if (volume.GetMasterVolume()? - wanted).abs() > 0.001 {
                volume.SetMasterVolume(wanted.clamp(0.0, 1.0), std::ptr::null())?;
            }
        }
    }
    Ok(found)
}

/// Shows a sound as Audify in the volume mixer. The browser sets a name of its
/// own when a sound starts, so this looks every time.
unsafe fn label(control: &IAudioSessionControl2) -> Result<()> {
    if take_text(control.GetDisplayName()?) != NAME {
        control.SetDisplayName(&HSTRING::from(NAME), std::ptr::null())?;
    }
    if let Ok(program) = std::env::current_exe() {
        // Without ",0" behind it, which EarTrumpet takes for a part of the name.
        let icon = program.display().to_string();
        if take_text(control.GetIconPath()?) != icon {
            control.SetIconPath(&HSTRING::from(icon), std::ptr::null())?;
        }
    }
    Ok(())
}

/// Copies a text of Windows and frees it.
unsafe fn take_text(text: PWSTR) -> String {
    let copy = text.to_string().unwrap_or_default();
    CoTaskMemFree(Some(text.0 as *const _));
    copy
}

/// Every program that was started by `root`, or by one of those.
fn descendants(root: u32) -> HashSet<u32> {
    let mut parents = Vec::new();
    // SAFETY: the snapshot is closed below, and the entry says how large it is.
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return HashSet::new();
        };
        let mut entry =
            PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snapshot, &mut entry).is_ok();
        while more {
            parents.push((entry.th32ProcessID, entry.th32ParentProcessID));
            more = Process32NextW(snapshot, &mut entry).is_ok();
        }
        let _ = CloseHandle(snapshot);
    }
    family(root, &parents)
}

fn family(root: u32, parents: &[(u32, u32)]) -> HashSet<u32> {
    let mut known = HashSet::new();
    let mut open = vec![root];
    while let Some(parent) = open.pop() {
        for (process, _) in parents.iter().filter(|(p, of)| *of == parent && *p != root) {
            if known.insert(*process) {
                open.push(*process);
            }
        }
    }
    known
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_children_of_children_only() {
        // Process ids are used again, so there can be a circle.
        let parents = [(2, 1), (3, 2), (4, 9), (1, 3), (5, 5)];
        assert_eq!(family(1, &parents), HashSet::from([2, 3]));
    }
}
