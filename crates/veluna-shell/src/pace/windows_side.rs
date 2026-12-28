//! What [`super`] asks of Windows, and does to it.

use std::{
    collections::{HashMap, HashSet},
    ffi::c_void,
    mem::{offset_of, size_of},
    path::PathBuf,
    time::{Duration, Instant},
};

use windows::{
    Wdk::System::{
        SystemInformation::{NtQuerySystemInformation, SystemProcessInformation},
        Threading::{NtQueryInformationProcess, PROCESSINFOCLASS},
    },
    Win32::{
        Foundation::{CloseHandle, FILETIME, HANDLE, HWND, LPARAM, POINT, RECT, UNICODE_STRING},
        Media::Audio::{
            AudioSessionStateActive, IAudioSessionControl2, IAudioSessionManager2,
            IMMDeviceEnumerator, MMDeviceEnumerator, eConsole, eRender,
        },
        System::{
            Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx},
            Memory::SetProcessWorkingSetSizeEx,
            SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
            Threading::*,
        },
        UI::WindowsAndMessaging::*,
    },
    core::{BOOL, Interface},
};

use super::mind::{Hold, Role, Seen, Whole};

/* ------------------------------------------------------------------ Eyes */

/// `SYSTEM_PROCESS_INFORMATION`, whose useful fields the headers leave out.
/// Its threads follow it.
#[repr(C)]
struct RawProcess {
    next: u32,
    threads: u32,
    private_working_set: i64,
    hard_faults: u32,
    threads_most: u32,
    cycles: u64,
    created: i64,
    user: i64,
    kernel: i64,
    image: UNICODE_STRING,
    base_priority: i32,
    id: usize,
    parent: usize,
    handles: u32,
    session: u32,
    key: usize,
    virtual_most: usize,
    virtual_size: usize,
    faults: u32,
    working_set_most: usize,
    working_set: usize,
    pools: [usize; 4],
    pagefile: usize,
    pagefile_most: usize,
    private_pages: usize,
    operations: [i64; 3],
    read: i64,
    written: i64,
    other: i64,
}

#[repr(C)]
struct RawThread {
    times: [i64; 3],
    wait_time: u32,
    start: usize,
    client: [usize; 2],
    priority: i32,
    base_priority: i32,
    switches: u32,
    state: u32,
    reason: u32,
}

const _: () = {
    assert!(size_of::<RawProcess>() == 256 && size_of::<RawThread>() == 80);
    assert!(offset_of!(RawProcess, id) == 80 && offset_of!(RawProcess, read) == 232);
    assert!(offset_of!(RawThread, state) == 68);
};

/// `KTHREAD_STATE`: ready to run, and on its way to a processor.
const READY: u32 = 1;
const DEFERRED: u32 = 7;
const WAITING: u32 = 5;
/// `KWAIT_REASON`: a page on its way from the disk.
const PAGE_IN: [u32; 2] = [2, 9];

struct Process {
    created: u64,
    parent: u32,
    session: u32,
    name: String,
    times: i64,
    disk: i64,
    faults: u32,
    memory: usize,
    waiting: u32,
    paging: u32,
}

/// Every process at one moment.
pub(super) struct Look {
    pub(super) at: Instant,
    all: HashMap<u32, Process>,
    idle: i64,
}

