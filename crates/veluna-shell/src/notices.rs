//! The notifications Windows keeps for the user, for Veluna's own list of
//! them: read from the same database as the badges (`app_badges`), taken away
//! through Windows' notification listener, and opened as Windows opens them.
//!
//! Their text stays in memory while the list is open; it is never logged.

use std::{collections::HashMap, sync::OnceLock};

use windows::{
    Data::Xml::Dom::{XmlDocument, XmlElement},
    UI::Notifications::Management::UserNotificationListener,
    Win32::{
        Foundation::PROPERTYKEY,
        System::{
            Com::{CLSCTX_LOCAL_SERVER, CLSIDFromString, CoAllowSetForegroundWindow, CoCreateInstance, CoTaskMemFree},
            Registry::{HKEY_CLASSES_ROOT, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RegGetValueW},
        },
        UI::{
            Notifications::INotificationActivationCallback,
            Shell::{
                IShellItem2, SHCreateItemFromParsingName, SHLoadIndirectString,
                SIGDN_NORMALDISPLAY,
            },
        },
    },
    core::{GUID, HSTRING, Interface, PCWSTR, PWSTR, h},
};

use crate::{app_badges::Database, desktop_icons::Mta, launcher};

/// How many are listed, the newest first.
const MOST: usize = 60;

/// `System.AppUserModel.ToastActivatorCLSID`.
const ACTIVATOR: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x9f4c_2855_9f79_4b39_a8d0_e1d4_2de1_d5f3),
    pid: 26,
};

/// What a click on it does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Open {
    App,
    /// An address the app asked Windows to open.
    Link(String),
    /// What the app wants to be told.
    Told(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub id: u32,
    /// The app's AppUserModelID.
    pub app: String,
    /// The app's name, or the web site's a browser speaks for.
    pub name: String,
    pub title: String,
    pub body: String,
    /// When it came, as a FILETIME.
    pub at: i64,
    pub open: Open,
}

/// Whether Windows' notifications can be read here at all.
pub fn readable() -> bool {
    static READABLE: OnceLock<bool> = OnceLock::new();
    *READABLE.get_or_init(|| database().is_some_and(|database| database.notices(1).is_some()))
}

fn database() -> Option<Database> {
    Database::open(&crate::app_badges::database_path()?)
}

/// The notifications, the newest first.
#[must_use]
pub fn list() -> Vec<Notice> {
    let Some(rows) = database().and_then(|database| database.notices(MOST)) else {
        return Vec::new();
    };
    let mut names = HashMap::new();
    rows.into_iter()
        .filter_map(|row| {
            let (title, body, open) = parse(&row.payload)?;
            let name = if row.sender.is_empty() {
                names
                    .entry(row.app.clone())
                    .or_insert_with(|| app_name(&row.app))
                    .clone()
            } else {
                row.sender
            };
            Some(Notice { id: row.id, name, app: row.app, title, body, at: row.at, open })
        })
        .collect()
}

/// The title, the rest of the text and what a click does; `None` for one
/// without a word to show.
fn parse(payload: &str) -> Option<(String, String, Open)> {
    let document = XmlDocument::new().ok()?;
    // Some apps leave a byte order mark or a zero at the ends.
    let payload = payload.trim_matches(['\u{feff}', '\0']).trim();
    document.LoadXml(&HSTRING::from(payload)).ok()?;
    let attribute = |element: &XmlElement, name: &HSTRING| {
        element.GetAttribute(name).map(|text| text.to_string()).unwrap_or_default()
    };
    let texts = document.GetElementsByTagName(h!("text")).ok()?;
    let mut lines = Vec::new();
    for index in 0..texts.Length().ok()? {
        let Ok(element) = texts.Item(index).and_then(|node| node.cast::<XmlElement>()) else {
            continue;
        };
        // "via Chrome": the app is named already.
        if attribute(&element, h!("placement")).eq_ignore_ascii_case("attribution") {
            continue;
        }
        let text = element.InnerText().map(|text| text.to_string()).unwrap_or_default();
        let text = text.trim();
        if !text.is_empty() {
            lines.push(text.to_owned());
        }
    }
    if lines.is_empty() {
        return None;
    }
    let title = lines.remove(0);
    let toast = document.DocumentElement().ok()?;
    let launch = attribute(&toast, h!("launch"));
    let open = if launch.is_empty() {
        Open::App
    } else if attribute(&toast, h!("activationType")).eq_ignore_ascii_case("protocol") {
        Open::Link(launch)
    } else {
        Open::Told(launch)
    };
    Some((title, lines.join("\n"), open))
}

/// When a notification came, on this PC's clock.
pub struct Came {
    /// Days since 1 January 1970.
    pub day: i64,
    pub year: i32,
    pub month: u32,
    pub date: u32,
    /// The time as the user writes it.
    pub time: String,
}

