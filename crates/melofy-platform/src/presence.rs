//! Melofy outside of its own window: the media controls of Windows with the keys of the keyboard,
//! the icon beside the clock, and the call of a second start.
//!
//! All three need a window that exists as long as the program, even while the real one is closed.
//! So there is a hidden one. Everything it hears becomes a [`Wish`].
//!
//! After Microsoft's "Integrate with the System Media Transport Controls" and "Notifications and the
//! Notification Area" (learn.microsoft.com).

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Media::{
    MediaPlaybackStatus, MediaPlaybackType, PlaybackPositionChangeRequestedEventArgs, SystemMediaTransportControls,
    SystemMediaTransportControlsButton as Key, SystemMediaTransportControlsButtonPressedEventArgs,
    SystemMediaTransportControlsTimelineProperties,
};
use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream, RandomAccessStreamReference};
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop;
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NIN_SELECT,
    NOTIFYICON_VERSION_4, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, Result, w};

const CLASS: PCWSTR = w!("MelofyPresence");
/// `wparam` is one of the numbers below, `lparam` a position in milliseconds.
const WISH: u32 = WM_APP + 1;
const TRAY: u32 = WM_APP + 2;
const ICON: u32 = 1;

/// What somebody wants from outside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish {
    /// The window, in front.
    Show,
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
    SeekTo(Duration),
    Quit,
}

const SHOW: usize = 1;
const PLAY: usize = 2;
const PAUSE: usize = 3;
const TOGGLE: usize = 4;
const NEXT: usize = 5;
const PREVIOUS: usize = 6;
const SEEK: usize = 7;
const QUIT: usize = 8;

fn wish(number: usize, position: isize) -> Option<Wish> {
    Some(match number {
        SHOW => Wish::Show,
        PLAY => Wish::Play,
        PAUSE => Wish::Pause,
        TOGGLE => Wish::Toggle,
        NEXT => Wish::Next,
        PREVIOUS => Wish::Previous,
        SEEK => Wish::SeekTo(Duration::from_millis(position.max(0) as u64)),
        QUIT => Wish::Quit,
        _ => return None,
    })
}

// ---- One Melofy for each data folder ---------------------------------------------------------------

/// The name of a Melofy: one for each data folder, so that a test never meets the real one.
pub fn key(folder: &std::path::Path) -> String {
    let folder = std::path::absolute(folder).unwrap_or_else(|_| folder.into());
    let text = folder.to_string_lossy().to_lowercase();
    // FNV-1a: the same in every version of Melofy.
    let hash = text
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3));
    format!("Melofy-{hash:016x}")
}

/// Asks the Melofy with this key to end, as "Quit" in its menu does. Returns its process.
pub fn ask_to_quit(key: &str) -> Option<u32> {
    // SAFETY: the text ends with a zero and lives long enough; the message carries no pointers.
    unsafe {
        let window = FindWindowW(CLASS, &HSTRING::from(key)).ok()?;
        let mut process = 0;
        GetWindowThreadProcessId(window, Some(&mut process));
        PostMessageW(Some(window), WISH, WPARAM(QUIT), LPARAM(0)).ok()?;
        Some(process)
    }
}

