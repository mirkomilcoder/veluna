//! What the buddy knows and does, one input and one frame at a time.

use std::{
    collections::HashSet,
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use serde_json::json;
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, POINT, RECT},
        Graphics::Dwm::DwmFlush,
        System::{
            DataExchange::{AddClipboardFormatListener, RemoveClipboardFormatListener},
            Ole::RevokeDragDrop,
            Power::{ES_CONTINUOUS, ES_SYSTEM_REQUIRED, SetThreadExecutionState},
        },
        UI::{
            Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
            Input::{
                GetRawInputData, HRAWINPUT,
                KeyboardAndMouse::{
                    GetAsyncKeyState, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT,
                    TrackMouseEvent, VIRTUAL_KEY, VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_LBUTTON,
                    VK_LWIN, VK_MENU, VK_RBUTTON, VK_RETURN, VK_RWIN, VK_UP,
                },
                RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_INPUT, RIDEV_INPUTSINK, RIDEV_REMOVE,
                RIM_TYPEKEYBOARD, RegisterRawInputDevices,
            },
            WindowsAndMessaging::{
                DestroyWindow, EVENT_SYSTEM_FOREGROUND, GetCursorPos, HWND_TOPMOST, SW_HIDE,
                SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetForegroundWindow,
                SetWindowPos, SetWindowTextW, ShowWindow, WINEVENT_OUTOFCONTEXT,
                WINEVENT_SKIPOWNPROCESS,
            },
        },
    },
    core::{HSTRING, Result},
};

use super::{
    CARD_CLASS, CLASS, Input, Moment, Note, Options, Request,
    card::{self, Button, Card, Pens, Row, Spec},
    create,
    desktop::{self, Display, Downloads, Ledge, Program},
    feed, push_input,
    surface::Surface,
};
use crate::{
    brain::{Brain, Mode},
    link::{Agent, Answer, Ask, Desk, Doing, Session, now_ms, write_atomic},
    physics::{Event, Physics, Room, State},
    pose::{ABOVE, HALF_WIDTH, canvas_size, draw},
    raster::Canvas,
    tidy::{Errand, Finally, Step, clean_link, interrupted, length},
    words::{Words, fill, words},
};

/// A session silent for this long was closed without a goodbye.
const SILENCE: Duration = Duration::from_secs(30 * 60);
/// Without the user for this long, it sleeps; then they were away.
const DROWSY: Duration = Duration::from_secs(5 * 60);
/// A button of a card just opened may be under a click meant for elsewhere.
const NOT_YET: Duration = Duration::from_millis(450);

/// What is kept between runs.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Memory {
    x: Option<f32>,
    y: Option<f32>,
    /// It has introduced itself.
    met: bool,
    /// It has offered to connect to these.
    offered: Vec<Agent>,
    seen: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Main,
    Timer,
    Errand,
    Size,
}

#[derive(Clone, Debug, PartialEq)]
enum Act {
    Close,
    Answer(Box<Ask>, Answer),
    Window(isize),
    Chat(Vec<PathBuf>),
    Page(Page),
    Trick,
    Sleep(bool),
    Timer(u64),
    TimerOff,
    Errand(Finally),
    ErrandOff,
    Reopen(Box<Program>),
    Quiet(bool),
    Size(f32),
    Weight(bool),
    Home,
    Settings,
    Hide,
    Clean(String, String),
    Holders(Vec<PathBuf>),
    Connect(Agent),
}

/// Why a card is open; one that matters more replaces one that matters less.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Topic {
    Ask(String),
    Menu,
    Countdown,
    Words,
}

struct Shown {
    window: HWND,
    card: Card<Act>,
    topic: Topic,
    at: POINT,
    since: Instant,
    /// When this window opened: a page of the menu keeps `since`.
    opened: Instant,
    until: Option<Instant>,
    /// Watched for the pointer leaving.
    tracked: bool,
    /// Drawn whole at its place.
    settled: bool,
}

impl Drop for Shown {
    fn drop(&mut self) {
        // SAFETY: Our own window, destroyed once on its thread.
        unsafe {
            let _ = DestroyWindow(self.window);
        }
    }
}

struct Press {
    from: POINT,
    dragging: bool,
}

struct Away {
    since: Instant,
    place: String,
    done: Vec<(Agent, String)>,
}

pub(super) struct App {
    window: HWND,
    inbox: Arc<Mutex<Vec<Note>>>,
    requests: Vec<Request>,
    options: Options,
    desk: Desk,
    memory_path: PathBuf,
    memory: Memory,
    pens: Pens,
    brain: Brain,
    physics: Physics,
    display: Display,
    surface: Surface,
    canvas: Canvas,
    cell: f32,
    ledges: Vec<Ledge>,
    /// The window it stands on, and where that was.
    stand: Option<(isize, f32, f32)>,
    press: Option<Press>,
    /// Turns of the pointer over it: enough of them is petting.
    strokes: Vec<Instant>,
    stroke: (i32, i32),
    walk: Option<f32>,
    next_walk: Instant,
    shown: Option<Shown>,
    sessions: Vec<Session>,
    asks: Vec<Ask>,
    /// Requests the user put aside, to be answered elsewhere.
    aside: HashSet<String>,
    look_again: bool,
    hidden: bool,
    locked: bool,
    drowsy: bool,
    /// Sent to sleep from the menu.
    told_to_sleep: bool,
    quiet_until: Option<Instant>,
    timer: Option<(Instant, u64)>,
    errand: Option<Errand>,
    downloads: Downloads,
    away: Option<Away>,
    typed: Option<Instant>,
    /// Who was in front, and since when.
    fronts: (isize, Instant),
    programs: Vec<(Program, Instant)>,
    closed: Vec<Program>,
    hook: HWINEVENTHOOK,
    typing_watched: bool,
    copies_watched: bool,
    born: Instant,
    last: Instant,
    last_drawn: Instant,
    last_house: Instant,
    drawn_still: bool,
}

/// Whether the input Windows announces is a letter, a digit or a space, on
/// its own. Which one is neither kept nor told.
pub(super) fn typed_letter(input: LPARAM) -> bool {
    let mut raw = RAWINPUT::default();
    let mut size = size_of::<RAWINPUT>() as u32;
    // SAFETY: A local buffer of the stated size; the union is read as the
    // kind its header names.
    unsafe {
        let got = GetRawInputData(
            HRAWINPUT(input.0 as *mut _),
            RID_INPUT,
            Some((&raw mut raw).cast()),
            &mut size,
            size_of::<RAWINPUTHEADER>() as u32,
        );
        if got == u32::MAX || raw.header.dwType != RIM_TYPEKEYBOARD.0 {
            return false;
        }
        let key = raw.data.keyboard.VKey;
        let letter = matches!(key, 0x20 | 0x30..=0x39 | 0x41..=0x5A | 0xBA..=0xC0 | 0xDB..=0xDF);
        letter
            && ![VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN]
                .iter()
                .any(|key| GetAsyncKeyState(i32::from(key.0)) < 0)
    }
}

unsafe extern "system" fn front_changed(
    _hook: HWINEVENTHOOK,
    _event: u32,
    window: HWND,
    object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    if object == 0 && !window.is_invalid() {
        push_input(Input::Front(window.0 as isize));
    }
}

fn pointer() -> POINT {
    let mut point = POINT::default();
    // SAFETY: A local out-parameter.
    let _ = unsafe { GetCursorPos(&mut point) };
    point
}

fn cell_for(options: &Options, display: &Display) -> f32 {
    // Whole pixels a cell: at rest it is as crisp as pixel art should be.
    (options.size * display.scale).round().max(1.0)
}