#[must_use]
pub fn came(at: i64) -> Option<Came> {
    use windows::Win32::{
        Foundation::{FILETIME, SYSTEMTIME},
        Globalization::{GetTimeFormatEx, TIME_NOSECONDS},
        Storage::FileSystem::FileTimeToLocalFileTime,
    };
    let at = u64::try_from(at).ok().filter(|at| *at > 0)?;
    let from = FILETIME { dwLowDateTime: at as u32, dwHighDateTime: (at >> 32) as u32 };
    let mut local = FILETIME::default();
    // SAFETY: Both structures live for the call.
    unsafe { FileTimeToLocalFileTime(&from, &mut local) }.ok()?;
    let ticks = i64::from(local.dwHighDateTime) << 32 | i64::from(local.dwLowDateTime);
    let seconds = ticks / 10_000_000 - 11_644_473_600;
    let (day, second) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    let (year, month, date) = civil(day);
    let clock = SYSTEMTIME {
        wHour: (second / 3600) as u16,
        wMinute: (second / 60 % 60) as u16,
        ..Default::default()
    };
    let mut buffer = [0u16; 32];
    // SAFETY: The buffer lives for the call, which returns the length with its
    // terminator.
    let len = unsafe {
        GetTimeFormatEx(None, TIME_NOSECONDS, Some(&clock), None, Some(&mut buffer))
    };
    let time = String::from_utf16_lossy(&buffer[..(len - 1).max(0) as usize]);
    Some(Came { day, year, month, date, time })
}

/// The date `day` days after 1 January 1970 (Howard Hinnant's algorithm).
fn civil(day: i64) -> (i32, u32, u32) {
    let z = day + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year as i32, month as u32, (doy - (153 * mp + 2) / 5 + 1) as u32)
}

/// Where the shell keeps an app of this ID.
#[must_use]
pub fn app_path(app: &str) -> String {
    format!(r"shell:AppsFolder\{app}")
}

fn app_item(app: &str) -> Option<IShellItem2> {
    // SAFETY: The string lives for the call.
    unsafe { SHCreateItemFromParsingName(&HSTRING::from(app_path(app)), None).ok() }
}

/// # Safety
/// `text` was allocated by the shell for the caller.
unsafe fn take_string(text: PWSTR) -> String {
    // SAFETY: As promised above; freed once.
    unsafe {
        let copy = text.to_string().unwrap_or_default();
        CoTaskMemFree(Some(text.0.cast()));
        copy
    }
}

fn app_name(app: &str) -> String {
    let shell = app_item(app).and_then(|item| {
        // SAFETY: The shell allocates the string, which `take_string` frees.
        unsafe { item.GetDisplayName(SIGDN_NORMALDISPLAY).ok().map(|name| take_string(name)) }
    });
    shell
        .filter(|name| !name.is_empty())
        .or_else(|| registered(app, "DisplayName").map(|name| resolved(&name)))
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| short_name(app))
}

/// The readable end of an ID nobody gave a name: `Company.Product` is
/// `Product`.
fn short_name(app: &str) -> String {
    let app = app.split('!').next().unwrap_or(app);
    let app = app.split('_').next().unwrap_or(app);
    if let Some(program) = std::path::Path::new(app).file_stem()
        && app.to_ascii_lowercase().ends_with(".exe")
    {
        return program.to_string_lossy().into_owned();
    }
    app.rsplit(['.', '\\']).find(|part| !part.is_empty()).unwrap_or(app).to_owned()
}

/// A picture file an app without a Start menu entry registered.
#[must_use]
pub fn registered_icon(app: &str) -> Option<String> {
    registered(app, "IconUri").filter(|path| std::path::Path::new(path).is_file())
}

/// A value the app registered for its notifications.
fn registered(app: &str, value: &str) -> Option<String> {
    let mut buffer = [0u16; 512];
    let mut size = size_of_val(&buffer) as u32;
    let key = HSTRING::from(format!(r"AppUserModelId\{app}"));
    // SAFETY: The strings and the buffer live for the call, which is told the
    // buffer's size in bytes.
    unsafe {
        RegGetValueW(
            HKEY_CLASSES_ROOT,
            &key,
            &HSTRING::from(value),
            RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut size),
        )
        .ok()
        .ok()?;
    }
    let text = String::from_utf16_lossy(&buffer[..(size as usize / 2).min(buffer.len())]);
    Some(text.trim_end_matches('\0').to_owned()).filter(|text| !text.is_empty())
}