pub(super) fn look() -> Option<Look> {
    // Read in units of 8 bytes, for the alignment of what is in it.
    let mut buffer: Vec<u64> = vec![0; 64 * 1024];
    let mut needed = 0u32;
    for _ in 0..4 {
        // SAFETY: Windows writes no more than the buffer's size.
        let status = unsafe {
            NtQuerySystemInformation(
                SystemProcessInformation,
                buffer.as_mut_ptr().cast::<c_void>(),
                (buffer.len() * 8) as u32,
                &mut needed,
            )
        };
        if status.is_ok() {
            break;
        }
        if needed == 0 {
            return None;
        }
        buffer.resize(needed as usize / 8 + 16 * 1024, 0);
        needed = 0;
    }
    if needed == 0 {
        return None;
    }
    let at = Instant::now();
    let (mut all, mut idle) = (HashMap::new(), 0);
    let base = buffer.as_ptr().cast::<u8>();
    let end = needed as usize;
    let mut offset = 0;
    while offset + size_of::<RawProcess>() <= end {
        // SAFETY: Inside what Windows wrote, aligned to 8 as it lays it out;
        // names point into the same buffer.
        unsafe {
            let raw = &*base.add(offset).cast::<RawProcess>();
            let first = offset + size_of::<RawProcess>();
            let fits = (end - first) / size_of::<RawThread>();
            let threads = std::slice::from_raw_parts(
                base.add(first).cast::<RawThread>(),
                (raw.threads as usize).min(fits),
            );
            let times = raw.user + raw.kernel;
            if raw.id == 0 {
                idle = times;
            } else {
                let count = |wanted: &dyn Fn(&RawThread) -> bool| {
                    threads.iter().filter(|thread| wanted(thread)).count() as u32
                };
                let name = if raw.image.Buffer.is_null() {
                    String::new()
                } else {
                    let letters = std::slice::from_raw_parts(
                        raw.image.Buffer.0,
                        usize::from(raw.image.Length) / 2,
                    );
                    String::from_utf16_lossy(letters).to_lowercase()
                };
                all.insert(
                    raw.id as u32,
                    Process {
                        created: raw.created as u64,
                        parent: raw.parent as u32,
                        session: raw.session,
                        name,
                        times,
                        disk: raw.read + raw.written,
                        faults: raw.hard_faults,
                        memory: raw.working_set,
                        waiting: count(&|t| matches!(t.state, READY | DEFERRED)),
                        paging: count(&|t| t.state == WAITING && PAGE_IN.contains(&t.reason)),
                    },
                );
            }
            if raw.next == 0 {
                break;
            }
            offset += raw.next as usize;
        }
    }
    Some(Look { at, all, idle })
}

impl Look {
    /// What happened between `last` and this look.
    pub(super) fn since(&self, last: &Self, scene: &Scene) -> (Whole, Vec<Seen>) {
        let seconds = (self.at - last.at).as_secs_f32().max(0.05);
        let cores = std::thread::available_parallelism().map_or(1, usize::from) as f32;
        // In units of 100 ns.
        let room = seconds * cores * 10_000_000.0;
        let share = |now: i64, before: i64| ((now - before).max(0) as f32 / room).min(1.0);
        let mut status = MEMORYSTATUSEX {
            dwLength: size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        // SAFETY: Fills in a structure of ours whose size is set.
        let known = unsafe { GlobalMemoryStatusEx(&mut status) }.is_ok();
        let total = status.ullTotalPhys.max(1) as f32;
        let whole = Whole {
            busy: 1.0 - share(self.idle, last.idle),
            free: if known {
                status.ullAvailPhys as f32 / total
            } else {
                1.0
            },
        };
        let all = self
            .all
            .iter()
            .filter_map(|(&id, process)| {
                let before = last.all.get(&id).filter(|b| b.created == process.created)?;
                Some(Seen {
                    id: (id, process.created),
                    name: process.name.clone(),
                    role: scene.role(id),
                    cpu: share(process.times, before.times),
                    disk: (process.disk - before.disk).max(0) as f32 / seconds,
                    memory: process.memory as f32 / total,
                    faults: process.faults.wrapping_sub(before.faults) as f32 / seconds,
                    waiting: process.waiting,
                    paging: process.paging,
                })
            })
            .collect();
        (whole, all)
    }
}

/// Parts of Windows and of Veluna, and programs that record the screen: what
/// they do is in front even if their window is not.
const SPARED: [&str; 34] = [
    "applicationframehost.exe",
    "audiodg.exe",
    "conhost.exe",
    "consent.exe",
    "csrss.exe",
    "ctfmon.exe",
    "dwm.exe",
    "explorer.exe",
    "fontdrvhost.exe",
    "lockapp.exe",
    "logonui.exe",
    "lsass.exe",
    "nvcontainer.exe",
    "obs32.exe",
    "obs64.exe",
    "openconsole.exe",
    "osk.exe",
    "rundll32.exe",
    "screenclippinghost.exe",
    "searchapp.exe",
    "searchhost.exe",
    "services.exe",
    "shellexperiencehost.exe",
    "sihost.exe",
    "smss.exe",
    "startmenuexperiencehost.exe",
    "svchost.exe",
    "system",
    "tabtip.exe",
    "taskhostw.exe",
    "taskmgr.exe",
    "textinputhost.exe",
    "wininit.exe",
    "winlogon.exe",
];

/// What each process is to the user now.
#[derive(Default)]
pub(super) struct Scene {
    roles: HashMap<u32, Role>,
    pub(super) front_name: String,
}

impl Scene {
    pub(super) fn role(&self, id: u32) -> Role {
        self.roles.get(&id).copied().unwrap_or(Role::Spared)
    }
}

struct Windows {
    all: HashSet<u32>,
    seen: HashSet<u32>,
}

/// Which processes have windows, and which of those can be seen.
fn windows() -> Windows {
    unsafe extern "system" fn visit(window: HWND, found: LPARAM) -> BOOL {
        // SAFETY: `found` is the caller's variable, for the call; the rest are
        // read-only questions about a window.
        unsafe {
            let found = &mut *(found.0 as *mut Windows);
            if IsWindowVisible(window).as_bool() {
                let mut id = 0;
                GetWindowThreadProcessId(window, Some(&raw mut id));
                let mut rect = RECT::default();
                if GetWindowRect(window, &mut rect).is_ok() && rect.right - rect.left > 40 {
                    found.all.insert(id);
                    let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
                    // Its middle and near its corners.
                    let spots = [(2, 2), (1, 1), (3, 1), (1, 3), (3, 3)];
                    let shown = !IsIconic(window).as_bool()
                        && spots.iter().any(|(x, y)| {
                            let at = POINT {
                                x: rect.left + w * x / 4,
                                y: rect.top + h * y / 4,
                            };
                            GetAncestor(WindowFromPoint(at), GA_ROOT) == window
                        });
                    if shown {
                        found.seen.insert(id);
                    }
                }
            }
        }
        BOOL(1)
    }
    let mut found = Windows {
        all: HashSet::new(),
        seen: HashSet::new(),
    };
    // SAFETY: `found` outlives the call.
    unsafe {
        let _ = EnumWindows(Some(visit), LPARAM((&raw mut found) as isize));
    }
    found
}

/// Processes whose sound is playing.
fn heard() -> HashSet<u32> {
    let mut found = HashSet::new();
    // SAFETY: Plain COM use on this thread; everything is released on return.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let sessions =
            CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .and_then(|all| all.GetDefaultAudioEndpoint(eRender, eConsole))
                .and_then(|device| device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None))
                .and_then(|manager| manager.GetSessionEnumerator());
        if let Ok(sessions) = sessions {
            for index in 0..sessions.GetCount().unwrap_or(0) {
                if let Ok(session) = sessions.GetSession(index)
                    && session
                        .GetState()
                        .is_ok_and(|state| state == AudioSessionStateActive)
                    && let Ok(session) = session.cast::<IAudioSessionControl2>()
                    && let Ok(id) = session.GetProcessId()
                {
                    found.insert(id);
                }
            }
        }
    }
    found
}