impl App {
    pub(super) fn new(
        options: Options,
        memory_path: PathBuf,
        desk: PathBuf,
        inbox: Arc<Mutex<Vec<Note>>>,
    ) -> Result<Self> {
        let memory: Memory = std::fs::read_to_string(&memory_path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        let main = desktop::display_at(0.0, 0.0).unwrap_or(Display {
            work: RECT {
                right: 1280,
                bottom: 720,
                ..Default::default()
            },
            screen: RECT {
                right: 1280,
                bottom: 720,
                ..Default::default()
            },
            scale: 1.0,
        });
        let (x, y) = match (memory.x, memory.y) {
            (Some(x), Some(y)) if x.is_finite() && y.is_finite() => (x, y),
            _ => home(&main),
        };
        let display = desktop::display_at(x, y).unwrap_or(main);
        let cell = cell_for(&options, &display);
        let (width, height) = canvas_size(cell);
        let now = Instant::now();
        let mut brain = Brain::new(now_ms());
        brain.calm = options.calm;
        brain.remember(memory.seen.iter().map(String::as_str));
        let mut physics = Physics::new(
            x.clamp(display.work.left as f32, display.work.right as f32),
            y.clamp(display.work.top as f32, display.work.bottom as f32),
            display.scale,
        );
        physics.weight = options.weight;
        let window = create(CLASS, false)?;
        // SAFETY: The hook is removed when the app is dropped.
        let hook = unsafe {
            SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(front_changed),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            )
        };
        let mut app = Self {
            window,
            inbox,
            requests: Vec::new(),
            desk: Desk::new(desk),
            memory_path,
            memory,
            pens: Pens::new()?,
            brain,
            physics,
            surface: Surface::new(width as i32, height as i32)?,
            canvas: Canvas::new(width, height),
            cell,
            display,
            options,
            ledges: Vec::new(),
            stand: None,
            press: None,
            strokes: Vec::new(),
            stroke: (0, 0),
            walk: None,
            next_walk: now + Duration::from_secs(45),
            shown: None,
            sessions: Vec::new(),
            asks: Vec::new(),
            aside: HashSet::new(),
            look_again: true,
            hidden: false,
            locked: false,
            drowsy: false,
            told_to_sleep: false,
            quiet_until: None,
            timer: None,
            errand: None,
            downloads: Downloads::default(),
            away: None,
            typed: None,
            fronts: (desktop::front().0 as isize, now),
            programs: Vec::new(),
            closed: Vec::new(),
            hook,
            typing_watched: false,
            copies_watched: false,
            born: now,
            last: now,
            last_drawn: now,
            last_house: now,
            drawn_still: false,
        };
        app.watch();
        if let Err(error) = feed::open(app.window) {
            app.log(format!("files cannot be dropped on it: {error}"));
        }
        Ok(app)
    }

    pub(super) const fn window(&self) -> HWND {
        self.window
    }