/// `@{…}` and `@file,-1` name a text in the user's language.
fn resolved(text: &str) -> String {
    if !text.starts_with('@') {
        return text.to_owned();
    }
    let mut buffer = [0u16; 512];
    // SAFETY: The string and the buffer live for the call.
    match unsafe { SHLoadIndirectString(&HSTRING::from(text), &mut buffer, None) } {
        Ok(()) => {
            let end = buffer.iter().position(|unit| *unit == 0).unwrap_or(buffer.len());
            String::from_utf16_lossy(&buffer[..end])
        }
        Err(_) => String::new(),
    }
}

fn background(name: &str, work: impl FnOnce() -> windows::core::Result<()> + Send + 'static) {
    let label = name.to_owned();
    let _ = std::thread::Builder::new().name(format!("veluna-{name}")).spawn(move || {
        let _com = Mta::enter();
        if let Err(error) = work() {
            crate::log::line(&format!("notifications: {label}: {}", error.code()));
        }
    });
}

/// Takes one away, from Windows' own list too.
pub fn remove(id: u32) {
    background("notice-gone", move || UserNotificationListener::Current()?.RemoveNotification(id));
}

/// Takes all of them away.
pub fn clear() {
    background("notices-gone", || UserNotificationListener::Current()?.ClearNotifications());
}

/// Opens what it is about, as a click on it in Windows does, and takes it
/// away. An app that cannot be told is simply opened.
pub fn open(notice: Notice) {
    background("notice-open", move || {
        match &notice.open {
            Open::Link(address) if launcher::open(address).is_ok() => {}
            Open::Told(what) if tell(&notice.app, what).is_ok() => {}
            _ => {
                if let Err(error) = launcher::open(&app_path(&notice.app)) {
                    crate::log::line(&format!("notifications: {}: {error}", notice.app));
                }
            }
        }
        UserNotificationListener::Current()?.RemoveNotification(notice.id)
    });
}

/// Hands `what` to the object the app registered for its notifications.
fn tell(app: &str, what: &str) -> windows::core::Result<()> {
    // SAFETY: Strings live for the calls; the object is the app's own server.
    unsafe {
        let class = match registered(app, "CustomActivator") {
            Some(text) => CLSIDFromString(&HSTRING::from(text))?,
            None => app_item(app)
                .ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?
                .GetCLSID(&ACTIVATOR)?,
        };
        let callback: INotificationActivationCallback =
            CoCreateInstance(&class, None, CLSCTX_LOCAL_SERVER)?;
        // It comes to the front only if it is let.
        let _ = CoAllowSetForegroundWindow(&callback, None);
        let (app, what) = (HSTRING::from(app), HSTRING::from(what));
        callback.Activate(PCWSTR(app.as_ptr()), PCWSTR(what.as_ptr()), &[])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notification_gives_its_words_and_what_it_opens() {
        let (title, body, open) = parse(
            r#"<toast launch="ms-photos:x" activationType="protocol"><visual><binding template="ToastGeneric">
            <text> Rasm </text><text>Birinchi &amp; ikkinchi</text><text></text><text placement="attribution">chrome</text>
            <text><![CDATA[Uchinchi]]></text></binding></visual></toast>"#,
        )
        .unwrap();
        assert_eq!((title.as_str(), body.as_str()), ("Rasm", "Birinchi & ikkinchi\nUchinchi"));
        assert_eq!(open, Open::Link("ms-photos:x".into()));
        let (.., open) = parse("<toast launch='a=1'><visual><binding><text>A</text></binding></visual></toast>\0").unwrap();
        assert_eq!(open, Open::Told("a=1".into()));
        let (.., open) = parse("<toast><visual><binding><text>A</text></binding></visual></toast>").unwrap();
        assert_eq!(open, Open::App);
        assert_eq!(parse("<toast><visual/></toast>"), None);
        assert_eq!(parse("<toast"), None);
    }

    #[test]
    fn days_become_dates() {
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(19_782), (2024, 2, 29));
        assert_eq!(civil(20_812), (2026, 12, 25));
        assert_eq!(civil(-1), (1969, 12, 31));
    }

    #[test]
    fn an_app_without_a_name_is_called_by_its_id() {
        assert_eq!(short_name("Microsoft.ScreenSketch_8wekyb3d8bbwe!App"), "ScreenSketch");
        assert_eq!(short_name("Chrome"), "Chrome");
        assert_eq!(short_name(r"{1AC1}\WindowsPowerShell\v1.0\powershell.exe"), "powershell");
    }

    #[test]
    #[ignore = "Reads this PC's notifications; prints only how many there are"]
    fn this_pcs_notifications_are_read() {
        let _com = Mta::enter();
        let started = std::time::Instant::now();
        let all = list();
        println!("{} in {:?}", all.len(), started.elapsed());
        for notice in &all {
            println!("{} {} {}", notice.id, notice.name, matches!(notice.open, Open::App));
        }
        assert!(readable());
        assert!(all.windows(2).all(|pair| pair[0].at >= pair[1].at));
    }
}
