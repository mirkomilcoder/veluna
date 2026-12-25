//! What Setup says, in the language Windows is shown in.

use std::fmt;

use windows::Win32::Globalization::GetUserDefaultUILanguage;

/// The reasons not to install that a user can do something about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// This program came without its zip, or cut short.
    Empty,
    /// Veluna, or Setup itself, still runs.
    Running,
    /// An update of Veluna is being put in place right now.
    Updating,
}

impl fmt::Display for Stop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(words().stop(*self))
    }
}

impl std::error::Error for Stop {}

pub struct Words {
    pub about: &'static str,
    pub install: &'static str,
    pub working: &'static str,
    pub ready: &'static str,
    pub close: &'static str,
    pub failed: &'static str,
    pub again: &'static str,
    pub webview: &'static str,
    pub webview_link: &'static str,
    empty: &'static str,
    running: &'static str,
    updating: &'static str,
}

impl Words {
    fn stop(&self, stop: Stop) -> &'static str {
        match stop {
            Stop::Empty => self.empty,
            Stop::Running => self.running,
            Stop::Updating => self.updating,
        }
    }
}

const UZBEK: Words = Words {
    about: "Faqat sizning hisobingizga o'rnatiladi.\nAdministrator huquqi kerak emas.",
    install: "O'rnatish",
    working: "O'rnatilmoqda…",
    ready: "Tayyor",
    close: "Yopish",
    failed: "O'rnatib bo'lmadi",
    again: "Qayta urinish",
    webview: "Sozlamalar oynasi uchun WebView2 kerak.",
    webview_link: "Microsoft sahifasini ochish",
    empty: "Fayl to'liq emas. Veluna-Setup.exe ni qaytadan yuklab oling.",
    running: "Veluna hali yopilmadi. Ochiq oynalarini yopib, qayta urinib ko'ring.",
    updating: "Veluna hozir yangilanmoqda. Bir daqiqadan keyin qayta urinib ko'ring.",
};

const RUSSIAN: Words = Words {
    about: "Устанавливается только для вас.\nПрава администратора не нужны.",
    install: "Установить",
    working: "Установка…",
    ready: "Готово",
    close: "Закрыть",
    failed: "Не удалось установить",
    again: "Повторить",
    webview: "Для окна настроек нужен WebView2.",
    webview_link: "Открыть страницу Microsoft",
    empty: "Файл неполный. Скачайте Veluna-Setup.exe ещё раз.",
    running: "Veluna ещё не закрылась. Закройте её окна и повторите.",
    updating: "Veluna сейчас обновляется. Повторите через минуту.",
};

const ENGLISH: Words = Words {
    about: "Installs for your account only.\nNo administrator rights needed.",
    install: "Install",
    working: "Installing…",
    ready: "Ready",
    close: "Close",
    failed: "Could not install",
    again: "Try again",
    webview: "The settings window needs WebView2.",
    webview_link: "Open Microsoft's page",
    empty: "This file is incomplete. Download Veluna-Setup.exe again.",
    running: "Veluna has not closed yet. Close its windows and try again.",
    updating: "Veluna is updating right now. Try again in a minute.",
};

pub fn words() -> &'static Words {
    // SAFETY: Read-only query.
    let language = unsafe { GetUserDefaultUILanguage() };
    // The low ten bits are the language, the rest its region or script.
    match language & 0x3FF {
        0x43 => &UZBEK,
        0x19 => &RUSSIAN,
        _ => &ENGLISH,
    }
}