/// Held as long as this Melofy runs.
pub struct Alone(#[allow(dead_code, reason = "Windows closes it with the program")] HANDLE);

/// `None` if Melofy already runs with this key. Then its window comes to the front.
pub fn alone(key: &str) -> Option<Alone> {
    let (mutex, title) = (HSTRING::from(format!("Local\\{key}")), HSTRING::from(key));
    // The other one may be about to open its hidden window, or about to end.
    for _ in 0..50 {
        // SAFETY: both texts end with a zero and live long enough; the messages carry no pointers.
        unsafe {
            let made = CreateMutexW(None, false, &mutex);
            let taken = GetLastError() == ERROR_ALREADY_EXISTS;
            match made {
                Ok(handle) if !taken => return Some(Alone(handle)),
                Ok(handle) => drop(windows::core::Owned::new(handle)),
                // Without a mutex there is nothing to compare; better two than none.
                Err(_) => return Some(Alone(HANDLE::default())),
            }
            if let Ok(window) = FindWindowW(CLASS, &title) {
                let mut process = 0;
                GetWindowThreadProcessId(window, Some(&mut process));
                // The user has just started this program, so it may hand the front to the other.
                let _ = AllowSetForegroundWindow(process);
                if PostMessageW(Some(window), WISH, WPARAM(SHOW), LPARAM(0)).is_ok() {
                    return None;
                }
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    None
}

// ---- The hidden window -----------------------------------------------------------------------------

/// The song as Windows shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Song {
    pub title: String,
    pub artist: String,
    pub album: String,
}

pub struct Presence {
    inner: Rc<Inner>,
}

struct Inner {
    window: Cell<HWND>,
    callback: Box<dyn Fn(Wish)>,
    /// The taskbar says this when it has started again and has lost all icons.
    taskbar: u32,
    tray: Cell<bool>,
    tip: RefCell<String>,
    playing: Cell<bool>,
    controls: OnceCell<Option<SystemMediaTransportControls>>,
}

impl Presence {
    /// Must be called on the thread that runs the event loop. `callback` is called there too, from
    /// inside the window procedure.
    pub fn create(key: &str, callback: impl Fn(Wish) + 'static) -> Result<Self> {
        // SAFETY: registers a class whose procedure lives as long as the program, and makes a window
        // that owns one reference to `Inner`; `WM_NCDESTROY` gives it back.
        unsafe {
            let program = GetModuleHandleW(None)?;
            let class = WNDCLASSW {
                lpfnWndProc: Some(procedure),
                hInstance: program.into(),
                lpszClassName: CLASS,
                ..Default::default()
            };
            // Fails if it is registered already, which is just as good.
            RegisterClassW(&class);
            let inner = Rc::new(Inner {
                window: Cell::default(),
                callback: Box::new(callback),
                taskbar: RegisterWindowMessageW(w!("TaskbarCreated")),
                tray: Cell::new(false),
                tip: RefCell::new("Melofy".into()),
                playing: Cell::new(false),
                controls: OnceCell::new(),
            });
            // Not a message window: those hear nothing of a new taskbar.
            let window = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                CLASS,
                &HSTRING::from(key),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(program.into()),
                None,
            )?;
            inner.window.set(window);
            SetWindowLongPtrW(window, GWLP_USERDATA, Rc::into_raw(inner.clone()) as isize);
            Ok(Self { inner })
        }
    }

    /// The icon beside the clock.
    pub fn set_tray(&self, shown: bool) {
        if self.inner.tray.replace(shown) != shown {
            self.inner.notify(if shown { NIM_ADD } else { NIM_DELETE });
        }
    }

    /// Another song, or none. The picture is a file of any usual kind.
    pub fn set_song(&self, song: Option<&Song>) {
        let tip = song.map_or("Melofy".into(), |song| format!("{} – {}", song.title, song.artist));
        self.inner.tip.replace(tip);
        if self.inner.tray.get() {
            self.inner.notify(NIM_MODIFY);
        }
        // Without the controls nothing is missing but the controls.
        let _ = self.inner.show_song(song);
    }

    pub fn set_picture(&self, file: &[u8]) {
        let _ = self.inner.show_picture(file);
    }

    /// To be called when the music starts, stops, jumps or changes its speed; Windows counts on.
    pub fn set_position(&self, playing: bool, position: Duration, length: Duration, speed: f32) {
        self.inner.playing.set(playing);
        let _ = self.inner.show_position(playing, position, length, speed);
    }
}

impl Drop for Presence {
    fn drop(&mut self) {
        self.set_tray(false);
        if let Some(Some(controls)) = self.inner.controls.get() {
            let _ = controls.SetIsEnabled(false);
        }
        // SAFETY: the window belongs to this thread.
        let _ = unsafe { DestroyWindow(self.inner.window.get()) };
    }
}

impl Inner {
    // ---- Media controls ----------------------------------------------------------------------------

    /// Made with the first song: until then they would only cost memory.
    fn controls(&self) -> Option<&SystemMediaTransportControls> {
        self.controls.get_or_init(|| self.make_controls().ok()).as_ref()
    }

    fn make_controls(&self) -> Result<SystemMediaTransportControls> {
        let interop: ISystemMediaTransportControlsInterop =
            windows::core::factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
        let window = self.window.get();
        // SAFETY: the window exists, and belongs to this process.
        let controls: SystemMediaTransportControls = unsafe { interop.GetForWindow(window)? };
        controls.SetIsPlayEnabled(true)?;
        controls.SetIsPauseEnabled(true)?;
        controls.SetIsStopEnabled(true)?;
        controls.SetIsNextEnabled(true)?;
        controls.SetIsPreviousEnabled(true)?;
        // Both events come on threads of Windows, so they become messages.
        let address = window.0 as usize;
        let send = move |number: usize, position: i64| {
            let window = HWND(address as *mut _);
            // SAFETY: carries no pointers; fails if the window is gone.
            let _ = unsafe { PostMessageW(Some(window), WISH, WPARAM(number), LPARAM(position as isize)) };
        };
        controls.ButtonPressed(&TypedEventHandler::new(
            move |_, event: windows::core::Ref<SystemMediaTransportControlsButtonPressedEventArgs>| {
                let number = match event.ok()?.Button()? {
                    Key::Play => PLAY,
                    Key::Pause | Key::Stop => PAUSE,
                    Key::Next => NEXT,
                    Key::Previous => PREVIOUS,
                    _ => return Ok(()),
                };
                send(number, 0);
                Ok(())
            },
        ))?;
        controls.PlaybackPositionChangeRequested(&TypedEventHandler::new(
            move |_, event: windows::core::Ref<PlaybackPositionChangeRequestedEventArgs>| {
                send(SEEK, event.ok()?.RequestedPlaybackPosition()?.Duration / 10_000);
                Ok(())
            },
        ))?;
        Ok(controls)
    }

    fn show_song(&self, song: Option<&Song>) -> Result<()> {
        if song.is_none() && self.controls.get().is_none() {
            return Ok(());
        }
        let Some(controls) = self.controls() else { return Ok(()) };
        controls.SetIsEnabled(song.is_some())?;
        let display = controls.DisplayUpdater()?;
        display.ClearAll()?;
        if let Some(song) = song {
            display.SetType(MediaPlaybackType::Music)?;
            let words = display.MusicProperties()?;
            words.SetTitle(&HSTRING::from(&song.title))?;
            words.SetArtist(&HSTRING::from(&song.artist))?;
            words.SetAlbumTitle(&HSTRING::from(&song.album))?;
        } else {
            controls.SetPlaybackStatus(MediaPlaybackStatus::Closed)?;
        }
        display.Update()
    }

    fn show_picture(&self, file: &[u8]) -> Result<()> {
        let Some(Some(controls)) = self.controls.get() else { return Ok(()) };
        let stream = InMemoryRandomAccessStream::new()?;
        let writer = DataWriter::CreateDataWriter(&stream)?;
        writer.WriteBytes(file)?;
        writer.StoreAsync()?.join()?;
        writer.DetachStream()?;
        stream.Seek(0)?;
        let display = controls.DisplayUpdater()?;
        display.SetThumbnail(&RandomAccessStreamReference::CreateFromStream(&stream)?)?;
        display.Update()
    }

    fn show_position(&self, playing: bool, position: Duration, length: Duration, speed: f32) -> Result<()> {
        let Some(Some(controls)) = self.controls.get() else { return Ok(()) };
        controls.SetPlaybackStatus(if playing { MediaPlaybackStatus::Playing } else { MediaPlaybackStatus::Paused })?;
        controls.SetPlaybackRate(f64::from(speed))?;
        let span = |time: Duration| TimeSpan { Duration: (time.as_nanos() / 100) as i64 };
        let line = SystemMediaTransportControlsTimelineProperties::new()?;
        line.SetStartTime(span(Duration::ZERO))?;
        line.SetMinSeekTime(span(Duration::ZERO))?;
        line.SetPosition(span(position.min(length)))?;
        line.SetMaxSeekTime(span(length))?;
        line.SetEndTime(span(length))?;
        controls.UpdateTimelineProperties(&line)
    }

    // ---- The icon beside the clock -----------------------------------------------------------------

    fn notify(&self, what: windows::Win32::UI::Shell::NOTIFY_ICON_MESSAGE) {
        // SAFETY: the structure carries its size, and the icon is shared, so nobody frees it.
        unsafe {
            let mut data = NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: self.window.get(),
                uID: ICON,
                uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP,
                uCallbackMessage: TRAY,
                ..Default::default()
            };
            const FIRST: PCWSTR = PCWSTR(std::ptr::without_provenance(1));
            let own = GetModuleHandleW(None).ok().and_then(|program| {
                let side = GetSystemMetrics(SM_CXSMICON);
                LoadImageW(Some(program.into()), FIRST, IMAGE_ICON, side, side, LR_SHARED).ok()
            });
            // Tests have no icon of their own.
            data.hIcon =
                own.map(|icon| HICON(icon.0)).or_else(|| LoadIconW(None, IDI_APPLICATION).ok()).unwrap_or_default();
            let room = data.szTip.len() - 1;
            for (to, from) in data.szTip.iter_mut().take(room).zip(self.tip.borrow().encode_utf16()) {
                *to = from;
            }
            // Fails while there is no taskbar; its message brings the icon later.
            let _ = Shell_NotifyIconW(what, &data);
            if what == NIM_ADD {
                data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
                let _ = Shell_NotifyIconW(NIM_SETVERSION, &data);
            }
        }
    }

    fn open_menu(&self) {
        let window = self.window.get();
        // SAFETY: the menu belongs to this function, which also destroys it.
        unsafe {
            let Ok(menu) = CreatePopupMenu() else { return };
            let play = if self.playing.get() { w!("Pause") } else { w!("Play") };
            let _ = AppendMenuW(menu, MF_STRING, SHOW, w!("Open Melofy"));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            let _ = AppendMenuW(menu, MF_STRING, TOGGLE, play);
            let _ = AppendMenuW(menu, MF_STRING, NEXT, w!("Next song"));
            let _ = AppendMenuW(menu, MF_STRING, PREVIOUS, w!("Previous song"));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            let _ = AppendMenuW(menu, MF_STRING, QUIT, w!("Quit Melofy"));
            let _ = SetMenuDefaultItem(menu, SHOW as u32, 0);
            let mut at = POINT::default();
            let _ = GetCursorPos(&mut at);
            // Otherwise a click beside the menu would not close it.
            let _ = SetForegroundWindow(window);
            let chosen =
                TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, at.x, at.y, None, window, None);
            let _ = DestroyMenu(menu);
            self.say(chosen.0 as usize, 0);
        }
    }

    fn say(&self, number: usize, position: isize) {
        if let Some(wish) = wish(number, position) {
            (self.callback)(wish);
        }
    }
}

