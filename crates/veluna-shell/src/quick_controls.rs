//! Veluna's control panel: Wi-Fi networks, radios and screen brightness.
//!
//! Every call here can wait on a driver, so one worker thread makes them all
//! and publishes a snapshot. It lives only while the panel is open (or while
//! a connection the user asked for is still being decided).

use std::{
    cell::Cell,
    ffi::c_void,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicIsize, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    time::{Duration, Instant},
};

use windows::{
    Devices::{
        Bluetooth::{BluetoothConnectionStatus, BluetoothDevice},
        Enumeration::DeviceInformation,
        Radios::{Radio, RadioAccessStatus, RadioKind, RadioState},
    },
    Foundation::TypedEventHandler,
    Win32::{
        Foundation::{ERROR_ACCESS_DENIED, HANDLE, HWND, LPARAM, WPARAM},
        NetworkManagement::WiFi::*,
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
                CoSetProxyBlanket, CoUninitialize, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL,
                RPC_C_IMP_LEVEL_IMPERSONATE,
            },
            Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE},
            Variant::{VARIANT, VT_BSTR, VT_UI1},
            Wmi::{
                IWbemClassObject, IWbemLocator, IWbemServices, WBEM_FLAG_FORWARD_ONLY,
                WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_INFINITE, WbemLocator,
            },
        },
        UI::WindowsAndMessaging::PostMessageW,
    },
    core::{BSTR, GUID, HSTRING, PCWSTR, PWSTR, Result, w},
};

