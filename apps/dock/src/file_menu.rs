//! The menu of a right-click on desktop icons, in Veluna's glass.
//!
//! What it offers comes from Explorer and from other programs' shell
//! extensions, which only run in a helper process (`--file-menu`). Starting
//! one takes over a second, so one stands by, asleep, and reads the selected
//! icons' rows from the moment the button goes down. A helper that ran a row
//! belongs to that row and leaves with it; the next one takes its place.

use std::{
    env,
    io::{BufRead, BufReader, Write},
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        Mutex, OnceLock,
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use veluna_shell::file_menu::{Menu, Row};
use windows::Win32::{
    Foundation::{HWND, LPARAM, POINT, WPARAM},
    System::{
        Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx},
        Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SEM_NOOPENFILEERRORBOX, SetErrorMode},
        Threading::GetCurrentThreadId,
    },
    UI::WindowsAndMessaging::{
        AllowSetForegroundWindow, DispatchMessageW, GetMessageW, KillTimer, MSG, PM_NOREMOVE,
        PeekMessageW, PostMessageW, PostThreadMessageW, SetTimer, TranslateMessage, WM_APP,
        WM_TIMER,
    },
};

mod rows;
pub use rows::{Choice, rows};

pub const FLAG: &str = "--file-menu";
/// Posted to the dock's window once [`take_ready`] has something to show.
pub const READY: u32 = WM_APP + 135;
/// How long the menu waits for the helper before it opens with the rows every
/// file has.
const PATIENCE: Duration = Duration::from_millis(900);
/// The first helper starts when signing in has calmed down.
const FIRST_START: Duration = Duration::from_secs(20);
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// Marks the helper's own lines: extensions may write there too.
const MARK: &str = "veluna-rows:";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Order {
    /// Loads what the menus of this computer load.
    Warm,
    /// Reads the menu of the icons selected on the desktop.
    Read,
    /// Runs a row of the last menu, 0 for what a double click does.
    Run(u32, (i32, i32)),
}

/* ------------------------------------------------------------ The dock */

enum Event {
    Start(HWND),
    Pressed(HWND),
    Released(HWND, POINT),
    Run(u32, POINT),
    /// From helper number `.0`; `None` once it is gone.
    Rows(u32, Option<Vec<Row>>),
}

/// A menu to show: its place, and its rows unless the helper was too slow.
pub struct Ready {
    pub at: POINT,
    pub rows: Option<Vec<Row>>,
}

static SHOWN: Mutex<Option<Ready>> = Mutex::new(None);

pub fn take_ready() -> Option<Ready> {
    SHOWN.lock().ok()?.take()
}

fn tell(event: Event) {
    static EVENTS: OnceLock<Sender<Event>> = OnceLock::new();
    let events = EVENTS.get_or_init(|| {
        let (send, receive) = channel();
        let back = send.clone();
        let _ = thread::Builder::new()
            .name("file menu".into())
            .spawn(move || Watcher::new(back).run(&receive));
        send
    });
    let _ = events.send(event);
}

// Window handles are plain numbers here: only ever posted to.
unsafe impl Send for Event {}

/// The desktop's right-click is the dock's: a helper may stand by.
pub fn start(dock: HWND) {
    tell(Event::Start(dock));
}

/// The button went down on an icon, which is selected now.
pub fn pressed(dock: HWND) {
    tell(Event::Pressed(dock));
}

/// The button came up: the menu opens here.
pub fn released(dock: HWND, at: POINT) {
    tell(Event::Released(dock, at));
}

/// Runs a row of the menu read last.
pub fn run(id: u32, at: POINT) {
    tell(Event::Run(id, at));
}

struct Helper {
    number: u32,
    child: Child,
    orders: ChildStdin,
}

impl Helper {
    fn start(number: u32, events: Sender<Event>) -> Result<Self> {
        let mut child = Command::new(env::current_exe()?)
            .arg(FLAG)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .context("could not start the file menu's helper")?;
        let orders = child.stdin.take().context("no pipe to the helper")?;
        let answers = child.stdout.take().context("no pipe from the helper")?;
        thread::Builder::new()
            .name("file menu answers".into())
            .spawn(move || {
                // Another program's extension may write in any encoding.
                for line in BufReader::new(answers).split(b'\n').map_while(Result::ok) {
                    let rows = std::str::from_utf8(&line)
                        .ok()
                        .and_then(|line| line.trim().strip_prefix(MARK))
                        .and_then(|line| serde_json::from_str(line).ok());
                    if let Some(rows) = rows {
                        let _ = events.send(Event::Rows(number, Some(rows)));
                    }
                }
                let _ = events.send(Event::Rows(number, None));
            })?;
        Ok(Self {
            number,
            child,
            orders,
        })
    }

