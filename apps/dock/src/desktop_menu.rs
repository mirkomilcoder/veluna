//! The menu of a right-click on the empty desktop, in Veluna's glass.
//!
//! `veluna_hook.dll` runs on the one thread of Explorer the desktop lives on,
//! and asks for the menu here (`veluna_desktop_proc`); nothing watches the
//! mouse anywhere else. Icons have a menu of their own (`file_menu`). A
//! right-click with Shift keeps Windows' menu, which is also the last row.

use std::{
    cell::RefCell,
    sync::OnceLock,
    time::{Duration, Instant},
};

use veluna_config::Language;
use veluna_shell::{
    desktop_icons::desktop_list,
    desktop_view::{self, Sort, State, Task},
};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
        System::LibraryLoader::{GetProcAddress, LoadLibraryW},
        UI::WindowsAndMessaging::{
            GetWindowThreadProcessId, HHOOK, IsWindow, PostThreadMessageW, RegisterWindowMessageW,
            SetWindowsHookExW, UnhookWindowsHookEx, WH_MOUSE, WM_NULL,
        },
    },
    core::{HSTRING, s, w},
};

use crate::menu::{Entry, MenuItem};

/// What the hook posts the dock: `lParam` is the place on screen.
pub fn message() -> u32 {
    static MESSAGE: OnceLock<u32> = OnceLock::new();
    // SAFETY: Registers a constant name.
    *MESSAGE.get_or_init(|| unsafe { RegisterWindowMessageW(w!("Veluna.DesktopMenu")) })
}

struct Hook {
    hook: HHOOK,
    list: HWND,
    thread: u32,
}

#[derive(Default)]
struct Watch {
    hook: Option<Hook>,
    tried: Option<Instant>,
}

thread_local! {
    /// Owned by the dock's UI thread.
    static WATCH: RefCell<Watch> = RefCell::default();
}

/// Called after every event: takes the desktop's right-click, or gives it
/// back. A new Explorer has a new desktop, which is taken again.
pub fn set_enabled(on: bool, dock: HWND) {
    WATCH.with_borrow_mut(|watch| {
        // SAFETY: Read-only query.
        let lives = |hook: &Hook| unsafe { IsWindow(Some(hook.list)) }.as_bool();
        if on && watch.hook.as_ref().is_some_and(lives) {
            return;
        }
        if let Some(old) = watch.hook.take() {
            // SAFETY: Our own hook, removed once. The message wakes the
            // thread, which then lets go of the library.
            unsafe {
                let _ = UnhookWindowsHookEx(old.hook);
                let _ = PostThreadMessageW(old.thread, WM_NULL, WPARAM(0), LPARAM(0));
            }
        }
        let again = Duration::from_secs(3);
        if !on || watch.tried.is_some_and(|tried| tried.elapsed() < again) {
            return;
        }
        watch.tried = Some(Instant::now());
        watch.hook = install();
        if watch.hook.is_some() {
            veluna_shell::log::line("desktop menu: ready");
            crate::file_menu::start(dock);
        }
    });
}

fn install() -> Option<Hook> {
    let path = std::env::current_exe()
        .ok()?
        .with_file_name("veluna_hook.dll");
    if !path.is_file() {
        return None;
    }
    let list = desktop_list()?;
    message();
    // SAFETY: The library stays loaded while the dock runs, and the
    // procedure has the `HOOKPROC` signature (`crates/veluna-hook`).
    unsafe {
        let thread = GetWindowThreadProcessId(list, None);
        let library = LoadLibraryW(&HSTRING::from(path.as_os_str())).ok()?;
        let procedure = GetProcAddress(library, s!("veluna_desktop_proc"))?;
        let procedure = std::mem::transmute::<
            unsafe extern "system" fn() -> isize,
            unsafe extern "system" fn(i32, WPARAM, LPARAM) -> LRESULT,
        >(procedure);
        let hook =
            SetWindowsHookExW(WH_MOUSE, Some(procedure), Some(library.into()), thread).ok()?;
        Some(Hook { hook, list, thread })
    }
}

/// What a row of the menu asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Choice {
    Desktop(Task),
    Wallpaper,
    Settings,
    Display,
    Terminal,
}