/// How long Windows may take to accept or refuse a network.
const CONNECT_LIMIT: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Security {
    /// Connects without a password.
    Open,
    /// One shared password.
    Password,
    /// Sign-in with an account, or an obsolete lock: Windows' own page.
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WifiNetwork {
    pub ssid: Vec<u8>,
    pub name: String,
    /// 1 to 4.
    pub bars: u8,
    pub quality: u32,
    pub security: Security,
    /// Name of the profile Windows keeps for it.
    pub profile: Option<String>,
    pub connected: bool,
    auth: i32,
    cipher: i32,
}

impl WifiNetwork {
    /// A made-up network, for pictures of the panel on a PC without Wi-Fi.
    #[doc(hidden)]
    #[must_use]
    pub fn example() -> Self {
        Self {
            ssid: Vec::new(),
            name: String::new(),
            bars: 4,
            quality: 100,
            security: Security::Open,
            profile: None,
            connected: false,
            auth: 0,
            cipher: 0,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    /// The first reading is complete.
    pub ready: bool,
    /// `None` without that radio.
    pub wifi: Option<bool>,
    pub bluetooth: Option<bool>,
    /// A connected Bluetooth device.
    pub device: Option<String>,
    /// Strongest first, saved networks before the others.
    pub networks: Vec<WifiNetwork>,
    pub connecting: Option<Vec<u8>>,
    pub failed: Option<Vec<u8>>,
    /// Windows did not let this program switch a radio.
    pub denied: bool,
    /// `None` on screens Windows cannot dim.
    pub brightness: Option<u8>,
}

impl Snapshot {
    #[must_use]
    pub fn current(&self) -> Option<&WifiNetwork> {
        self.networks.iter().find(|network| network.connected)
    }

    fn radio(&mut self, kind: RadioKind) -> &mut Option<bool> {
        if kind == RadioKind::WiFi {
            &mut self.wifi
        } else {
            &mut self.bluetooth
        }
    }

    /// What it will be once `wanted` is done: shown at once, because a radio
    /// takes a second or more to switch.
    fn expecting(mut self, wanted: &Wanted) -> Self {
        for (kind, on) in [
            (RadioKind::WiFi, wanted.wifi),
            (RadioKind::Bluetooth, wanted.bluetooth),
        ] {
            // A radio this PC does not have cannot come on.
            let now = self.radio(kind);
            if now.is_some() && on.is_some() {
                *now = on;
            }
        }
        if self.wifi == Some(false) {
            self.networks.clear();
            self.connecting = None;
        }
        if self.bluetooth == Some(false) {
            self.device = None;
        }
        self
    }
}

/// How the user wants the radios, while they are still switching.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Wanted {
    wifi: Option<bool>,
    bluetooth: Option<bool>,
}

impl Wanted {
    fn want(&mut self, command: &Command) {
        match command {
            Command::Wifi(on) => self.wifi = Some(*on),
            Command::Bluetooth(on) => self.bluetooth = Some(*on),
            Command::Airplane(on) => {
                for kind in switched(*on) {
                    if kind == RadioKind::WiFi {
                        self.wifi = Some(!on);
                    } else {
                        self.bluetooth = Some(!on);
                    }
                }
            }
            _ => {}
        }
    }
}

/// The radios airplane mode switches when it goes on, or off again.
fn switched(on: bool) -> Vec<RadioKind> {
    let resting = RESTING.lock().unwrap_or_else(PoisonError::into_inner);
    if on || resting.is_empty() {
        KINDS.to_vec()
    } else {
        resting.clone()
    }
}

/// `Debug` is left out: `Connect` can carry a password.
pub enum Command {
    Scan,
    Wifi(bool),
    Bluetooth(bool),
    Airplane(bool),
    Connect {
        ssid: Vec<u8>,
        password: Option<String>,
    },
    Disconnect,
    Brightness(u8),
}

enum Message {
    /// The number says which one it is, counted from 1.
    Do(Command, u64),
    /// Something changed in Windows.
    Changed,
    /// Windows decided about a network: its name, and whether it connected.
    Decided(Vec<u8>, bool),
    Stop,
}

/// What the worker read last, and which command it had finished by then.
#[derive(Default)]
struct Reading {
    snapshot: Snapshot,
    done: u64,
}

pub struct QuickControls {
    sender: Sender<Message>,
    reading: Arc<Mutex<Reading>>,
    window: Arc<AtomicIsize>,
    /// Commands sent, and how they leave the radios.
    sent: Cell<u64>,
    wanted: Cell<Wanted>,
}

impl QuickControls {
    /// Posts `message` to `window` whenever [`Self::snapshot`] changes.
    pub fn start(window: isize, message: u32) -> std::io::Result<Self> {
        let (sender, receiver) = mpsc::channel();
        let reading = Arc::<Mutex<Reading>>::default();
        let window = Arc::new(AtomicIsize::new(window));
        let shared = Shared {
            reading: reading.clone(),
            window: window.clone(),
            message,
        };
        let events = sender.clone();
        std::thread::Builder::new()
            .name("veluna-controls".into())
            .spawn(move || {
                // SAFETY: Paired with CoUninitialize, after every COM object
                // `work` made has been dropped.
                let initialized = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
                work(&shared, &events, &receiver);
                if initialized {
                    unsafe { CoUninitialize() };
                }
            })?;
        Ok(Self {
            sender,
            reading,
            window,
            sent: Cell::new(0),
            wanted: Cell::default(),
        })
    }

    /// [`Self::snapshot`] already shows how it leaves the radios.
    pub fn send(&self, command: Command) {
        let mut wanted = self.wanted.get();
        if self.done() {
            wanted = Wanted::default();
        }
        wanted.want(&command);
        self.wanted.set(wanted);
        self.sent.set(self.sent.get() + 1);
        if let Command::Airplane(on) = command {
            crate::status::set_own_airplane(on);
        }
        let _ = self.sender.send(Message::Do(command, self.sent.get()));
    }

    /// Whether the worker has finished everything it was sent.
    fn done(&self) -> bool {
        self.reading
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .done
            >= self.sent.get()
    }

    #[must_use]
    pub fn snapshot(&self) -> Snapshot {
        let reading = self.reading.lock().unwrap_or_else(PoisonError::into_inner);
        let snapshot = reading.snapshot.clone();
        if reading.done < self.sent.get() {
            snapshot.expecting(&self.wanted.get())
        } else {
            snapshot
        }
    }
}

impl Drop for QuickControls {
    fn drop(&mut self) {
        self.window.store(0, Ordering::Release);
        let _ = self.sender.send(Message::Stop);
    }
}

struct Shared {
    reading: Arc<Mutex<Reading>>,
    window: Arc<AtomicIsize>,
    message: u32,
}

impl Shared {
    fn publish(&self, next: &Snapshot, done: u64) {
        {
            let mut shown = self.reading.lock().unwrap_or_else(PoisonError::into_inner);
            if shown.snapshot == *next && shown.done == done {
                return;
            }
            shown.snapshot.clone_from(next);
            shown.done = done;
        }
        let window = self.window.load(Ordering::Acquire);
        if window != 0 {
            // SAFETY: Posting to a window that has closed fails harmlessly.
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(window as *mut _)),
                    self.message,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
    }
}

/// A connection the user asked for and Windows has not decided yet.
struct Attempt {
    ssid: Vec<u8>,
    since: Instant,
    /// The profile written for it, and the one it replaced.
    written: Option<(String, Option<String>)>,
}

fn work(shared: &Shared, events: &Sender<Message>, receiver: &Receiver<Message>) {
    let wlan = Wlan::open(events);
    let radios = Radios::open(events);
    let mut state = Snapshot::default();
    let mut attempt: Option<Attempt> = None;
    let mut stopping = false;
    let mut done = 0;

    read_network(&mut state, wlan.as_ref(), &radios);
    shared.publish(&state, done);
    if let Some(wlan) = &wlan {
        wlan.scan();
    }
    let screen = Screen::open().ok();
    state.brightness = screen.as_ref().and_then(|screen| screen.get().ok());
    state.device = connected_device(state.bluetooth);
    state.ready = true;
    shared.publish(&state, done);

    loop {
        let message = match &attempt {
            Some(running) => {
                let left = CONNECT_LIMIT.saturating_sub(running.since.elapsed());
                match receiver.recv_timeout(left) {
                    Ok(message) => message,
                    Err(RecvTimeoutError::Timeout) => {
                        Message::Decided(running.ssid.clone(), false)
                    }
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
            None if stopping => return,
            None => match receiver.recv() {
                Ok(message) => message,
                Err(_) => return,
            },
        };
        // A slider sends many levels and a scan many events: the last of each
        // is enough.
        let mut queue = vec![message];
        queue.extend(receiver.try_iter());
        let mut level = None;
        let mut changed = false;
        let mut last = done;
        for message in only_last(queue) {
            match message {
                Message::Stop => stopping = true,
                Message::Changed => changed = true,
                Message::Do(Command::Brightness(percent), number) => {
                    last = number;
                    level = Some(percent);
                }
                Message::Do(command, number) => {
                    last = number;
                    changed = true;
                    run(
                        command,
                        &mut state,
                        &mut attempt,
                        wlan.as_ref(),
                        &radios,
                    );
                    shared.publish(&state, done);
                }
                Message::Decided(ssid, connected) => {
                    changed = true;
                    if let Some(ended) = attempt.take_if(|running| running.ssid == ssid) {
                        state.connecting = None;
                        if !connected {
                            state.failed = Some(ssid);
                            if let (Some(wlan), Some((name, old))) = (&wlan, ended.written) {
                                wlan.undo_profile(&name, old.as_deref());
                            }
                        }
                    }
                }
            }
        }
        if let (Some(screen), Some(percent)) = (&screen, level) {
            match screen.set(percent) {
                Ok(()) => state.brightness = Some(percent),
                Err(error) => crate::log::line(&format!("screen brightness: {error}")),
            }
        }
        if changed {
            read_network(&mut state, wlan.as_ref(), &radios);
            // Every radio is on again, one by one: that ends airplane mode.
            let on = [state.wifi, state.bluetooth];
            if on.contains(&Some(true)) && !on.contains(&Some(false)) {
                crate::status::set_own_airplane(false);
            }
        }
        done = last;
        shared.publish(&state, done);
        // Asking which device is connected takes longer than the rest.
        if changed {
            state.device = connected_device(state.bluetooth);
            shared.publish(&state, done);
        }
    }
}

/// A radio pressed many times switches once, to how it was left: each switch
/// takes a second or more.
fn only_last(queue: Vec<Message>) -> Vec<Message> {
    let radio = |message: &Message| match message {
        Message::Do(Command::Wifi(_), _) => Some(0),
        Message::Do(Command::Bluetooth(_), _) => Some(1),
        Message::Do(Command::Airplane(_), _) => Some(2),
        _ => None,
    };
    let mut seen = [false; 3];
    let mut kept: Vec<_> = queue
        .into_iter()
        .rev()
        .filter(|message| {
            radio(message).is_none_or(|index| !std::mem::replace(&mut seen[index], true))
        })
        .collect();
    kept.reverse();
    kept
}

fn read_network(state: &mut Snapshot, wlan: Option<&Wlan>, radios: &Radios) {
    state.wifi = radios.is_on(RadioKind::WiFi);
    state.bluetooth = radios.is_on(RadioKind::Bluetooth);
    state.networks = match (state.wifi, wlan) {
        (Some(false), _) | (_, None) => Vec::new(),
        (_, Some(wlan)) => wlan.networks(),
    };
}

fn run(
    command: Command,
    state: &mut Snapshot,
    attempt: &mut Option<Attempt>,
    wlan: Option<&Wlan>,
    radios: &Radios,
) {
    state.denied = false;
    match command {
        Command::Scan => {
            if let Some(wlan) = wlan {
                wlan.scan();
            }
        }
        Command::Wifi(on) => state.denied = !radios.set(RadioKind::WiFi, on),
        Command::Bluetooth(on) => state.denied = !radios.set(RadioKind::Bluetooth, on),
        Command::Airplane(on) => {
            crate::status::set_own_airplane(on);
            state.denied = !radios.airplane(on);
            if state.denied {
                crate::status::set_own_airplane(!on);
            }
        }
        Command::Disconnect => {
            if let Some(wlan) = wlan {
                wlan.disconnect();
            }
        }
        Command::Connect { ssid, password } => {
            state.failed = None;
            let Some((wlan, network)) =
                wlan.zip(state.networks.iter().find(|network| network.ssid == ssid))
            else {
                return;
            };
            match wlan.connect(network, password.as_deref()) {
                Ok(written) => {
                    state.connecting = Some(ssid.clone());
                    *attempt = Some(Attempt {
                        ssid,
                        since: Instant::now(),
                        written,
                    });
                }
                Err(code) => {
                    crate::log::line(&format!("connect to the Wi-Fi network: error {code}"));
                    state.failed = Some(ssid);
                }
            }
        }
        Command::Brightness(_) => {}
    }
}

/* ------------------------------------------------------------------ Wi-Fi */

struct Wlan {
    client: HANDLE,
    interface: GUID,
    /// Read by Windows' callback until the client closes.
    events: *mut Sender<Message>,
}

impl Wlan {
    fn open(events: &Sender<Message>) -> Option<Self> {
        // SAFETY: Each output lives through its call; the list is freed after
        // its first adapter has been copied. `events` is freed only in `Drop`,
        // after WlanCloseHandle has waited for running callbacks.
        unsafe {
            let (mut version, mut client) = (0, HANDLE::default());
            if WlanOpenHandle(2, None, &mut version, &mut client) != 0 {
                return None;
            }
            let mut list = std::ptr::null_mut();
            let mut interface = None;
            if WlanEnumInterfaces(client, None, &mut list) == 0 && !list.is_null() {
                if (*list).dwNumberOfItems > 0 {
                    interface = Some((*list).InterfaceInfo[0].InterfaceGuid);
                }
                WlanFreeMemory(list.cast());
            }
            let Some(interface) = interface else {
                WlanCloseHandle(client, None);
                return None;
            };
            let events = Box::into_raw(Box::new(events.clone()));
            WlanRegisterNotification(
                client,
                WLAN_NOTIFICATION_SOURCE_ACM,
                true,
                Some(wlan_event),
                Some(events.cast_const().cast()),
                None,
                None,
            );
            Some(Self {
                client,
                interface,
                events,
            })
        }
    }

    fn scan(&self) {
        // SAFETY: A live client; the scan runs in the background.
        unsafe { WlanScan(self.client, &self.interface, None, None, None) };
    }

    fn disconnect(&self) {
        // SAFETY: A live client.
        unsafe { WlanDisconnect(self.client, &self.interface, None) };
    }

    fn networks(&self) -> Vec<WifiNetwork> {
        let mut list = std::ptr::null_mut();
        // SAFETY: Windows returns `dwNumberOfItems` entries after the header,
        // copied before the list is freed.
        unsafe {
            if WlanGetAvailableNetworkList(self.client, &self.interface, 0, None, &mut list) != 0
                || list.is_null()
            {
                return Vec::new();
            }
            let count = (*list).dwNumberOfItems as usize;
            let entries = std::slice::from_raw_parts((&raw const (*list).Network).cast(), count);
            let found = merge(entries.iter().filter_map(read_entry));
            WlanFreeMemory(list.cast());
            found
        }
    }

    /// Asks Windows to connect. Returns the profile written for it, with the
    /// one it replaced, so that a wrong password leaves nothing behind.
    fn connect(
        &self,
        network: &WifiNetwork,
        password: Option<&str>,
    ) -> std::result::Result<Option<(String, Option<String>)>, u32> {
        let mut written = None;
        let name = match (&network.profile, password) {
            (Some(profile), None) => profile.clone(),
            (saved, _) => {
                let name = saved.clone().unwrap_or_else(|| network.name.clone());
                let old = saved.as_ref().and_then(|name| self.profile(name));
                self.write_profile(&profile_xml(&name, network, password))?;
                written = Some((name.clone(), old));
                name
            }
        };
        let wide = HSTRING::from(name.as_str());
        let parameters = WLAN_CONNECTION_PARAMETERS {
            wlanConnectionMode: wlan_connection_mode_profile,
            strProfile: PCWSTR(wide.as_ptr()),
            dot11BssType: dot11_BSS_type_infrastructure,
            ..Default::default()
        };
        // SAFETY: The profile name outlives the call.
        let code = unsafe { WlanConnect(self.client, &self.interface, &parameters, None) };
        if code == 0 {
            return Ok(written);
        }
        if let Some((name, old)) = written {
            self.undo_profile(&name, old.as_deref());
        }
        Err(code)
    }

    /// The saved profile, with its password still encrypted by Windows.
    fn profile(&self, name: &str) -> Option<String> {
        let mut xml = PWSTR::null();
        // SAFETY: Windows allocates the text, freed after copying it.
        unsafe {
            let code = WlanGetProfile(
                self.client,
                &self.interface,
                &HSTRING::from(name),
                None,
                &mut xml,
                None,
                None,
            );
            if code != 0 || xml.is_null() {
                return None;
            }
            let text = xml.to_string().ok();
            WlanFreeMemory(xml.0.cast_const().cast());
            text
        }
    }

    fn write_profile(&self, xml: &str) -> std::result::Result<(), u32> {
        let xml = HSTRING::from(xml);
        let write = |flags| {
            let mut reason = 0;
            // SAFETY: The text and the output live through the call.
            unsafe {
                WlanSetProfile(
                    self.client,
                    &self.interface,
                    flags,
                    &xml,
                    PCWSTR::null(),
                    true,
                    None,
                    &mut reason,
                )
            }
        };
        // For everyone on this PC, as Windows' own list does; where that
        // needs an administrator, for this user.
        let code = match write(0) {
            code if code == ERROR_ACCESS_DENIED.0 => write(WLAN_PROFILE_USER),
            code => code,
        };
        if code == 0 { Ok(()) } else { Err(code) }
    }

    fn undo_profile(&self, name: &str, old: Option<&str>) {
        if let Some(old) = old {
            let _ = self.write_profile(old);
        } else {
            // SAFETY: The name lives through the call.
            unsafe {
                WlanDeleteProfile(self.client, &self.interface, &HSTRING::from(name), None);
            }
        }
    }
}

impl Drop for Wlan {
    fn drop(&mut self) {
        // SAFETY: Closing waits for running callbacks, so nothing reads
        // `events` when it is freed.
        unsafe {
            WlanCloseHandle(self.client, None);
            drop(Box::from_raw(self.events));
        }
    }
}

unsafe extern "system" fn wlan_event(data: *mut L2_NOTIFICATION_DATA, context: *mut c_void) {
    // SAFETY: Windows passes a valid notification and our own context.
    unsafe {
        let (Some(data), Some(events)) = (data.as_ref(), context.cast::<Sender<Message>>().as_ref())
        else {
            return;
        };
        let code = data.NotificationCode as i32;
        let message = if code == wlan_notification_acm_connection_complete.0
            && !data.pData.is_null()
            && data.dwDataSize as usize >= size_of::<WLAN_CONNECTION_NOTIFICATION_DATA>()
        {
            let ended = data.pData.cast::<WLAN_CONNECTION_NOTIFICATION_DATA>();
            Message::Decided(ssid_bytes(&(*ended).dot11Ssid), (*ended).wlanReasonCode == 0)
        } else if [
            wlan_notification_acm_scan_complete.0,
            wlan_notification_acm_scan_list_refresh.0,
            wlan_notification_acm_disconnected.0,
            wlan_notification_acm_connection_start.0,
            wlan_notification_acm_profile_change.0,
        ]
        .contains(&code)
        {
            Message::Changed
        } else {
            return;
        };
        let _ = events.send(message);
    }
}

fn ssid_bytes(ssid: &DOT11_SSID) -> Vec<u8> {
    ssid.ucSSID[..(ssid.uSSIDLength as usize).min(32)].to_vec()
}

fn wide_text(text: &[u16]) -> String {
    let end = text.iter().position(|&unit| unit == 0);
    String::from_utf16_lossy(&text[..end.unwrap_or(text.len())])
}

fn read_entry(entry: &WLAN_AVAILABLE_NETWORK) -> Option<WifiNetwork> {
    let ssid = ssid_bytes(&entry.dot11Ssid);
    // A hidden network has no name to show.
    if ssid.iter().all(|&byte| byte == 0) || entry.dot11BssType != dot11_BSS_type_infrastructure {
        return None;
    }
    let auth = entry.dot11DefaultAuthAlgorithm;
    let security = match auth {
        DOT11_AUTH_ALGO_OWE => Security::Open,
        _ if !entry.bSecurityEnabled.as_bool() => Security::Open,
        DOT11_AUTH_ALGO_RSNA_PSK | DOT11_AUTH_ALGO_WPA_PSK | DOT11_AUTH_ALGO_WPA3_SAE => {
            Security::Password
        }
        _ => Security::Other,
    };
    let quality = entry.wlanSignalQuality.min(100);
    Some(WifiNetwork {
        name: String::from_utf8_lossy(&ssid).into_owned(),
        ssid,
        bars: quality.div_ceil(25).max(1) as u8,
        quality,
        security,
        profile: (entry.dwFlags & WLAN_AVAILABLE_NETWORK_HAS_PROFILE != 0)
            .then(|| wide_text(&entry.strProfileName))
            .filter(|name| !name.is_empty()),
        connected: entry.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED != 0,
        auth: auth.0,
        cipher: entry.dot11DefaultCipherAlgorithm.0,
    })
}

/// Windows lists a saved network twice, with its profile and without it.
fn merge(entries: impl Iterator<Item = WifiNetwork>) -> Vec<WifiNetwork> {
    let mut networks: Vec<WifiNetwork> = Vec::new();
    for entry in entries {
        let Some(known) = networks.iter_mut().find(|known| known.ssid == entry.ssid) else {
            networks.push(entry);
            continue;
        };
        known.connected |= entry.connected;
        known.profile = known.profile.take().or(entry.profile);
        if entry.quality > known.quality {
            known.quality = entry.quality;
            known.bars = entry.bars;
        }
    }
    networks.sort_by(|a, b| {
        (b.profile.is_some(), b.bars)
            .cmp(&(a.profile.is_some(), a.bars))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    networks
}

/// Whether Windows accepts `password` as a Wi-Fi password at all.
#[must_use]
pub fn valid_password(password: &str) -> bool {
    let printable = password.bytes().all(|byte| (0x20..0x7f).contains(&byte));
    printable && (8..=63).contains(&password.len()) || is_raw_key(password)
}

/// The 256-bit key itself, instead of the words it is derived from.
fn is_raw_key(password: &str) -> bool {
    password.len() == 64 && password.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            // XML 1.0 cannot hold control characters.
            character if character.is_control() => escaped.push('\u{FFFD}'),
            character => escaped.push(character),
        }
    }
    escaped
}

fn profile_xml(name: &str, network: &WifiNetwork, password: Option<&str>) -> String {
    let cipher = if network.cipher == DOT11_CIPHER_ALGO_TKIP.0 {
        "TKIP"
    } else {
        "AES"
    };
    let (auth, cipher) = match DOT11_AUTH_ALGORITHM(network.auth) {
        DOT11_AUTH_ALGO_WPA3_SAE => ("WPA3SAE", "AES"),
        DOT11_AUTH_ALGO_WPA_PSK => ("WPAPSK", cipher),
        DOT11_AUTH_ALGO_OWE => ("OWE", "AES"),
        _ if password.is_some() => ("WPA2PSK", cipher),
        _ => ("open", "none"),
    };
    let key = password.map_or_else(String::new, |password| {
        let kind = if is_raw_key(password) {
            "networkKey"
        } else {
            "passPhrase"
        };
        format!(
            "<sharedKey><keyType>{kind}</keyType><protected>false</protected>\
             <keyMaterial>{}</keyMaterial></sharedKey>",
            escape(password)
        )
    });
    let hex: String = network.ssid.iter().map(|b| format!("{b:02X}")).collect();
    // A network without a password is not joined again on its own.
    let mode = if password.is_some() { "auto" } else { "manual" };
    format!(
        "<?xml version=\"1.0\"?>\
         <WLANProfile xmlns=\"http://www.microsoft.com/networking/WLAN/profile/v1\">\
         <name>{}</name><SSIDConfig><SSID><hex>{hex}</hex></SSID></SSIDConfig>\
         <connectionType>ESS</connectionType><connectionMode>{mode}</connectionMode>\
         <MSM><security><authEncryption><authentication>{auth}</authentication>\
         <encryption>{cipher}</encryption><useOneX>false</useOneX></authEncryption>{key}\
         </security></MSM></WLANProfile>",
        escape(name)
    )
}

/* ----------------------------------------------------------------- Radios */

const KINDS: [RadioKind; 2] = [RadioKind::WiFi, RadioKind::Bluetooth];

/// The radios airplane mode turned off, to turn the same ones on again.
static RESTING: Mutex<Vec<RadioKind>> = Mutex::new(Vec::new());

struct Radios(Vec<(RadioKind, Radio, i64)>);

impl Radios {
    fn open(events: &Sender<Message>) -> Self {
        let _ = Radio::RequestAccessAsync().and_then(|operation| operation.join());
        let radios = Radio::GetRadiosAsync()
            .and_then(|operation| operation.join())
            .map(|radios| radios.into_iter().collect::<Vec<_>>())
            .unwrap_or_default();
        Self(
            radios
                .into_iter()
                .filter_map(|radio| {
                    let events = events.clone();
                    let token = radio
                        .StateChanged(&TypedEventHandler::new(move |_, _| {
                            let _ = events.send(Message::Changed);
                            Ok(())
                        }))
                        .ok()?;
                    Some((radio.Kind().ok()?, radio, token))
                })
                .collect(),
        )
    }

    fn is_on(&self, kind: RadioKind) -> Option<bool> {
        let mut found = self.0.iter().filter(|(k, _, _)| *k == kind).peekable();
        found.peek()?;
        Some(found.any(|(_, radio, _)| radio.State().is_ok_and(|state| state == RadioState::On)))
    }

    /// Whether Windows let us do it. Returns once the radio says so too: it
    /// can lag behind the answer.
    fn set(&self, kind: RadioKind, on: bool) -> bool {
        let state = if on { RadioState::On } else { RadioState::Off };
        let allowed = self
            .0
            .iter()
            .filter(|(k, _, _)| *k == kind)
            .all(|(_, radio, _)| {
                if radio.State().is_ok_and(|now| now == state) {
                    return true;
                }
                radio
                    .SetStateAsync(state)
                    .and_then(|operation| operation.join())
                    .is_ok_and(|status| status == RadioAccessStatus::Allowed)
            });
        for _ in 0..20 {
            if !allowed || self.is_on(kind).is_none_or(|now| now == on) {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        allowed
    }

    fn airplane(&self, on: bool) -> bool {
        let mut resting = RESTING.lock().unwrap_or_else(PoisonError::into_inner);
        let kinds: Vec<_> = if on {
            let active: Vec<_> = KINDS
                .into_iter()
                .filter(|&k| self.is_on(k) == Some(true))
                .collect();
            // Already on: what it turned off stays remembered.
            if !active.is_empty() || resting.is_empty() {
                resting.clone_from(&active);
            }
            active
        } else {
            let kinds = std::mem::take(&mut *resting);
            if kinds.is_empty() { KINDS.to_vec() } else { kinds }
        };
        // Try each one, even if Windows refuses the first.
        kinds.into_iter().fold(true, |ok, kind| self.set(kind, !on) && ok)
    }
}

impl Drop for Radios {
    fn drop(&mut self) {
        for (_, radio, token) in &self.0 {
            let _ = radio.RemoveStateChanged(*token);
        }
    }
}

fn connected_device(bluetooth: Option<bool>) -> Option<String> {
    if bluetooth != Some(true) {
        return None;
    }
    let find = || -> Result<Option<String>> {
        let filter = BluetoothDevice::GetDeviceSelectorFromConnectionStatus(
            BluetoothConnectionStatus::Connected,
        )?;
        let devices = DeviceInformation::FindAllAsyncAqsFilter(&filter)?.join()?;
        if devices.Size()? == 0 {
            return Ok(None);
        }
        Ok(Some(devices.GetAt(0)?.Name()?.to_string_lossy()))
    };
    find().ok().flatten().filter(|name| !name.is_empty())
}

/* ------------------------------------------------------------- Brightness */

/// A laptop's own screen, through the WMI classes its driver provides.
struct Screen {
    services: IWbemServices,
    /// Object path of the monitor's methods.
    path: BSTR,
    /// Signature of `WmiSetBrightness`.
    arguments: IWbemClassObject,
}

impl Screen {
    fn open() -> Result<Self> {
        // SAFETY: COM is initialized on this thread, and every output lives
        // through its call.
        unsafe {
            let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
            let empty = BSTR::new();
            let services = locator.ConnectServer(
                &BSTR::from("ROOT\\WMI"),
                &empty,
                &empty,
                &empty,
                0,
                &empty,
                None,
            )?;
            CoSetProxyBlanket(
                &services,
                RPC_C_AUTHN_WINNT,
                RPC_C_AUTHZ_NONE,
                PCWSTR::null(),
                RPC_C_AUTHN_LEVEL_CALL,
                RPC_C_IMP_LEVEL_IMPERSONATE,
                None,
                EOAC_NONE,
            )?;
            let methods = first(&services, "SELECT * FROM WmiMonitorBrightnessMethods")?;
            let mut path = VARIANT::default();
            methods.Get(w!("__PATH"), 0, &mut path, None, None)?;
            let inner = &path.Anonymous.Anonymous;
            if inner.vt != VT_BSTR {
                return Err(unavailable());
            }
            let path = BSTR::clone(&inner.Anonymous.bstrVal);
            let mut class = None;
            services.GetObject(
                &BSTR::from("WmiMonitorBrightnessMethods"),
                Default::default(),
                None,
                Some(&mut class),
                None,
            )?;
            let mut arguments = None;
            class.ok_or_else(unavailable)?.GetMethod(
                w!("WmiSetBrightness"),
                0,
                &mut arguments,
                std::ptr::null_mut(),
            )?;
            Ok(Self {
                services,
                path,
                arguments: arguments.ok_or_else(unavailable)?,
            })
        }
    }

    fn get(&self) -> Result<u8> {
        // SAFETY: The output lives through the call, and its type is checked
        // before the value is read.
        unsafe {
            let screen = first(
                &self.services,
                "SELECT CurrentBrightness FROM WmiMonitorBrightness",
            )?;
            let mut value = VARIANT::default();
            screen.Get(w!("CurrentBrightness"), 0, &mut value, None, None)?;
            let inner = &value.Anonymous.Anonymous;
            if inner.vt == VT_UI1 {
                Ok(inner.Anonymous.bVal.min(100))
            } else {
                Err(unavailable())
            }
        }
    }

    fn set(&self, percent: u8) -> Result<()> {
        // SAFETY: The values live through each call.
        unsafe {
            let input = self.arguments.SpawnInstance(0)?;
            input.Put(w!("Timeout"), 0, &VARIANT::from(0i32), 0)?;
            input.Put(w!("Brightness"), 0, &VARIANT::from(percent.min(100)), 0)?;
            self.services.ExecMethod(
                &self.path,
                &BSTR::from("WmiSetBrightness"),
                Default::default(),
                None,
                &input,
                None,
                None,
            )
        }
    }
}

fn unavailable() -> windows::core::Error {
    windows::core::Error::from_hresult(windows::Win32::Foundation::E_FAIL)
}

fn first(services: &IWbemServices, query: &str) -> Result<IWbemClassObject> {
    // SAFETY: The array and the count live through the call.
    unsafe {
        let found = services.ExecQuery(
            &BSTR::from("WQL"),
            &BSTR::from(query),
            WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
            None,
        )?;
        let mut objects = [None];
        let mut count = 0;
        found.Next(WBEM_INFINITE, &mut objects, &mut count).ok()?;
        let [object] = objects;
        object.ok_or_else(unavailable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn network(name: &str, bars: u8, profile: Option<&str>) -> WifiNetwork {
        WifiNetwork {
            ssid: name.as_bytes().to_vec(),
            name: name.into(),
            bars,
            quality: u32::from(bars) * 25,
            security: Security::Password,
            profile: profile.map(Into::into),
            connected: false,
            auth: DOT11_AUTH_ALGO_RSNA_PSK.0,
            cipher: DOT11_CIPHER_ALGO_CCMP.0,
        }
    }

    #[test]
    fn a_saved_network_is_listed_once_and_first() {
        let list = merge(
            [
                network("Kafe", 4, None),
                network("Uy", 1, None),
                network("Uy", 2, Some("Uy")),
                network("Bozor", 4, None),
            ]
            .into_iter(),
        );
        let names: Vec<_> = list.iter().map(|n| (n.name.as_str(), n.bars)).collect();
        assert_eq!(names, [("Uy", 2), ("Bozor", 4), ("Kafe", 4)]);
        assert_eq!(list[0].profile.as_deref(), Some("Uy"));
    }

    #[test]
    fn password_rules_follow_wpa() {
        assert!(!valid_password("1234567"));
        assert!(valid_password("12345678"));
        assert!(valid_password(&"a".repeat(63)));
        assert!(valid_password(&"a".repeat(64)));
        assert!(!valid_password(&"z".repeat(64)));
        assert!(!valid_password("paroл1234"));
    }

    #[test]
    fn profile_escapes_what_the_user_typed() {
        let xml = profile_xml("A&B", &network("A&B", 4, None), Some("<p>&\"'12"));
        assert!(xml.contains("<name>A&amp;B</name>"));
        assert!(xml.contains("<hex>412642</hex>"));
        assert!(xml.contains("<keyMaterial>&lt;p&gt;&amp;&quot;&apos;12</keyMaterial>"));
        assert!(xml.contains("<authentication>WPA2PSK</authentication>"));
        let mut open = network("Uy", 4, None);
        open.security = Security::Open;
        open.auth = DOT11_AUTH_ALGO_80211_OPEN.0;
        let xml = profile_xml("Uy", &open, None);
        assert!(xml.contains("<authentication>open</authentication><encryption>none</encryption>"));
        assert!(!xml.contains("sharedKey"));
    }

    #[test]
    fn a_pressed_radio_shows_at_once_and_a_missing_one_never() {
        let mut wanted = Wanted::default();
        wanted.want(&Command::Wifi(false));
        wanted.want(&Command::Bluetooth(true));
        let mut state = Snapshot {
            wifi: Some(true),
            networks: vec![network("Uy", 4, None)],
            ..Snapshot::default()
        };
        state = state.expecting(&wanted);
        assert_eq!((state.wifi, state.bluetooth), (Some(false), None));
        assert!(state.networks.is_empty());
        // Pressed again before it is done: the last press counts.
        wanted.want(&Command::Wifi(true));
        assert_eq!(state.expecting(&wanted).wifi, Some(true));
    }

    #[test]
    fn many_quick_presses_switch_once() {
        let queue = (1..=7)
            .map(|n| Message::Do(Command::Wifi(n % 2 == 0), n))
            .chain([
                Message::Changed,
                Message::Do(Command::Bluetooth(true), 8),
                Message::Do(Command::Scan, 9),
            ])
            .collect();
        let kept = only_last(queue);
        assert!(matches!(
            kept[..],
            [
                Message::Do(Command::Wifi(false), 7),
                Message::Changed,
                Message::Do(Command::Bluetooth(true), 8),
                Message::Do(Command::Scan, 9),
            ]
        ));
    }

    /// Windows itself judges the profile. It is written under a name no
    /// network has, never connected to, and deleted at once.
    #[test]
    #[ignore = "writes and deletes a Wi-Fi profile on this PC"]
    fn windows_accepts_our_profiles() {
        let (sender, _receiver) = mpsc::channel();
        let Some(wlan) = Wlan::open(&sender) else {
            return;
        };
        for (auth, password) in [
            (DOT11_AUTH_ALGO_RSNA_PSK, Some("a<b>&\"'c 1234")),
            (DOT11_AUTH_ALGO_WPA3_SAE, Some("12345678")),
            (DOT11_AUTH_ALGO_80211_OPEN, None),
        ] {
            let name = "Veluna-sinov-7f3b";
            assert_eq!(wlan.profile(name), None);
            let mut sample = network(name, 4, None);
            sample.auth = auth.0;
            let wrote = wlan.write_profile(&profile_xml(name, &sample, password));
            let saved = wlan.profile(name);
            wlan.undo_profile(name, None);
            assert_eq!(wrote, Ok(()), "{auth:?}");
            assert!(saved.is_some());
            assert_eq!(wlan.profile(name), None);
        }
    }

    /// Reads this PC and sets the brightness it already has.
    #[test]
    #[ignore = "needs a laptop screen and its radios"]
    fn reads_this_computer() {
        let controls = QuickControls::start(0, 0).expect("thread");
        let since = Instant::now();
        while !controls.snapshot().ready && since.elapsed() < Duration::from_secs(15) {
            std::thread::sleep(Duration::from_millis(50));
        }
        let state = controls.snapshot();
        eprintln!(
            "ready in {:?}: wifi {:?}, bluetooth {:?}, device {}, {} networks, connected {}, brightness {:?}",
            since.elapsed(),
            state.wifi,
            state.bluetooth,
            state.device.is_some(),
            state.networks.len(),
            state.current().is_some(),
            state.brightness,
        );
        assert!(state.ready);
        if let Some(level) = state.brightness {
            controls.send(Command::Brightness(level));
            std::thread::sleep(Duration::from_millis(500));
            assert_eq!(controls.snapshot().brightness, Some(level));
        }
    }
}