/// The process of the window in front. A Store app's window belongs to its
/// frame, and the app itself is inside.
fn front(look: &Look) -> u32 {
    unsafe extern "system" fn visit(window: HWND, found: LPARAM) -> BOOL {
        // SAFETY: `found` is the caller's variable, for the call.
        unsafe {
            let found = &mut *(found.0 as *mut (u32, u32));
            let mut id = 0;
            GetWindowThreadProcessId(window, Some(&raw mut id));
            if id != found.0 {
                found.1 = id;
            }
            BOOL(i32::from(found.1 == 0))
        }
    }
    // SAFETY: Read-only questions about the window in front.
    unsafe {
        let window = GetForegroundWindow();
        let mut id = 0;
        GetWindowThreadProcessId(window, Some(&raw mut id));
        if look
            .all
            .get(&id)
            .is_some_and(|p| p.name == "applicationframehost.exe")
        {
            let mut inside = (id, 0);
            let _ = EnumChildWindows(
                Some(window),
                Some(visit),
                LPARAM((&raw mut inside) as isize),
            );
            if inside.1 != 0 {
                return inside.1;
            }
        }
        id
    }
}

/// Sorts all processes.
pub(super) fn scene(look: &Look, front_id: Option<u32>) -> Scene {
    let own = std::process::id();
    let front_id = front_id.unwrap_or_else(|| front(look));
    let front_name = look
        .all
        .get(&front_id)
        .map(|p| p.name.clone())
        .unwrap_or_default();
    let session = look.all.get(&own).map_or(0, |p| p.session);
    let windows = windows();
    let mut spared = heard();
    let listening = crate::status::listening();
    spared.extend(
        look.all
            .iter()
            .filter(|(_, p)| listening.contains(&p.name))
            .map(|(&id, _)| id),
    );

    // From a process up through the ones that started it, itself first. A
    // parent that ended may have left its number to a younger process.
    let line = |id: u32| {
        std::iter::successors(Some(id), |&id| {
            let process = look.all.get(&id)?;
            let parent = look.all.get(&process.parent)?;
            (parent.created <= process.created
                && (process.parent == front_id
                    || !SPARED.contains(&parent.name.as_str())
                        && !parent.name.starts_with("veluna")))
            .then_some(process.parent)
        })
        .take(24)
    };
    // An app of many processes is one: the topmost of the same name.
    let head = |id: u32| {
        let name = look.all.get(&id).map_or("", |p| p.name.as_str());
        line(id)
            .take_while(|up| look.all.get(up).is_some_and(|p| p.name == name))
            .last()
            .unwrap_or(id)
    };
    let front_head = head(front_id);
    let seen: HashSet<u32> = windows.seen.iter().map(|&id| head(id)).collect();
    let hidden: HashSet<u32> = windows.all.iter().map(|&id| head(id)).collect();
    let loud: HashSet<u32> = spared.iter().map(|&id| head(id)).collect();

    let roles = look
        .all
        .iter()
        .map(|(&id, process)| {
            let ours = head(id);
            let role = if id == front_id || line(id).any(|up| up == front_head) {
                Role::Front
            } else if id == own
                || process.session != session
                || process.name.is_empty()
                || process.name.starts_with("veluna")
                || SPARED.contains(&process.name.as_str())
                || loud.contains(&ours)
            {
                Role::Spared
            } else if seen.contains(&ours) {
                Role::Seen
            } else if hidden.contains(&ours) {
                Role::Hidden
            } else {
                Role::Quiet
            };
            (id, role)
        })
        .collect();
    Scene { roles, front_name }
}