unsafe extern "system" fn procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: `create` stored the pointer with one reference of its own. Another one is taken for the
    // time of the call, since a wish may end the program.
    let inner = unsafe {
        let pointer = GetWindowLongPtrW(window, GWLP_USERDATA) as *const Inner;
        if pointer.is_null() {
            return DefWindowProcW(window, message, wparam, lparam);
        }
        Rc::increment_strong_count(pointer);
        Rc::from_raw(pointer)
    };
    match message {
        WISH => inner.say(wparam.0, lparam.0),
        // Since version 4 the lower half names the event.
        TRAY => match lparam.0 as u32 & 0xFFFF {
            // A click, or Enter while the icon has the focus.
            event if event == NIN_SELECT || event == NIN_SELECT + 1 => inner.say(SHOW, 0),
            WM_CONTEXTMENU => inner.open_menu(),
            _ => {}
        },
        WM_NCDESTROY => {
            // SAFETY: gives back the reference of `create`; no message follows this one.
            unsafe {
                let pointer = SetWindowLongPtrW(window, GWLP_USERDATA, 0) as *const Inner;
                drop(Rc::from_raw(pointer));
            }
        }
        again if again == inner.taskbar && inner.tray.get() => inner.notify(NIM_ADD),
        // SAFETY: hands the message on as it came.
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_messages() {
        // SAFETY: an ordinary message loop that ends when nothing waits.
        unsafe {
            let mut message = MSG::default();
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&message);
            }
        }
    }

    #[test]
    fn a_second_start_calls_the_first() {
        let key = format!("melofy-test-{}", std::process::id());
        let first = alone(&key);
        assert!(first.is_some());
        let heard = Rc::new(RefCell::new(Vec::new()));
        let into = heard.clone();
        let presence = Presence::create(&key, move |wish| into.borrow_mut().push(wish)).unwrap();
        assert!(alone(&key).is_none(), "the first one is still there");
        run_messages();
        assert_eq!(*heard.borrow(), [Wish::Show]);
        heard.borrow_mut().clear();
        assert_eq!(ask_to_quit(&key), Some(std::process::id()));
        run_messages();
        assert_eq!(*heard.borrow(), [Wish::Quit]);
        drop(presence);
        assert_eq!(ask_to_quit(&key), None);
    }

    #[test]
    fn windows_takes_a_song_and_its_place() {
        let presence = Presence::create("melofy-test-song", |_| {}).unwrap();
        let song = Song { title: "Low Tide".into(), artist: "Hollow Coast".into(), album: "Tidewater".into() };
        presence.inner.show_song(Some(&song)).unwrap();
        presence.inner.show_position(true, Duration::from_secs(5), Duration::from_secs(200), 1.5).unwrap();
        let controls = presence.inner.controls().expect("the controls of Windows");
        assert_eq!(controls.DisplayUpdater().unwrap().MusicProperties().unwrap().Title().unwrap(), "Low Tide");
        assert_eq!(controls.PlaybackStatus().unwrap(), MediaPlaybackStatus::Playing);
        presence.inner.show_picture(&[0; 60]).unwrap();
        presence.inner.show_song(None).unwrap();
    }

    #[test]
    fn a_place_in_the_song_arrives_as_a_time() {
        assert_eq!(wish(SEEK, 1500), Some(Wish::SeekTo(Duration::from_millis(1500))));
        assert_eq!(wish(0, 0), None);
    }
}
