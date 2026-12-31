//! The Dock's icons on glass of the living wallpaper (`living_icons`).

use std::cell::RefCell;

use veluna_config::{Config, IconTileStyle};
use veluna_shell::{
    icons::IconImage,
    living_icons::{self, LOOKS, Sheet, Sign},
    recycle_bin, tiles,
};

const SHEETS: [&[u8]; LOOKS.len()] = [
    include_bytes!("../../../assets/shisha/dawn.jpg"),
    include_bytes!("../../../assets/shisha/noon.jpg"),
    include_bytes!("../../../assets/shisha/dusk.jpg"),
    include_bytes!("../../../assets/shisha/evening.jpg"),
    include_bytes!("../../../assets/shisha/night.jpg"),
    include_bytes!("../../../assets/shisha/rest.jpg"),
    include_bytes!("../../../assets/shisha/ocean.jpg"),
    include_bytes!("../../../assets/shisha/emerald.jpg"),
    include_bytes!("../../../assets/shisha/violet.jpg"),
    include_bytes!("../../../assets/shisha/silver.jpg"),
];

const FOLDERS: [&[u8]; LOOKS.len()] = [
    include_bytes!("../../../assets/shisha/papka/dawn.ico"),
    include_bytes!("../../../assets/shisha/papka/noon.ico"),
    include_bytes!("../../../assets/shisha/papka/dusk.ico"),
    include_bytes!("../../../assets/shisha/papka/evening.ico"),
    include_bytes!("../../../assets/shisha/papka/night.ico"),
    include_bytes!("../../../assets/shisha/papka/rest.ico"),
    include_bytes!("../../../assets/shisha/papka/ocean.ico"),
    include_bytes!("../../../assets/shisha/papka/emerald.ico"),
    include_bytes!("../../../assets/shisha/papka/violet.ico"),
    include_bytes!("../../../assets/shisha/papka/silver.ico"),
];

/// The glass folder for the desktop, where the user wants it.
pub fn folder(config: &Config) -> Option<veluna_shell::folder_look::Look> {
    let look = look(config).filter(|_| config.glass_folders)?;
    Some(veluna_shell::folder_look::Look {
        name: LOOKS[look],
        icon: FOLDERS[look],
    })
}

thread_local! {
    /// The sheet in use while icons are drawn; five megabytes are not kept
    /// for the hours in between.
    static OPEN: RefCell<Option<(usize, Option<Sheet>)>> = const { RefCell::new(None) };
}

/// The wallpaper's look now, when the icons are to be of its glass.
pub fn look(config: &Config) -> Option<usize> {
    (config.live_wallpaper && config.icon_tiles && config.icon_tile_style == IconTileStyle::Glass)
        .then(|| {
            // SAFETY: Only reads the clock.
            let now = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
            let hour = f32::from(now.wHour) + f32::from(now.wMinute) / 60.0;
            living_icons::look(config.live_wallpaper_world, hour)
        })
}

fn with<T>(look: usize, read: impl FnOnce(&Sheet) -> T) -> Option<T> {
    OPEN.with(|open| {
        let mut open = open.borrow_mut();
        if open.as_ref().is_none_or(|(known, _)| *known != look) {
            *open = Some((look, SHEETS.get(look).and_then(|jpeg| Sheet::read(jpeg))));
        }
        open.as_ref()?.1.as_ref().map(read)
    })
}

/// The icons are drawn: the sheet goes.
pub fn rest() {
    OPEN.with(|open| *open.borrow_mut() = None);
}

pub fn sign(look: usize, sign: Sign, side: u32, scale_percent: u32) -> Option<IconImage> {
    with(look, |sheet| sheet.sign(sign, side, scale_percent))
}

pub fn icon(
    look: usize,
    id: &str,
    full: bool,
    image: &IconImage,
    glyph: &tiles::Glyph,
    side: u32,
    scale_percent: u32,
) -> Option<IconImage> {
    let own = if id.eq_ignore_ascii_case(recycle_bin::PARSING_NAME) {
        Some(if full { Sign::FullBin } else { Sign::Bin })
    } else {
        Sign::of(id)
    };
    with(look, |sheet| match own {
        Some(own) => sheet.sign(own, side, scale_percent),
        None => sheet.logo(id, image, glyph, side, scale_percent),
    })
}

/// Where Launchpad and the search find the sheet in use: they are a program
/// of their own, and need not carry all of them.
pub fn share(look: usize) {
    static SHARED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(usize::MAX);
    if SHARED.swap(look, std::sync::atomic::Ordering::Relaxed) == look || cfg!(test) {
        return;
    }
    let (Some(path), Some(jpeg)) = (living_icons::shared(), SHEETS.get(look)) else {
        return;
    };
    let _ = std::thread::Builder::new()
        .name("veluna-shisha".into())
        .spawn(move || {
            if std::fs::read(&path).is_ok_and(|old| old == *jpeg) {
                return;
            }
            // Whole or not at all: another program may be reading it.
            let new = path.with_extension("yangi");
            if std::fs::write(&new, jpeg).is_ok() {
                let _ = std::fs::rename(new, path);
            }
        });
}