/* ----------------------------------------------------------------- Hands */

/// `ProcessIoPriority` and its values.
const IO_PRIORITY: PROCESSINFOCLASS = PROCESSINFOCLASS(33);
const IO_VERY_LOW: u32 = 0;
const IO_LOW: u32 = 1;
const IO_NORMAL: u32 = 2;

// Not in the headers' metadata.
windows_core::link!("ntdll.dll" "system" fn NtSetInformationProcess(process: HANDLE, class: PROCESSINFOCLASS, data: *const c_void, size: u32) -> windows::Win32::Foundation::NTSTATUS);

/// What is set on a process.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Setting {
    class: PROCESS_CREATION_FLAGS,
    /// The efficiency mode: which parts are decided, and how.
    throttle: (u32, u32),
    memory: u32,
    io: u32,
}

impl Setting {
    /// As Windows starts every program.
    const PLAIN: Self = Self {
        class: NORMAL_PRIORITY_CLASS,
        throttle: (0, 0),
        memory: MEMORY_PRIORITY_NORMAL.0,
        io: IO_NORMAL,
    };

    fn of(hold: Hold, own: Self) -> Self {
        const SLOW: (u32, u32) = (
            PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
            PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        );
        match hold {
            Hold::Free => own,
            Hold::Soft => Self {
                throttle: SLOW,
                memory: MEMORY_PRIORITY_BELOW_NORMAL.0.min(own.memory),
                ..own
            },
            Hold::Low => Self {
                class: BELOW_NORMAL_PRIORITY_CLASS,
                throttle: SLOW,
                memory: MEMORY_PRIORITY_LOW.0.min(own.memory),
                io: IO_LOW.min(own.io),
            },
            Hold::Last => Self {
                class: IDLE_PRIORITY_CLASS,
                throttle: SLOW,
                memory: MEMORY_PRIORITY_VERY_LOW.0.min(own.memory),
                io: IO_VERY_LOW,
            },
        }
    }