    fn order(&mut self, order: &Order) -> bool {
        let Ok(mut line) = serde_json::to_vec(order) else {
            return false;
        };
        line.push(b'\n');
        self.orders.write_all(&line).is_ok() && self.orders.flush().is_ok()
    }
}

struct Watcher {
    events: Sender<Event>,
    dock: HWND,
    helper: Option<Helper>,
    started: u32,
    /// A menu is being read; `rows` is the answer once it is here.
    asked: bool,
    rows: Option<Vec<Row>>,
    /// The button is up, and the menu is to open here by then.
    waiting: Option<(POINT, Instant)>,
    /// When the next helper starts on its own.
    start_at: Option<Instant>,
}

impl Watcher {
    fn new(events: Sender<Event>) -> Self {
        Self {
            events,
            dock: HWND::default(),
            helper: None,
            started: 0,
            asked: false,
            rows: None,
            waiting: None,
            start_at: None,
        }
    }

    fn run(mut self, events: &Receiver<Event>) {
        loop {
            let next = [self.waiting.map(|(_, until)| until), self.start_at]
                .into_iter()
                .flatten()
                .min();
            let event = match next {
                Some(until) => events.recv_timeout(until.saturating_duration_since(Instant::now())),
                None => events.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match event {
                Ok(event) => self.on(event),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            let now = Instant::now();
            if self.waiting.is_some_and(|(_, until)| now >= until) {
                veluna_shell::log::line("file menu: opened without the helper's rows");
                self.show();
            }
            if self.start_at.is_some_and(|at| now >= at) {
                self.start_at = None;
                self.order(&Order::Warm);
            }
        }
    }

    fn on(&mut self, event: Event) {
        match event {
            Event::Start(dock) => {
                self.dock = dock;
                if self.helper.is_none() && self.start_at.is_none() {
                    self.start_at = Some(Instant::now() + FIRST_START);
                }
            }
            Event::Pressed(dock) => {
                self.dock = dock;
                self.waiting = None;
                self.read();
            }
            Event::Released(dock, at) => {
                self.dock = dock;
                if !self.asked && self.rows.is_none() {
                    self.read();
                }
                self.waiting = Some((at, Instant::now() + PATIENCE));
                if self.rows.is_some() {
                    self.show();
                }
            }
            Event::Rows(number, rows) => {
                if self.helper.as_ref().is_none_or(|own| own.number != number) {
                    return;
                }
                match rows {
                    Some(rows) => {
                        // An answer to the press before this one is stale only
                        // when another is on its way; the last one counts.
                        self.rows = Some(rows);
                        self.asked = false;
                    }
                    None => {
                        if let Some(mut gone) = self.helper.take() {
                            let _ = gone.child.wait();
                        }
                        self.asked = false;
                        if self.waiting.is_none() {
                            return;
                        }
                    }
                }
                if self.waiting.is_some() {
                    self.show();
                }
            }
            Event::Run(id, at) => {
                if self.order(&Order::Run(id, (at.x, at.y)))
                    && let Some(mut helper) = self.helper.take()
                {
                    // It stays until its row is done, and nobody waits for it.
                    drop(helper.orders);
                    let _ = thread::Builder::new()
                        .name("file menu helper".into())
                        .spawn(move || helper.child.wait());
                }
                self.rows = None;
                self.asked = false;
                self.start_at = Some(Instant::now() + Duration::from_secs(3));
            }
        }
    }

    fn read(&mut self) {
        self.rows = None;
        self.asked = self.order(&Order::Read);
    }

    fn show(&mut self) {
        let Some((at, _)) = self.waiting.take() else {
            return;
        };
        if let Ok(mut shown) = SHOWN.lock() {
            *shown = Some(Ready {
                at,
                rows: self.rows.clone(),
            });
        }
        // SAFETY: Posting to the dock's own window.
        let _ = unsafe { PostMessageW(Some(self.dock), READY, WPARAM(0), LPARAM(0)) };
    }

    /// Sends an order, to a new helper when there is none.
    fn order(&mut self, order: &Order) -> bool {
        for _ in 0..2 {
            if self.helper.is_none() {
                self.started += 1;
                match Helper::start(self.started, self.events.clone()) {
                    Ok(helper) => self.helper = Some(helper),
                    Err(error) => {
                        veluna_shell::log::line(&format!("file menu: {error:#}"));
                        return false;
                    }
                }
            }
            let Some(helper) = &mut self.helper else {
                return false;
            };
            if matches!(order, Order::Run(..)) {
                // SAFETY: Passes on the right the click gave the dock.
                let _ = unsafe { AllowSetForegroundWindow(helper.child.id()) };
            }
            if helper.order(order) {
                return true;
            }
            if let Some(mut gone) = self.helper.take() {
                let _ = gone.child.kill();
                let _ = gone.child.wait();
            }
        }
        false
    }
}

/* ---------------------------------------------------------- The helper */

const ORDERED: u32 = WM_APP + 1;
const GONE: u32 = WM_APP + 2;
/// How long after its last order the helper hands its memory back.
const SLEEP_MS: u32 = 8000;

pub fn worker_main() -> Result<()> {
    // SAFETY: This process and its main thread are the helper's own.
    let thread = unsafe {
        let _ = SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX);
        CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).ok()?;
        // The queue is there before anyone posts to it.
        let mut message = MSG::default();
        let _ = PeekMessageW(&raw mut message, None, 0, 0, PM_NOREMOVE);
        GetCurrentThreadId()
    };
    let (send, orders) = channel();
    thread::Builder::new()
        .name("orders".into())
        .spawn(move || {
            for line in std::io::stdin().lock().lines().map_while(Result::ok) {
                if let Ok(order) = serde_json::from_str::<Order>(&line)
                    && send.send(order).is_ok()
                {
                    // SAFETY: Wakes the main thread, which outlives this one.
                    let _ = unsafe { PostThreadMessageW(thread, ORDERED, WPARAM(0), LPARAM(0)) };
                }
            }
            // The dock is gone, or has let go of this helper.
            // SAFETY: As above.
            let _ = unsafe { PostThreadMessageW(thread, GONE, WPARAM(0), LPARAM(0)) };
        })?;
    let mut menu: Option<Menu> = None;
    let mut message = MSG::default();
    // SAFETY: The thread's own message loop, and a timer without a window.
    unsafe {
        let mut timer = 0;
        while GetMessageW(&raw mut message, None, 0, 0).0 > 0 {
            match message.message {
                GONE if message.hwnd.is_invalid() => break,
                ORDERED if message.hwnd.is_invalid() => {
                    while let Ok(order) = orders.try_recv() {
                        if carry_out(&order, &mut menu)? {
                            return Ok(());
                        }
                    }
                    let _ = KillTimer(None, timer);
                    timer = SetTimer(None, 0, SLEEP_MS, None);
                }
                WM_TIMER if message.hwnd.is_invalid() && message.wParam.0 == timer => {
                    let _ = KillTimer(None, timer);
                    veluna_shell::file_menu::rest();
                }
                _ => {
                    let _ = TranslateMessage(&raw const message);
                    DispatchMessageW(&raw const message);
                }
            }
        }
    }
    Ok(())
}