fn pick(uz: &'static str, ru: &'static str, en: &'static str) -> &'static str {
    match crate::strings::language() {
        Language::Uz => uz,
        Language::Ru => ru,
        _ => en,
    }
}

/// The rows, and what each command stands for.
pub fn rows(state: State, can_paste: bool, at: POINT) -> (Vec<MenuItem>, Vec<Choice>) {
    let mut choices: Vec<Choice> = Vec::new();
    let mut command = |choice: Choice| {
        choices.push(choice);
        choices.len() as u32
    };
    let at = (at.x, at.y);
    let mut task = |task: Task| command(Choice::Desktop(task));

    let folder = pick("Yangi jild", "Новая папка", "New folder");
    let text = pick("Yangi matn", "Новый текст", "New text");
    let new_text: MenuItem = Entry::action(
        task(Task::NewText(text.into(), at)),
        '\u{E8A5}',
        pick("Yangi matn fayli", "Новый текстовый файл", "New text file"),
    )
    .into();
    let new_folder =
        Entry::action(task(Task::NewFolder(folder.into(), at)), '\u{E8F4}', folder).into();
    let paste = Entry::action(
        task(Task::Paste),
        '\u{E77F}',
        pick("Qo‘yish", "Вставить", "Paste"),
    )
    .enabled(can_paste)
    .into();

    let sorts = [
        (Sort::Name, pick("Nomi", "Имя", "Name")),
        (Sort::Kind, pick("Turi", "Тип", "Kind")),
        (
            Sort::Modified,
            pick("O‘zgargan sanasi", "Дата изменения", "Date modified"),
        ),
        (Sort::Size, pick("Hajmi", "Размер", "Size")),
    ]
    .map(|(sort, label)| {
        Entry::choice(task(Task::Sort(sort)), label, state.sort == Some(sort)).into()
    });
    let mut icons: Vec<MenuItem> = [
        (96, pick("Katta", "Крупные", "Large")),
        (48, pick("O‘rtacha", "Обычные", "Medium")),
        (32, pick("Kichik", "Мелкие", "Small")),
    ]
    .map(|(size, label)| {
        Entry::choice(task(Task::IconSize(size)), label, state.size == size).into()
    })
    .into();
    icons.push(MenuItem::Separator);
    icons.push(
        Entry::choice(
            task(Task::Arrange(!state.arranged)),
            pick(
                "O‘zi tartiblansin",
                "Упорядочивать автоматически",
                "Arrange automatically",
            ),
            state.arranged,
        )
        .into(),
    );
    icons.push(
        Entry::choice(
            task(Task::Grid(!state.on_grid)),
            pick("To‘r bo‘yicha", "Выровнять по сетке", "Align to grid"),
            state.on_grid,
        )
        .into(),
    );
    let refresh = Entry::action(
        task(Task::Refresh),
        '\u{E72C}',
        pick("Yangilash", "Обновить", "Refresh"),
    )
    .into();
    let windows = Entry::action(
        task(Task::WindowsMenu(at)),
        '\u{E712}',
        pick("Windows menyusi", "Меню Windows", "Windows menu"),
    )
    .into();

    let items = vec![
        new_folder,
        new_text,
        paste,
        MenuItem::Separator,
        Entry::submenu(
            '\u{E8CB}',
            pick("Saralash", "Сортировка", "Sort by"),
            sorts.into(),
        )
        .into(),
        Entry::submenu('\u{E8A9}', pick("Belgilar", "Значки", "Icons"), icons).into(),
        refresh,
        MenuItem::Separator,
        Entry::action(
            command(Choice::Wallpaper),
            '\u{E771}',
            pick("Fonni almashtirish…", "Сменить обои…", "Change wallpaper…"),
        )
        .into(),
        Entry::action(
            command(Choice::Display),
            '\u{E7F4}',
            pick("Ekran sozlamalari", "Параметры экрана", "Display settings"),
        )
        .into(),
        Entry::action(
            command(Choice::Settings),
            '\u{E713}',
            pick("Veluna sozlamalari", "Настройки Veluna", "Veluna settings"),
        )
        .into(),
        MenuItem::Separator,
        Entry::action(
            command(Choice::Terminal),
            '\u{E756}',
            pick(
                "Terminalda ochish",
                "Открыть в терминале",
                "Open in terminal",
            ),
        )
        .into(),
        windows,
    ];
    (items, choices)
}

/// A PowerShell window in the desktop's folder.
pub fn open_terminal() {
    use std::os::windows::process::CommandExt;
    const NEW_CONSOLE: u32 = 0x10;
    let Some(folder) = desktop_view::folder() else {
        return;
    };
    let in_terminal = std::process::Command::new("wt.exe")
        .arg("-d")
        .arg(&folder)
        .spawn();
    if in_terminal.is_err() {
        let started = std::process::Command::new("powershell.exe")
            .arg("-NoLogo")
            .current_dir(&folder)
            .creation_flags(NEW_CONSOLE)
            .spawn();
        if let Err(error) = started {
            veluna_shell::log::line(&format!("desktop menu: terminal: {error}"));
        }
    }
}

#[cfg(test)]
mod tests;