    fn words(&self) -> &'static Words {
        words(self.options.tongue)
    }

    fn log(&mut self, text: String) {
        self.requests.push(Request::Log(text));
    }

    /// Its first moment on the screen.
    pub(super) fn begin(&mut self) {
        self.brain.play("pop-in");
        self.draw();
        // SAFETY: Our own window, shown without taking the focus.
        unsafe {
            let _ = ShowWindow(self.window, SW_SHOWNOACTIVATE);
        }
        self.physics.fall();
        if !self.memory.met {
            self.memory.met = true;
            self.brain.then("wave-happy");
            let words = self.words();
            self.say(words.hello, words.hello_hint, 12);
            self.keep();
        }
    }

    /// Starts or stops listening to Windows, as the settings are.
    fn watch(&mut self) {
        if self.options.guard_focus != self.typing_watched {
            let device = RAWINPUTDEVICE {
                usUsagePage: 1,
                usUsage: 6,
                dwFlags: if self.options.guard_focus {
                    RIDEV_INPUTSINK
                } else {
                    RIDEV_REMOVE
                },
                hwndTarget: if self.options.guard_focus {
                    self.window
                } else {
                    HWND::default()
                },
            };
            // SAFETY: A local description, for our own live window.
            let done =
                unsafe { RegisterRawInputDevices(&[device], size_of::<RAWINPUTDEVICE>() as u32) };
            if done.is_ok() {
                self.typing_watched = self.options.guard_focus;
            }
        }
        if self.options.clean_links != self.copies_watched {
            // SAFETY: Our own live window.
            let done = unsafe {
                if self.options.clean_links {
                    AddClipboardFormatListener(self.window)
                } else {
                    RemoveClipboardFormatListener(self.window)
                }
            };
            if done.is_ok() {
                self.copies_watched = self.options.clean_links;
            }
        }
    }

    /// Writes down where it is and what it has shown.
    fn keep(&mut self) {
        self.memory.x = Some(self.physics.x);
        self.memory.y = Some(self.physics.y);
        self.memory.seen = self.brain.seen().into_iter().map(str::to_owned).collect();
        if let Ok(text) = serde_json::to_string(&self.memory)
            && let Err(error) = write_atomic(&self.memory_path, &text)
        {
            self.log(format!("could not remember: {error}"));
        }
    }

    pub(super) fn requests(&mut self) -> Vec<Request> {
        std::mem::take(&mut self.requests)
    }

    // ---- Time ----

    /// How long there is nothing to do.
    pub(super) fn wait(&self) -> Duration {
        let now = Instant::now();
        let house = self
            .house_every()
            .saturating_sub(now.duration_since(self.last_house));
        if self.hidden || self.locked {
            return house;
        }
        let card = self.shown.as_ref().is_some_and(|shown| !shown.settled);
        let menu = self.shown.as_ref().is_some_and(|s| s.topic == Topic::Menu);
        let rate = if self.moving() || card {
            60.0
        } else {
            self.brain.frames().max(if menu { 20.0 } else { 0.0 })
        };
        if rate <= 0.0 && self.drawn_still {
            return house;
        }
        if rate >= 60.0 {
            // The screen itself keeps the beat (see `advance`).
            return Duration::ZERO;
        }
        let frame = Duration::from_secs_f32(1.0 / rate.max(1.0))
            .saturating_sub(now.duration_since(self.last_drawn));
        frame.min(house)
    }

    fn house_every(&self) -> Duration {
        if self.stand.is_some() || !self.asks.is_empty() || self.errand.is_some() {
            Duration::from_millis(250)
        } else {
            Duration::from_secs(1)
        }
    }

    fn moving(&self) -> bool {
        self.physics.state != State::Standing
            || self.walk.is_some()
            || self.physics.turn.abs() > 0.005
    }

    /// Everything time brings: chores, movement, a frame.
    pub(super) fn advance(&mut self) {
        let now = Instant::now();
        if now.duration_since(self.last_house) >= self.house_every() || self.look_again {
            self.last_house = now;
            self.house(now);
        }
        let dt = now.duration_since(self.last).as_secs_f32().min(0.1);
        self.last = now;
        if self.hidden || self.locked {
            return;
        }
        self.close_left_menu();
        self.brain.tick(dt);
        self.step(dt);
        self.show_card(now);
        let rate = if self.moving() {
            60.0
        } else {
            self.brain.frames()
        };
        let due = if rate <= 0.0 {
            !self.drawn_still
        } else {
            now.duration_since(self.last_drawn).as_secs_f32() >= 0.9 / rate
        };
        if due {
            self.last_drawn = now;
            self.drawn_still = rate <= 0.0;
            self.draw();
        }
        if rate >= 60.0 || self.shown.as_ref().is_some_and(|shown| !shown.settled) {
            // SAFETY: Waits for the next picture of the screen; no arguments.
            let flushed = unsafe { DwmFlush() };
            // On a fast screen, or without one to wait for, no more than some
            // hundred turns a second.
            let spent = now.elapsed();
            if flushed.is_err() || spent < Duration::from_millis(9) {
                std::thread::sleep(Duration::from_millis(10).saturating_sub(spent));
            }
        }
    }

    fn room(&self) -> Room {
        let work = self.display.work;
        let mut ledges: Vec<(f32, f32, f32)> = self
            .ledges
            .iter()
            .map(|ledge| (ledge.from, ledge.to, ledge.y))
            .collect();
        ledges.extend(self.dock_ledge());
        Room {
            left: work.left as f32,
            right: work.right as f32,
            top: work.top as f32,
            floor: work.bottom as f32,
            ledges,
        }
    }

    /// The dock's upper edge, when it lies along the bottom of this display.
    fn dock_ledge(&self) -> Option<(f32, f32, f32)> {
        let [left, top, right, bottom] = self.options.dock?;
        let work = self.display.work;
        (right - left > bottom - top
            && top > (work.top + work.bottom) / 2
            && top < work.bottom
            && left < work.right
            && right > work.left)
            .then_some((left as f32, right as f32, top as f32))
    }

    fn step(&mut self, dt: f32) {
        if let Some(to) = self.walk {
            let far = to - self.physics.x;
            let by = 52.0 * self.display.scale * dt;
            if far.abs() <= by || !self.may_walk() {
                self.walk = None;
                self.settle();
            } else {
                self.physics.x += by.copysign(far);
            }
        }
        let room = self.room();
        let before = self.physics.state;
        match self.physics.step(dt, &room) {
            Some(Event::Landed(speed)) => {
                self.land(speed);
            }
            Some(Event::Bounced(_)) | None => {}
        }
        if before == State::Held {
            // Shaken, it is frightened.
            let (vx, vy) = self.physics.speed();
            let shaken = vx.hypot(vy) > 1500.0 * self.display.scale;
            if let Mode::Held(was) = self.brain.mode()
                && was != shaken
                && (shaken || vx.hypot(vy) < 300.0)
            {
                self.brain.set_mode(Mode::Held(shaken));
            }
        }
        if before == State::Flying {
            self.measure();
        }
    }

    fn land(&mut self, speed: f32) {
        self.stand = self
            .ledges
            .iter()
            .find(|ledge| {
                (ledge.y - self.physics.y).abs() < 1.0
                    && self.physics.x >= ledge.from
                    && self.physics.x <= ledge.to
            })
            .and_then(|ledge| {
                desktop::edge_of(ledge.window).map(|(left, top)| (ledge.window, left, top))
            });
        self.settle();
        if !self.options.calm {
            self.brain.play(if speed > 2300.0 * self.display.scale {
                "land-hard"
            } else {
                "land"
            });
        }
        self.next_walk = Instant::now() + Duration::from_secs(40);
        self.keep();
    }

    /// The display it is on now, and its size there.
    fn measure(&mut self) {
        // From its middle: its feet may stand on the very edge.
        let Some(display) = desktop::display_at(self.physics.x, self.physics.y - 10.0) else {
            return;
        };
        let cell = cell_for(&self.options, &display);
        if display != self.display {
            self.display = display;
            self.physics.scale = display.scale;
            self.drawn_still = false;
        }
        if (cell - self.cell).abs() > 0.01 {
            let (width, height) = canvas_size(cell);
            match Surface::new(width as i32, height as i32) {
                Ok(surface) => {
                    self.surface = surface;
                    self.canvas = Canvas::new(width, height);
                    self.cell = cell;
                    self.drawn_still = false;
                }
                Err(error) => self.log(format!("could not change its size: {error}")),
            }
        }
    }

    fn may_walk(&self) -> bool {
        self.physics.state == State::Standing
            && self.shown.is_none()
            && self.press.is_none()
            && !self.options.calm
            && matches!(self.brain.mode(), Mode::Idle | Mode::Walk(_))
    }

    /// Chooses what it is about from all it knows, the most urgent first.
    fn settle(&mut self) {
        let mode = match self.physics.state {
            State::Held => {
                if matches!(self.brain.mode(), Mode::Held(_)) {
                    return;
                }
                Mode::Held(false)
            }
            State::Flying => Mode::Flying,
            State::Standing => {
                let ask = self.asks.iter().find(|ask| !self.aside.contains(&ask.key));
                let busy: Vec<&Session> = self
                    .sessions
                    .iter()
                    .filter(|session| session.doing.busy())
                    .collect();
                if let Some(ask) = ask {
                    Mode::Ask(now_ms().saturating_sub(ask.created_ms) as f32 / 1000.0)
                } else if self.shown.as_ref().is_some_and(|s| s.topic == Topic::Menu) {
                    Mode::Listen
                } else if let Some(first) = busy.first() {
                    // A question has no tool: the latest session speaks for all.
                    Mode::Work(first.doing, busy.len())
                } else if self.drowsy || self.told_to_sleep {
                    Mode::Asleep
                } else if let Some(to) = self.walk {
                    Mode::Walk(to > self.physics.x)
                } else {
                    Mode::Idle
                }
            }
        };
        self.brain.set_mode(mode);
        self.drawn_still = false;
    }

    fn quiet(&self) -> bool {
        self.quiet_until.is_some_and(|until| Instant::now() < until)
    }

    /// Chores that need no hurry.
    #[allow(clippy::too_many_lines)]
    fn house(&mut self, now: Instant) {
        self.look_again = false;
        self.read_desk();
        // Windows tells of most changes; not of every one.
        let front = desktop::front().0 as isize;
        if front != 0 && front != self.fronts.0 {
            self.front_changed(front);
            self.look_again = false;
        }
        // Windows that were closed since.
        let gone: Vec<Program> = self
            .programs
            .extract_if(.., |(program, _)| !desktop::exists(program.window))
            .filter(|(_, since)| since.elapsed() > Duration::from_secs(3))
            .map(|(program, _)| program)
            .collect();
        for program in gone {
            self.closed
                .retain(|old| old.name != program.name || old.title != program.title);
            self.closed.push(program);
            if self.closed.len() > 8 {
                self.closed.remove(0);
            }
        }

        let full = desktop::full_screen();
        if full != self.hidden {
            self.hidden = full;
            if full {
                self.shown = None;
            }
            // SAFETY: Our own window.
            unsafe {
                let _ = ShowWindow(self.window, if full { SW_HIDE } else { SW_SHOWNOACTIVATE });
            }
            self.drawn_still = false;
        }

        if self.physics.state == State::Standing {
            self.keep_footing();
        }

        // Asleep without the user, and awake with them.
        let idle = desktop::idle();
        let drowsy = idle > DROWSY || self.locked;
        if drowsy && !self.drowsy {
            self.away = Some(Away {
                since: now.checked_sub(idle).unwrap_or(now),
                place: desktop::title_of(self.fronts.0),
                done: Vec::new(),
            });
        } else if !drowsy && self.drowsy {
            self.told_to_sleep = false;
            self.brain.play("wake");
            if let Some(away) = self.away.take() {
                self.welcome(&away, now);
            }
        }
        self.drowsy = drowsy;
        if self.quiet_until.is_some_and(|until| now >= until) {
            self.quiet_until = None;
        }

        if let Some((due, minutes)) = self.timer
            && now >= due
        {
            self.timer = None;
            self.told_to_sleep = false;
            self.brain.play("alarm");
            let words = self.words();
            let time = length(Duration::from_secs(minutes * 60), words.units);
            self.say(&fill(words.timer_over, &[&time]), "", 60);
        }
        self.run_errand();
        self.offer_connection(now);

        if self.may_walk() && self.walk.is_none() && now >= self.next_walk {
            self.stroll(now);
        }
        // Windows shown since may have come over it.
        if !self.hidden {
            // SAFETY: Our own window; only its order changes.
            unsafe {
                let _ = SetWindowPos(
                    self.window,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
        if self
            .shown
            .as_ref()
            .and_then(|shown| shown.until)
            .is_some_and(|until| now >= until)
            && self
                .shown
                .as_ref()
                .is_some_and(|shown| shown.card.hot.is_none())
        {
            self.close_card();
        }
        self.settle();
    }

    /// Goes with the window it stands on, or falls when that is gone.
    fn keep_footing(&mut self) {
        self.measure();
        if let Some((window, left, top)) = self.stand {
            match desktop::edge_of(window) {
                Some((new_left, new_top)) => {
                    if (new_left - left).abs() > 0.5 || (new_top - top).abs() > 0.5 {
                        self.physics.x += new_left - left;
                        self.physics.y += new_top - top;
                        self.stand = Some((window, new_left, new_top));
                        self.drawn_still = false;
                        if new_top < self.display.work.top as f32 + 40.0 * self.display.scale {
                            // Maximized: no room on top of it.
                            self.stand = None;
                            self.fall();
                        }
                    }
                }
                None => {
                    self.stand = None;
                    self.fall();
                }
            }
            return;
        }
        let floor = self.display.work.bottom as f32;
        let ground = self
            .dock_ledge()
            .filter(|(from, to, _)| self.physics.x >= *from && self.physics.x <= *to)
            .map_or(floor, |(.., top)| top);
        if self.options.weight {
            if self.physics.y < ground - 2.0 {
                self.fall();
            } else if self.physics.y > ground + 0.5 {
                // The dock came up under it.
                self.physics.y = ground;
                self.brain.play("land");
                self.drawn_still = false;
            }
        } else {
            self.physics.y = self.physics.y.min(floor);
        }
    }

    fn fall(&mut self) {
        self.walk = None;
        self.ledges = desktop::ledges(&self.display);
        self.physics.fall();
        self.settle();
    }

    fn stroll(&mut self, now: Instant) {
        self.next_walk = now + Duration::from_secs(50 + now_ms() % 50);
        let reach = 60.0 + (now_ms() % 200) as f32;
        let way = if now_ms() % 7 < 3 { -1.0 } else { 1.0 };
        let margin = 34.0 * self.display.scale;
        let (mut from, mut to) = (
            self.display.work.left as f32 + margin,
            self.display.work.right as f32 - margin,
        );
        // Not off the edge of what it stands on.
        let edge = match self.stand {
            Some((window, ..)) => desktop::ledges(&self.display)
                .into_iter()
                .find(|ledge| {
                    ledge.window == window
                        && self.physics.x >= ledge.from
                        && self.physics.x <= ledge.to
                })
                .map(|ledge| (ledge.from, ledge.to)),
            None => self
                .dock_ledge()
                .filter(|(.., top)| (self.physics.y - top).abs() < 2.0)
                .map(|(from, to, _)| (from, to)),
        };
        if let Some((left, right)) = edge {
            from = from.max(left + margin / 2.0);
            to = to.min(right - margin / 2.0);
        }
        if to <= from {
            return;
        }
        let target = (self.physics.x + way * reach * self.display.scale).clamp(from, to);
        if (target - self.physics.x).abs() > margin {
            self.walk = Some(target);
        }
    }

    // ---- The AIs ----

    fn read_desk(&mut self) {
        let before = std::mem::take(&mut self.sessions);
        self.sessions = self.desk.sessions(now_ms(), SILENCE);
        self.asks = self.desk.asks(desktop::alive);
        if self.quiet() || self.hidden {
            // Nothing shows here now, and Codex may be waiting for its hook
            // before it asks in its own window.
            for ask in self.asks.iter().filter(|ask| ask.agent == Agent::Codex) {
                if self.aside.insert(ask.key.clone()) {
                    let _ = self.desk.answer(ask, Answer::Elsewhere);
                }
            }
        }
        let open: HashSet<&str> = self.asks.iter().map(|ask| ask.key.as_str()).collect();
        self.aside.retain(|key| open.contains(key.as_str()));
        // One answered elsewhere takes its card along.
        if let Some(shown) = &self.shown
            && let Topic::Ask(key) = &shown.topic
            && !open.contains(key.as_str())
        {
            self.close_card();
        }
        let done: Vec<Session> = self
            .sessions
            .iter()
            .filter(|session| {
                session.doing == Doing::Done
                    && before
                        .iter()
                        .any(|old| old.id == session.id && old.doing.busy())
            })
            .cloned()
            .collect();
        for session in done {
            self.celebrate(&session);
        }
        self.offer_ask();
    }

    fn celebrate(&mut self, session: &Session) {
        if let Some(away) = &mut self.away {
            away.done.push((session.agent, session.project.clone()));
        }
        self.brain.cheer();
        if self.quiet() || session.project.is_empty() || self.busy_card() {
            return;
        }
        let words = self.words();
        let took = Duration::from_millis(session.updated_ms.saturating_sub(session.started_ms));
        let cheer = words.done[now_ms() as usize % words.done.len()];
        let mut spec = Spec {
            over: format!("{} · {}", session.agent.name(), session.project),
            title: cheer.to_owned(),
            text: fill(words.done_in, &[&length(took, words.units)]),
            width: 250.0,
            ..Default::default()
        };
        if session.window != 0 {
            spec.buttons.push(Button {
                label: words.open.to_owned(),
                act: Act::Window(session.window),
                main: false,
            });
        }
        self.open_card(spec, Topic::Words, Some(9));
    }

    /// Whether what is open may not be replaced by mere words.
    fn busy_card(&self) -> bool {
        self.shown
            .as_ref()
            .is_some_and(|shown| shown.topic != Topic::Words)
    }

    /// Shows the oldest request nobody has answered or put aside.
    fn offer_ask(&mut self) {
        if self.quiet()
            || self.hidden
            || self.press.is_some()
            || self
                .shown
                .as_ref()
                .is_some_and(|shown| matches!(shown.topic, Topic::Ask(_) | Topic::Menu))
        {
            return;
        }
        let next = self
            .asks
            .iter()
            .find(|ask| !self.aside.contains(&ask.key))
            .cloned();
        if let Some(ask) = next {
            self.open_ask(&ask);
        }
    }

    fn open_ask(&mut self, ask: &Ask) {
        let words = self.words();
        let who = ask.agent.name();
        let more = self
            .asks
            .iter()
            .filter(|other| other.key != ask.key && !self.aside.contains(&other.key))
            .count();
        let over = match (ask.project.as_str(), ask.tool.as_str()) {
            ("", tool) => tool.to_owned(),
            (project, tool) => format!("{project} · {tool}"),
        };
        let mut foot = Vec::new();
        let mut buttons = Vec::new();
        if ask.answerable {
            buttons.push(Button {
                label: words.allow.to_owned(),
                act: Act::Answer(Box::new(ask.clone()), Answer::Allow),
                main: true,
            });
            if !ask.always.is_empty() {
                foot.push(fill(words.always_adds, &[&ask.always]));
                buttons.push(Button {
                    label: words.always.to_owned(),
                    act: Act::Answer(Box::new(ask.clone()), Answer::Always),
                    main: false,
                });
            }
            buttons.push(Button {
                label: words.deny.to_owned(),
                act: Act::Answer(Box::new(ask.clone()), Answer::Deny),
                main: false,
            });
        }
        buttons.push(Button {
            label: words.open.to_owned(),
            act: Act::Answer(Box::new(ask.clone()), Answer::Elsewhere),
            main: !ask.answerable,
        });
        if more > 0 {
            foot.push(fill(words.more_waiting, &[&more.to_string()]));
        }
        let title = if ask.answerable {
            words.asks
        } else {
            words.asks_question
        };
        let spec = Spec {
            over,
            title: fill(title, &[who]),
            text: ask.reason.clone(),
            code: if ask.answerable {
                ask.detail.clone()
            } else {
                String::new()
            },
            more: words.more_lines.to_owned(),
            foot: foot.join("\n"),
            buttons,
            width: 340.0,
            ..Default::default()
        };
        self.open_card(spec, Topic::Ask(ask.key.clone()), None);
    }

    /// Once for each AI that is installed but not connected.
    fn offer_connection(&mut self, now: Instant) {
        if self.shown.is_some()
            || self.quiet()
            || self.hidden
            || self.drowsy
            || now.duration_since(self.born) < Duration::from_secs(20)
        {
            return;
        }
        let Some(&agent) = self
            .options
            .offers
            .iter()
            .find(|agent| !self.memory.offered.contains(agent))
        else {
            return;
        };
        self.memory.offered.push(agent);
        self.keep();
        let words = self.words();
        let spec = Spec {
            title: fill(words.offer, &[agent.name()]),
            text: words.offer_hint.to_owned(),
            foot: if agent == Agent::Codex {
                words.offer_codex.to_owned()
            } else {
                String::new()
            },
            buttons: vec![
                Button {
                    label: words.offer_yes.to_owned(),
                    act: Act::Connect(agent),
                    main: true,
                },
                Button {
                    label: words.offer_no.to_owned(),
                    act: Act::Close,
                    main: false,
                },
            ],
            width: 310.0,
            ..Default::default()
        };
        self.brain.play("wave-happy");
        self.open_card(spec, Topic::Words, Some(60));
    }

    fn welcome(&mut self, away: &Away, now: Instant) {
        if !self.options.welcome_back || self.quiet() || self.busy_card() {
            return;
        }
        let words = self.words();
        let gone = length(now.duration_since(away.since), words.units);
        let mut lines = Vec::new();
        for (agent, project) in away.done.iter().rev().take(3) {
            lines.push(fill(words.welcome_done, &[agent.name(), project]));
        }
        if let Some(ask) = self.asks.first() {
            lines.push(fill(words.welcome_waiting, &[ask.agent.name()]));
        }
        if !away.place.is_empty() {
            lines.push(fill(words.welcome_was, &[&away.place]));
        }
        self.brain.then("wave-happy");
        self.say(&fill(words.welcome, &[&gone]), &lines.join("\n"), 12);
    }

    fn run_errand(&mut self) {
        let Some(mut errand) = self.errand else {
            return;
        };
        let busy = !self.asks.is_empty()
            || self.sessions.iter().any(|session| session.doing.busy())
            || self.downloads.busy();
        let step = errand.look(busy, now_ms());
        self.errand = Some(errand);
        let words = self.words();
        match step {
            Step::Wait => {
                if self
                    .shown
                    .as_ref()
                    .is_some_and(|shown| shown.topic == Topic::Countdown)
                {
                    self.close_card();
                }
            }
            Step::Countdown(left) => {
                let text = match errand.then {
                    Finally::Sleep => words.errand_soon_sleep,
                    Finally::ShutDown => words.errand_soon_off,
                };
                let title = fill(text, &[&left.to_string()]);
                if self
                    .shown
                    .as_ref()
                    .is_some_and(|s| s.topic == Topic::Countdown && s.card.spec.title == title)
                {
                    return;
                }
                let spec = Spec {
                    title,
                    buttons: vec![Button {
                        label: words.cancel.to_owned(),
                        act: Act::ErrandOff,
                        main: true,
                    }],
                    width: 280.0,
                    ..Default::default()
                };
                self.replace_card(spec, Topic::Countdown);
            }
            Step::Go => {
                self.stop_errand();
                self.close_card();
                self.keep();
                let done = match errand.then {
                    Finally::Sleep => desktop::suspend(),
                    Finally::ShutDown => desktop::shut_down(),
                };
                if !done {
                    self.log("Windows refused to sleep or shut down".to_owned());
                }
            }
        }
    }

    fn stop_errand(&mut self) {
        self.errand = None;
        // SAFETY: Takes back what `Act::Errand` asked for, on this thread.
        unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
    }

    // ---- What others tell it ----

    /// Takes the notes left for it; `true` once it is to go.
    pub(super) fn notes(&mut self) -> bool {
        let notes = std::mem::take(&mut *self.inbox.lock().unwrap_or_else(PoisonError::into_inner));
        for note in notes {
            match note {
                Note::Quit => {
                    self.keep();
                    return true;
                }
                Note::Options(options) => self.change(*options),
                Note::Moment(moment) => self.react(moment),
                Note::Locked(locked) => {
                    self.locked = locked;
                    if locked {
                        self.shown = None;
                        self.cancel_press();
                    }
                    self.look_again = true;
                    self.drawn_still = false;
                }
            }
        }
        false
    }

    fn change(&mut self, options: Options) {
        if options == self.options {
            return;
        }
        let resized = (options.size - self.options.size).abs() > 0.01;
        self.brain.calm = options.calm;
        self.physics.weight = options.weight;
        self.options = options;
        self.watch();
        self.measure();
        if resized && !self.options.calm {
            self.brain.play("wobble-happy");
        }
        self.look_again = true;
        self.drawn_still = false;
    }

    fn react(&mut self, moment: Moment) {
        if self.options.calm || self.physics.state != State::Standing {
            return;
        }
        // An open request keeps its sign up.
        if matches!(self.brain.mode(), Mode::Ask(_)) {
            return;
        }
        match moment {
            Moment::Good => self.brain.cheer(),
            Moment::Worried => self.brain.play("shiver-happy"),
            Moment::Bad => self.brain.play("sorry"),
            Moment::Tired => self.brain.play("yawn-happy"),
            Moment::Hello => self.brain.play("wave-happy"),
            Moment::Tidied => self.brain.play("bow-happy"),
            Moment::Rest => self.brain.play("stretch-happy"),
        }
    }

    // ---- The pointer ----

    #[allow(clippy::too_many_lines)]
    pub(super) fn input(&mut self, input: Input) {
        match input {
            Input::Down => {
                self.press = Some(Press {
                    from: pointer(),
                    dragging: false,
                });
                // SAFETY: Our own window, on its thread.
                unsafe { SetCapture(self.window) };
            }
            Input::Move => self.pointer_moved(),
            Input::Up => {
                let press = self.press.take();
                // SAFETY: Gives back what `Down` took.
                let _ = unsafe { ReleaseCapture() };
                match press {
                    Some(press) if press.dragging => self.let_go(),
                    Some(_) => self.clicked(),
                    None => {}
                }
            }
            Input::CaptureLost => self.cancel_press(),
            Input::Menu => {
                if self.press.is_none() {
                    self.open_menu(Page::Main);
                }
            }
            Input::Typed => self.typed = Some(Instant::now()),
            Input::Copied => self.link_copied(),
            Input::FilesOver(true) => {
                self.brain.play("wake");
                let words = self.words();
                if !self.busy_card() {
                    self.say(words.drop_here, "", 20);
                }
            }
            Input::FilesOver(false) => {
                if !self.busy_card() {
                    self.close_card();
                }
            }
            Input::Fed(files) => self.fed(files),
            Input::Wake => self.look_again = true,
            Input::Displays => {
                self.measure();
                let work = self.display.work;
                self.physics.x = self.physics.x.clamp(work.left as f32, work.right as f32);
                self.physics.y = self.physics.y.min(work.bottom as f32);
                self.look_again = true;
                self.drawn_still = false;
            }
            Input::Front(window) => self.front_changed(window),
            Input::CardMove(x, y) => self.card_hover(x, y),
            Input::CardLeave => {
                if let Some(shown) = &mut self.shown {
                    shown.tracked = false;
                    shown.card.hot = None;
                    shown.settled = false;
                }
            }
            Input::CardUp(x, y) => {
                let act = self.shown.as_ref().and_then(|shown| {
                    if shown.since.elapsed() < NOT_YET && shown.topic != Topic::Menu {
                        return None;
                    }
                    shown
                        .card
                        .hit(x as f32, y as f32)
                        .and_then(|index| shown.card.act(index))
                });
                if let Some(act) = act {
                    self.act(act);
                }
            }
            Input::CardWheel(turns) => {
                if let Some(shown) = &mut self.shown
                    && shown.card.scroll(turns * 48.0)
                {
                    shown.settled = false;
                }
            }
            Input::CardKey(key) => self.card_key(key),
            Input::CardInactive => {
                // Not when it only just opened: the focus is still settling.
                if self.shown.as_ref().is_some_and(|shown| {
                    shown.topic == Topic::Menu
                        && shown.opened.elapsed() > NOT_YET
                        && desktop::front() != shown.window
                }) {
                    self.close_card();
                    self.settle();
                }
            }
        }
    }

    fn pointer_moved(&mut self) {
        let point = pointer();
        if let Some(press) = &mut self.press {
            let far = (point.x - press.from.x)
                .abs()
                .max((point.y - press.from.y).abs());
            if !press.dragging && far as f32 > 5.0 * self.display.scale {
                press.dragging = true;
                self.walk = None;
                self.stand = None;
                let from = press.from;
                self.physics.grab(from.x as f32, from.y as f32);
                // Its words come back when it stands.
                self.shown = None;
                self.settle();
            }
            if self.physics.state == State::Held {
                self.physics.drag(point.x as f32, point.y as f32);
                self.measure();
            }
            return;
        }
        // Back and forth over it, again and again: petting.
        let way = (point.x - self.stroke.0).signum();
        if (point.x - self.stroke.0).abs() >= (4.0 * self.display.scale) as i32 {
            if way != self.stroke.1 && self.stroke.1 != 0 {
                let now = Instant::now();
                self.strokes
                    .retain(|at| now.duration_since(*at) < Duration::from_millis(1600));
                self.strokes.push(now);
            }
            self.stroke = (point.x, way);
        }
        if self.strokes.len() >= 4 {
            self.strokes.clear();
            if !self.options.calm && !matches!(self.brain.mode(), Mode::Ask(_)) {
                self.told_to_sleep = false;
                self.brain.play("purr");
            }
        }
    }

    fn let_go(&mut self) {
        self.ledges = desktop::ledges(&self.display);
        self.physics.release();
        if self.physics.state == State::Standing {
            // Without weight it stays where it was put.
            self.keep();
        }
        self.settle();
        self.look_again = true;
    }

    fn cancel_press(&mut self) {
        if self.press.take().is_some_and(|press| press.dragging) {
            self.let_go();
        }
    }

    fn clicked(&mut self) {
        // A request waits: that comes first.
        if let Some(ask) = self.asks.first().cloned() {
            self.aside.remove(&ask.key);
            self.open_ask(&ask);
            return;
        }
        if self.shown.take().is_some_and(|s| s.topic == Topic::Menu) {
            self.settle();
            return;
        }
        self.told_to_sleep = false;
        self.brain.play("jump-happy");
        self.chat(Vec::new());
    }

    fn chat(&mut self, files: Vec<PathBuf>) {
        let head = self.physics.y - 18.0 * self.cell;
        self.requests.push(Request::Chat {
            x: self.physics.x as i32,
            y: head as i32,
            files,
        });
    }

    fn fed(&mut self, files: Vec<PathBuf>) {
        self.told_to_sleep = false;
        self.brain.play("gulp");
        let words = self.words();
        let name = files
            .first()
            .and_then(|file| file.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let title = if files.len() > 1 {
            format!("{name} +{}", files.len() - 1)
        } else {
            name
        };
        let spec = Spec {
            title,
            buttons: vec![
                Button {
                    label: words.file_ask.to_owned(),
                    act: Act::Chat(files.clone()),
                    main: true,
                },
                Button {
                    label: words.file_who.to_owned(),
                    act: Act::Holders(files),
                    main: false,
                },
            ],
            width: 270.0,
            ..Default::default()
        };
        self.replace_card(spec, Topic::Words);
        if let Some(shown) = &mut self.shown {
            shown.until = Some(Instant::now() + Duration::from_secs(20));
        }
    }

    fn link_copied(&mut self) {
        if self.quiet() || self.busy_card() || self.hidden {
            return;
        }
        let Some(link) = desktop::copied(self.window) else {
            return;
        };
        let Some(clean) = clean_link(&link) else {
            return;
        };
        let words = self.words();
        let spec = Spec {
            title: words.link.to_owned(),
            buttons: vec![Button {
                label: words.link_clean.to_owned(),
                act: Act::Clean(link, clean),
                main: true,
            }],
            width: 270.0,
            ..Default::default()
        };
        self.open_card(spec, Topic::Words, Some(8));
    }

    fn front_changed(&mut self, window: isize) {
        let now = Instant::now();
        let (before, since) = std::mem::replace(&mut self.fronts, (window, now));
        let handle = HWND(window as *mut _);
        if let Some(program) = desktop::program(handle) {
            match self
                .programs
                .iter_mut()
                .find(|(old, _)| old.window == window)
            {
                Some((old, _)) => *old = program,
                None => self.programs.push((program, now)),
            }
            if self.programs.len() > 60 {
                self.programs.remove(0);
            }
        }
        self.look_again = true;
        let Some(typed) = self.typed.filter(|_| self.options.guard_focus) else {
            return;
        };
        let before_handle = HWND(before as *mut _);
        if before == window
            || !desktop::exists(before)
            || !desktop::may_interrupt(handle)
            || !desktop::may_interrupt(before_handle)
            || desktop::process_of(handle) == desktop::process_of(before_handle)
            || !interrupted(
                typed.elapsed(),
                desktop::idle(),
                now.duration_since(since) > Duration::from_millis(1500),
            )
            || self.quiet()
            || self.busy_card()
        {
            return;
        }
        let words = self.words();
        let who = desktop::owner(handle).unwrap_or_else(|| desktop::title_of(window));
        let spec = Spec {
            title: fill(words.thief, &[&who]),
            buttons: vec![Button {
                label: words.thief_back.to_owned(),
                act: Act::Window(before),
                main: true,
            }],
            width: 280.0,
            ..Default::default()
        };
        self.brain.play("point-happy");
        self.open_card(spec, Topic::Words, Some(9));
    }

    // ---- Cards ----

    fn say(&mut self, title: &str, text: &str, seconds: u64) {
        let spec = Spec {
            title: title.to_owned(),
            text: text.to_owned(),
            width: 270.0,
            ..Default::default()
        };
        self.open_card(spec, Topic::Words, Some(seconds));
    }

    fn open_card(&mut self, spec: Spec<Act>, topic: Topic, seconds: Option<u64>) {
        let menu = topic == Topic::Menu;
        let card = match Card::new(&self.pens, spec, self.display.scale, self.options.dark) {
            Ok(card) => card,
            Err(error) => {
                self.log(format!("card: {error}"));
                return;
            }
        };
        self.shown = None;
        let window = match create(CARD_CLASS, menu) {
            Ok(window) => window,
            Err(error) => {
                self.log(format!("card: {error}"));
                return;
            }
        };
        let now = Instant::now();
        // What it says is also the window's name, for screen readers.
        let name = [&card.spec.title, &card.spec.text, &card.spec.code]
            .into_iter()
            .filter(|text| !text.is_empty())
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(". ");
        self.shown = Some(Shown {
            window,
            card,
            topic,
            at: POINT::default(),
            since: now,
            opened: now,
            until: seconds.map(|seconds| now + Duration::from_secs(seconds)),
            tracked: false,
            settled: false,
        });
        self.show_card(now);
        // SAFETY: Our own window. Only the menu takes the focus: it closes
        // when the user goes elsewhere.
        unsafe {
            let _ = SetWindowTextW(window, &HSTRING::from(name));
            let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
            if menu {
                let _ = SetForegroundWindow(window);
            }
        }
        self.settle();
    }

    /// The same card with other words: it does not come in again.
    fn replace_card(&mut self, spec: Spec<Act>, topic: Topic) {
        let since = self
            .shown
            .as_ref()
            .filter(|shown| shown.topic == topic)
            .map(|shown| shown.since);
        self.open_card(spec, topic, None);
        if let (Some(shown), Some(since)) = (&mut self.shown, since) {
            shown.since = since;
        }
    }

    /// Closes the menu at a press anywhere else, focused or not.
    fn close_left_menu(&mut self) {
        // SAFETY: Reads the state of a button.
        let down = |key: VIRTUAL_KEY| unsafe { GetAsyncKeyState(i32::from(key.0)) } < 0;
        let left = self.shown.as_ref().is_some_and(|shown| {
            let (width, height) = shown.card.size();
            let point = pointer();
            let (x, y) = (point.x - shown.at.x, point.y - shown.at.y);
            shown.topic == Topic::Menu
                && shown.opened.elapsed() > NOT_YET
                && self.press.is_none()
                && !((0..width).contains(&x) && (0..height).contains(&y))
                && (down(VK_LBUTTON) || down(VK_RBUTTON))
        });
        if left && !self.pointer_on_it() {
            self.close_card();
            self.settle();
        }
    }

    /// Whether the pointer is over the buddy's own picture.
    fn pointer_on_it(&self) -> bool {
        let point = pointer();
        let (x, y) = (point.x as f32, point.y as f32);
        (x - self.physics.x).abs() < 12.0 * self.cell
            && y < self.physics.y
            && y > self.physics.y - 18.0 * self.cell
    }

    fn close_card(&mut self) {
        self.shown = None;
    }

    /// Draws the open card where it belongs now, sliding in at first.
    fn show_card(&mut self, now: Instant) {
        const COMING: f32 = 0.16;
        let Some(shown) = &mut self.shown else {
            return;
        };
        let head = self.physics.y - 18.5 * self.cell;
        let at = shown
            .card
            .place(self.physics.x, head, self.physics.y, self.display.work);
        let age = now.duration_since(shown.since).as_secs_f32();
        let coming = if self.options.calm {
            1.0
        } else {
            (age / COMING).clamp(0.0, 1.0)
        };
        if shown.settled && at == shown.at {
            return;
        }
        let ease = 1.0 - (1.0 - coming).powi(3);
        let slide = ((1.0 - ease) * 10.0 * self.display.scale) as i32;
        let result = shown.card.draw(&self.pens).and_then(|()| {
            shown.card.show(
                shown.window,
                POINT {
                    x: at.x,
                    y: at.y + slide,
                },
                ease,
            )
        });
        shown.at = at;
        shown.settled = coming >= 1.0;
        if let Err(error) = result {
            // The next card starts with new pens.
            self.shown = None;
            self.log(format!("card: {error}"));
            if let Ok(pens) = Pens::new() {
                self.pens = pens;
            }
        }
    }

    fn card_hover(&mut self, x: i32, y: i32) {
        let Some(shown) = &mut self.shown else {
            return;
        };
        if !shown.tracked {
            let mut track = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: shown.window,
                dwHoverTime: 0,
            };
            // SAFETY: Describes our own live window.
            shown.tracked = unsafe { TrackMouseEvent(&mut track) }.is_ok();
        }
        let hot = shown.card.hit(x as f32, y as f32);
        if hot != shown.card.hot {
            shown.card.hot = hot;
            shown.settled = false;
        }
    }

    fn card_key(&mut self, key: u16) {
        let Some(shown) = &mut self.shown else {
            return;
        };
        let count = shown.card.choices();
        let act = match key {
            _ if key == VK_ESCAPE.0 => Some(Act::Close),
            _ if key == VK_RETURN.0 => shown.card.hot.and_then(|index| shown.card.act(index)),
            _ if count > 0 && (key == VK_DOWN.0 || key == VK_UP.0) => {
                shown.card.hot = Some(match (shown.card.hot, key == VK_DOWN.0) {
                    (Some(index), true) => (index + 1) % count,
                    (Some(index), false) => (index + count - 1) % count,
                    (None, true) => 0,
                    (None, false) => count - 1,
                });
                shown.settled = false;
                None
            }
            _ => None,
        };
        if let Some(act) = act {
            self.act(act);
        }
    }

    // ---- The menu ----

    #[allow(clippy::too_many_lines)]
    fn open_menu(&mut self, page: Page) {
        let words = self.words();
        let row = |label: &str, act: Act| Row {
            label: label.to_owned(),
            hint: String::new(),
            act,
            line_before: false,
        };
        let hinted = |label: &str, hint: &str, act: Act| Row {
            hint: hint.to_owned(),
            ..row(label, act)
        };
        let mark = |on: bool| if on { "✓" } else { "" };
        let mut rows = Vec::new();
        match page {
            Page::Main => {
                let (seen, all) = self.brain.album();
                rows.push(row(words.chat, Act::Chat(Vec::new())));
                rows.push(hinted(words.trick, &format!("{seen}/{all}"), Act::Trick));
                rows.push(if self.told_to_sleep {
                    row(words.wake, Act::Sleep(false))
                } else {
                    row(words.sleep, Act::Sleep(true))
                });
                let mut helps = Vec::new();
                helps.push(match self.timer {
                    Some((due, _)) => {
                        let left = due.saturating_duration_since(Instant::now());
                        let text = fill(words.timer_off, &[&length(left, words.units)]);
                        row(&text, Act::TimerOff)
                    }
                    None => hinted(words.timer, "›", Act::Page(Page::Timer)),
                });
                helps.push(if self.errand.is_some() {
                    row(words.errand_stop, Act::ErrandOff)
                } else {
                    hinted(words.errand, "›", Act::Page(Page::Errand))
                });
                if let Some(last) = self.closed.last() {
                    helps.push(row(
                        &fill(words.reopen, &[&last.name]),
                        Act::Reopen(Box::new(last.clone())),
                    ));
                }
                helps[0].line_before = true;
                rows.extend(helps);
                rows.push(Row {
                    line_before: true,
                    ..hinted(words.size, "›", Act::Page(Page::Size))
                });
                rows.push(hinted(
                    words.weight,
                    mark(self.options.weight),
                    Act::Weight(!self.options.weight),
                ));
                rows.push(row(words.home, Act::Home));
                rows.push(if self.quiet() {
                    row(words.quiet_off, Act::Quiet(false))
                } else {
                    row(words.quiet, Act::Quiet(true))
                });
                rows.push(Row {
                    line_before: true,
                    ..row(words.connect, Act::Settings)
                });
                rows.push(row(words.hide, Act::Hide));
            }
            Page::Timer => {
                rows.push(hinted(words.back, "‹", Act::Page(Page::Main)));
                for minutes in [5u64, 10, 25, 45, 60] {
                    let time = length(Duration::from_secs(minutes * 60), words.units);
                    rows.push(row(&time, Act::Timer(minutes)));
                }
                rows[1].line_before = true;
            }
            Page::Errand => {
                rows.push(hinted(words.back, "‹", Act::Page(Page::Main)));
                rows.push(Row {
                    line_before: true,
                    ..row(words.errand_sleep, Act::Errand(Finally::Sleep))
                });
                rows.push(row(words.errand_off, Act::Errand(Finally::ShutDown)));
            }
            Page::Size => {
                rows.push(hinted(words.back, "‹", Act::Page(Page::Main)));
                for (label, size) in [(words.small, 2.0), (words.medium, 3.0), (words.large, 4.0)] {
                    let on = (self.options.size - size).abs() < 0.1;
                    rows.push(hinted(label, mark(on), Act::Size(size)));
                }
                rows[1].line_before = true;
            }
        }
        let spec = Spec {
            rows,
            width: 256.0,
            ..Default::default()
        };
        self.walk = None;
        self.replace_card(spec, Topic::Menu);
    }

    fn save(&mut self, key: &'static str, value: serde_json::Value) {
        self.requests.push(Request::Save(key, value));
    }

    #[allow(clippy::too_many_lines)]
    fn act(&mut self, act: Act) {
        let words = self.words();
        if let Act::Page(page) = act {
            self.open_menu(page);
            return;
        }
        self.close_card();
        match act {
            Act::Close | Act::Page(_) => {}
            Act::Answer(ask, answer) => {
                if let Err(error) = self.desk.answer(&ask, answer) {
                    self.log(format!("the answer did not reach the hook: {error}"));
                }
                self.aside.insert(ask.key.clone());
                match answer {
                    Answer::Elsewhere => desktop::activate(ask.window),
                    Answer::Deny => self.brain.play("nod-happy"),
                    Answer::Allow | Answer::Always => self.brain.play("salute-happy"),
                }
                self.look_again = true;
            }
            Act::Window(window) => desktop::activate(window),
            Act::Chat(files) => self.chat(files),
            Act::Trick => {
                self.told_to_sleep = false;
                self.settle();
                self.brain.trick();
                self.keep();
                return;
            }
            Act::Sleep(sleep) => {
                self.told_to_sleep = sleep;
                if !sleep {
                    self.brain.play("wake");
                }
            }
            Act::Timer(minutes) => {
                let time = Duration::from_secs(minutes * 60);
                self.timer = Some((Instant::now() + time, minutes));
                self.brain.play("salute-happy");
                self.say(&fill(words.timer_set, &[&length(time, words.units)]), "", 4);
            }
            Act::TimerOff => self.timer = None,
            Act::Errand(then) => {
                self.errand = Some(Errand::new(then));
                // SAFETY: Only keeps the PC on, until `stop_errand`.
                unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED) };
                self.brain.play("salute-happy");
                self.say(words.errand_set, "", 6);
            }
            Act::ErrandOff => {
                self.stop_errand();
                self.brain.play("nod-happy");
            }
            Act::Reopen(program) => {
                self.closed.retain(|old| *old != *program);
                if program.start() {
                    self.brain.play("swing-wand");
                } else {
                    self.brain.play("sorry");
                    self.log(format!("could not reopen {}", program.name));
                }
            }
            Act::Quiet(quiet) => {
                self.quiet_until = quiet.then(|| Instant::now() + Duration::from_secs(3600));
            }
            Act::Size(size) => self.save(
                "buddySize",
                json!(if size < 2.5 {
                    "small"
                } else if size > 3.5 {
                    "large"
                } else {
                    "medium"
                }),
            ),
            Act::Weight(weight) => {
                self.physics.weight = weight;
                self.options.weight = weight;
                self.save("buddyWeight", json!(weight));
            }
            Act::Home => {
                let (x, _) = home(&self.display);
                if self.options.calm {
                    self.physics.x = x;
                } else {
                    self.stand = None;
                    self.fall();
                    self.walk = Some(x);
                }
            }
            Act::Settings => self.requests.push(Request::Settings),
            Act::Hide => {
                self.keep();
                self.save("mascot", json!(false));
            }
            Act::Connect(agent) => {
                self.save(
                    match agent {
                        Agent::Claude => "buddyClaude",
                        Agent::Codex => "buddyCodex",
                    },
                    json!(true),
                );
                self.brain.cheer();
                self.say(words.offer_done, "", 8);
            }
            Act::Clean(link, clean) => {
                // Only if that link is still what was copied.
                if desktop::copied(self.window).as_deref() == Some(&link)
                    && desktop::copy(self.window, &clean)
                {
                    self.brain.play("sweep-focused");
                    self.say(words.link_done, "", 3);
                }
            }
            Act::Holders(files) => {
                let held = desktop::holders(&files);
                if held.is_empty() {
                    self.say(words.file_free, "", 8);
                } else {
                    self.say(&fill(words.file_held, &[&held.join(", ")]), "", 20);
                }
            }
        }
        self.settle();
    }

    // ---- Its picture ----

    fn draw(&mut self) {
        let mut pose = self.brain.pose(self.options.skin.resting_arm);
        pose.turn += self.physics.turn;
        let (left, top) = (
            (self.physics.x - HALF_WIDTH * self.cell).floor(),
            (self.physics.y - ABOVE * self.cell).floor(),
        );
        self.canvas.clear();
        draw(
            &mut self.canvas,
            &self.options.skin,
            &pose,
            self.cell,
            self.physics.x - left,
            self.physics.y - top,
        );
        self.surface.fill(&self.canvas.pixels);
        let at = POINT {
            x: left as i32,
            y: top as i32,
        };
        let size = (self.surface.width, self.surface.height);
        if let Err(error) = card::push(self.window, self.surface.dc, at, size, 1.0) {
            self.log(format!("could not draw: {error}"));
        }
    }
}

/// Its first place: at the right of the floor, out of the way.
fn home(display: &Display) -> (f32, f32) {
    let work = display.work;
    (
        work.right as f32 - 170.0 * display.scale,
        work.bottom as f32,
    )
}

impl Drop for App {
    fn drop(&mut self) {
        self.shown = None;
        if self.errand.is_some() {
            self.stop_errand();
        }
        self.options.guard_focus = false;
        self.options.clean_links = false;
        self.watch();
        // SAFETY: Our own hook and window, released once on their thread.
        unsafe {
            let _ = UnhookWinEvent(self.hook);
            let _ = RevokeDragDrop(self.window);
            let _ = DestroyWindow(self.window);
        }
    }
}