/// Whether the helper is done: it ran a row.
fn carry_out(order: &Order, menu: &mut Option<Menu>) -> Result<bool> {
    match order {
        Order::Warm => {
            for path in samples() {
                if let Some(menu) = Menu::of_path(&path) {
                    let _ = menu.rows();
                }
            }
            Ok(false)
        }
        Order::Read => {
            *menu = Menu::of_desktop_selection();
            let rows = menu.as_ref().map(Menu::rows).unwrap_or_default();
            let mut out = std::io::stdout().lock();
            writeln!(out, "{MARK}{}", serde_json::to_string(&rows)?)?;
            out.flush()?;
            Ok(false)
        }
        Order::Run(id, at) => {
            if menu.is_none() {
                *menu = Menu::of_desktop_selection();
                // Rows of inner menus get their numbers as they are read.
                let _ = menu.as_ref().map(Menu::rows);
            }
            if let Some(menu) = menu {
                let id = if *id == 0 { menu.default_id() } else { Some(*id) };
                if let Some(id) = id {
                    menu.run(id, *at)?;
                }
            }
            Ok(true)
        }
    }
}

/// One file of each kind people right-click most.
fn samples() -> Vec<PathBuf> {
    let link = veluna_shell::desktop_view::folder()
        .and_then(|folder| std::fs::read_dir(folder).ok())
        .and_then(|files| {
            files
                .filter_map(|file| Some(file.ok()?.path()))
                .find(|path| path.extension().is_some_and(|ending| ending == "lnk"))
        });
    link.into_iter().chain(env::current_exe().ok()).collect()
}