    fn read(process: HANDLE) -> Self {
        let mut throttle = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ..Default::default()
        };
        let mut memory = MEMORY_PRIORITY_INFORMATION {
            MemoryPriority: MEMORY_PRIORITY_NORMAL,
        };
        let mut io = IO_NORMAL;
        // SAFETY: Each call fills in a structure of ours of the size given.
        unsafe {
            let _ = GetProcessInformation(
                process,
                ProcessPowerThrottling,
                (&raw mut throttle).cast(),
                size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
            );
            let _ = GetProcessInformation(
                process,
                ProcessMemoryPriority,
                (&raw mut memory).cast(),
                size_of::<MEMORY_PRIORITY_INFORMATION>() as u32,
            );
            let _ = NtQueryInformationProcess(
                process,
                IO_PRIORITY,
                (&raw mut io).cast(),
                size_of::<u32>() as u32,
                std::ptr::null_mut(),
            );
            Self {
                class: PROCESS_CREATION_FLAGS(GetPriorityClass(process)),
                throttle: (throttle.ControlMask, throttle.StateMask),
                memory: memory.MemoryPriority.0,
                io,
            }
        }
    }

    /// Sets what differs from `from`, the setting it has now.
    fn write(self, process: HANDLE, from: Self) {
        // SAFETY: Each call reads a structure of ours of the size given; one
        // that is refused changes nothing.
        unsafe {
            if self.class != from.class {
                let _ = SetPriorityClass(process, self.class);
            }
            if self.throttle != from.throttle {
                let state = PROCESS_POWER_THROTTLING_STATE {
                    Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
                    ControlMask: self.throttle.0,
                    StateMask: self.throttle.1,
                };
                let _ = SetProcessInformation(
                    process,
                    ProcessPowerThrottling,
                    (&raw const state).cast(),
                    size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
                );
            }
            if self.memory != from.memory {
                let state = MEMORY_PRIORITY_INFORMATION {
                    MemoryPriority: MEMORY_PRIORITY(self.memory),
                };
                let _ = SetProcessInformation(
                    process,
                    ProcessMemoryPriority,
                    (&raw const state).cast(),
                    size_of::<MEMORY_PRIORITY_INFORMATION>() as u32,
                );
            }
            if self.io != from.io {
                let _ = NtSetInformationProcess(
                    process,
                    IO_PRIORITY,
                    (&raw const self.io).cast(),
                    size_of::<u32>() as u32,
                );
            }
        }
    }
}

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: Opened below, closed once.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Opens process `id` if it is still the one created at that time.
fn open(id: (u32, u64), extra: PROCESS_ACCESS_RIGHTS) -> Option<Handle> {
    // SAFETY: The handle is closed with its owner; the times are ours.
    unsafe {
        let access = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_INFORMATION | extra;
        let process = Handle(OpenProcess(access, false, id.0).ok()?);
        let mut times = [FILETIME::default(); 4];
        let [created, exit, kernel, user] = &mut times;
        GetProcessTimes(process.0, created, exit, kernel, user).ok()?;
        let made = (u64::from(times[0].dwHighDateTime) << 32) | u64::from(times[0].dwLowDateTime);
        (made == id.1).then_some(process)
    }
}

struct Held {
    process: Handle,
    /// As it was, and as it was left.
    own: Setting,
    set: Setting,
}

/// What is held, with what each process had before.
#[derive(Default)]
pub(super) struct Hands {
    held: HashMap<(u32, u64), Held>,
    /// What was set lately and on whom: a program started then began with it.
    lately: Vec<(u32, Setting, Setting, Instant)>,
    changed: bool,
}

impl Hands {
    pub(super) fn held(&self) -> Vec<(u32, u64)> {
        self.held.keys().copied().collect()
    }

    #[expect(clippy::map_entry, reason = "it is written down between the two")]
    pub(super) fn hold(&mut self, id: (u32, u64), hold: Hold) {
        if hold == Hold::Free {
            if let Some(held) = self.held.remove(&id) {
                held.release();
                self.changed = true;
            }
            return;
        }
        if !self.held.contains_key(&id) {
            let Some(process) = open(id, PROCESS_ACCESS_RIGHTS(0)) else {
                return;
            };
            let own = Setting::read(process.0);
            // Someone has already decided about this one.
            if own.class != NORMAL_PRIORITY_CLASS {
                return;
            }
            self.held.insert(
                id,
                Held {
                    process,
                    own,
                    set: own,
                },
            );
            self.changed = true;
            // Written down before anything is done.
            self.write_down();
        }
        if let Some(held) = self.held.get_mut(&id) {
            let next = Setting::of(hold, held.own);
            next.write(held.process.0, held.set);
            held.set = next;
            self.lately.push((id.0, held.own, next, Instant::now()));
        }
    }

    /// A program begins with the priority of the one that starts it, and would
    /// keep a borrowed one for good. Gives new ones, which `last` did not
    /// have, what their parent had of its own.
    pub(super) fn free_children(&mut self, look: &Look, last: &Look) {
        let now = Instant::now();
        let held = &self.held;
        self.lately.retain(|(id, _, _, at)| {
            held.keys().any(|key| key.0 == *id) || now - *at < Duration::from_secs(8)
        });
        if self.lately.is_empty() {
            return;
        }
        for (&id, process) in &look.all {
            let known = last
                .all
                .get(&id)
                .is_some_and(|p| p.created == process.created);
            if known || !self.lately.iter().any(|entry| entry.0 == process.parent) {
                continue;
            }
            let Some(child) = open((id, process.created), PROCESS_ACCESS_RIGHTS(0)) else {
                continue;
            };
            for (parent, own, set, _) in &self.lately {
                if *parent == process.parent {
                    give_back(child.0, *own, *set);
                }
            }
        }
    }

    /// Leaves word of what is held, for [`restore`].
    pub(super) fn write_down(&mut self) {
        if !std::mem::take(&mut self.changed) {
            return;
        }
        let Some(path) = journal() else { return };
        if self.held.is_empty() {
            let _ = std::fs::remove_file(path);
            return;
        }
        let lines: Vec<String> = self
            .held
            .iter()
            .map(|((id, made), held)| {
                format!(
                    "{id} {made} {} {} {} {}",
                    held.own.throttle.0, held.own.throttle.1, held.own.memory, held.own.io
                )
            })
            .collect();
        if let Some(folder) = path.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        let _ = std::fs::write(path, lines.join("\n"));
    }
}

impl Held {
    fn release(&self) {
        give_back(self.process.0, self.own, self.set);
    }
}

/// Gives back what is still as it was `set`; what the program itself has
/// changed since is its own business.
fn give_back(process: HANDLE, own: Setting, set: Setting) {
    let now = Setting::read(process);
    let mut back = now;
    if now.class == set.class {
        back.class = own.class;
    }
    if now.throttle == set.throttle {
        back.throttle = own.throttle;
    }
    if now.memory == set.memory {
        back.memory = own.memory;
    }
    if now.io == set.io {
        back.io = own.io;
    }
    back.write(process, now);
}

impl Drop for Hands {
    fn drop(&mut self) {
        for (_, held) in self.held.drain() {
            held.release();
        }
        self.changed = true;
        self.write_down();
    }
}

fn journal() -> Option<PathBuf> {
    let folder = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Veluna");
    Some(folder.join(if cfg!(test) {
        "pace-test.txt"
    } else {
        "pace.txt"
    }))
}

/// See [`super::restore`].
pub(super) fn restore() {
    let Some(path) = journal() else { return };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return;
    };
    for line in text.lines() {
        let mut parts = line.split(' ').map(str::parse::<u64>);
        let mut next = || parts.next().and_then(Result::ok);
        let (Some(id), Some(made)) = (next(), next()) else {
            continue;
        };
        let rest = [next(), next(), next(), next()].map(|value| value.map(|value| value as u32));
        let [Some(mask), Some(state), Some(memory), Some(io)] = rest else {
            continue;
        };
        if let Some(process) = open((id as u32, made), PROCESS_ACCESS_RIGHTS(0)) {
            let own = Setting {
                throttle: (mask, state),
                memory,
                io,
                ..Setting::PLAIN
            };
            own.write(process.0, Setting::read(process.0));
        }
    }
    let _ = std::fs::remove_file(path);
}

/// Moves a process's memory to Windows' waiting list.
pub(super) fn trim(id: (u32, u64)) {
    if let Some(process) = open(id, PROCESS_SET_QUOTA) {
        // SAFETY: Two times the largest value asks for exactly this.
        unsafe {
            let _ = SetProcessWorkingSetSizeEx(
                process.0,
                usize::MAX,
                usize::MAX,
                windows::Win32::System::Memory::SETPROCESSWORKINGSETSIZEEX_FLAGS(0),
            );
        }
    }
}

/// As a program the user starts. GitHub's machine starts everything lower,
/// and what a program starts begins as it is itself.
#[cfg(test)]
pub(super) fn be_plain() {
    // SAFETY: This process's own handle, which needs no closing.
    let own = unsafe { GetCurrentProcess() };
    Setting::PLAIN.write(own, Setting::read(own));
    assert_eq!(Setting::read(own), Setting::PLAIN);
}

#[cfg(test)]
pub(super) fn find(name: &str) -> Option<(u32, u64)> {
    let look = look()?;
    let (id, process) = look.all.iter().find(|(_, p)| p.name == name)?;
    Some((*id, process.created))
}

#[cfg(test)]
pub(super) fn settings(id: (u32, u64)) -> Option<impl PartialEq + std::fmt::Debug> {
    open(id, PROCESS_ACCESS_RIGHTS(0)).map(|process| Setting::read(process.0))
}
