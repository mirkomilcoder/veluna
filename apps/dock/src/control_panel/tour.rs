//! Opens the real panel on this PC, uses it, and saves what it looks like.
//! It never switches a radio, joins or leaves a network.
//!
//! `VELUNA_SHOTS=<folder> cargo test -p veluna control_panel::tour -- --ignored`

use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use windows::Win32::{
    Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC,
        DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC, SRCCOPY, SelectObject,
    },
    UI::WindowsAndMessaging::{DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, TranslateMessage},
};

use super::*;

fn pump(panel: &mut ControlPanel, gfx: &Gfx, time: Duration) -> Result<()> {
    let until = Instant::now() + time;
    while Instant::now() < until {
        let mut message = MSG::default();
        // SAFETY: An ordinary message loop on this thread.
        unsafe {
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        panel.handle(gfx, Event::StateChanged)?;
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(())
}

/// Lets a made-up state settle on screen, without reading the real one.
pub(crate) fn settle(time: Duration) {
    let until = Instant::now() + time;
    while Instant::now() < until {
        let mut message = MSG::default();
        // SAFETY: An ordinary message loop on this thread.
        unsafe {
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&message);
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn shoot(panel: &ControlPanel, name: &str) -> Result<()> {
    shoot_area(window_bounds(panel.place).0, name)
}

pub(crate) fn shoot_area(r: RECT, name: &str) -> Result<()> {
    let Some(folder) = std::env::var_os("VELUNA_SHOTS").map(PathBuf::from) else {
        return Ok(());
    };
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    // SAFETY: Every handle made here is released here, and the buffer holds
    // `w` by `h` pixels of 32 bits.
    unsafe {
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(memory, bitmap.into());
        BitBlt(memory, 0, 0, w, h, Some(screen), r.left, r.top, SRCCOPY)?;
        SelectObject(memory, old);
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        GetDIBits(
            memory,
            bitmap,
            0,
            h as u32,
            Some(pixels.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
    }
    // A bitmap: a picture that size takes seconds to compress in a test build.
    let mut file = b"BM".to_vec();
    for value in [54 + pixels.len() as u32, 0, 54, 40, w as u32, (-h) as u32] {
        file.extend(value.to_le_bytes());
    }
    file.extend([1, 0, 32, 0]);
    file.resize(54, 0);
    file.extend(&pixels);
    std::fs::write(folder.join(format!("{name}.bmp")), file)?;
    Ok(())
}

/// Presses and releases the middle of what does `act`.
fn click(panel: &mut ControlPanel, gfx: &Gfx, act: &Act) -> Result<bool> {
    let hit = panel
        .hits
        .iter()
        .find(|hit| hit.act == *act)
        .ok_or_else(|| anyhow::anyhow!("{act:?} is not on the panel"))?;
    let shift = if hit.listed { panel.scroll } else { 0.0 };
    let x = (hit.left + hit.right) / 2.0;
    let y = (hit.top + hit.bottom) / 2.0 - shift;
    assert_eq!(panel.hit_at(x, y).map(|i| &panel.hits[i].act), Some(act));
    assert!(!panel.handle(gfx, Event::Press(x, y))?);
    panel.handle(gfx, Event::Release(x, y))
}

fn typed(panel: &mut ControlPanel, gfx: &Gfx, text: &str) -> Result<()> {
    for unit in text.encode_utf16() {
        panel.handle(gfx, Event::Char(unit))?;
    }
    Ok(())
}

const SECOND: Duration = Duration::from_secs(1);
const MOMENT: Duration = Duration::from_millis(350);

/// What the dock sets up before its first window. The queue lives to the end.
pub(crate) fn prepare() -> Result<windows::System::DispatcherQueueController> {
    use windows::Win32::{
        System::WinRT::{
            CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
            DispatcherQueueOptions,
        },
        UI::HiDpi::{
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
        },
    };
    // SAFETY: Before any window of this thread; the queue lives to the end.
    Ok(unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    })
}

#[test]
#[ignore = "opens the panel on this screen"]
fn tour() -> Result<()> {
    let _queue = prepare()?;
    let gfx = Gfx::new()?;
    let _behind = picture(system::monitor_rects().first().copied().unwrap_or_default(), 3)?;
    let place = Place {
        anchor: RECT {
            left: 1640,
            top: 0,
            right: 1680,
            bottom: 35,
        },
        screen: system::monitor_rects().first().copied().unwrap_or_default(),
        side: Side::Below,
        scale: 1.25,
        size: FULL,
    };
    let mut panel = ControlPanel::open(&gfx, place, Page::Main, None, Vec::new())?;
    let opened = Instant::now();
    while !panel.state.ready && opened.elapsed() < SECOND * 15 {
        pump(&mut panel, &gfx, Duration::from_millis(20))?;
    }
    eprintln!("ready after {:?}", opened.elapsed());
    assert!(panel.state.ready);
    pump(&mut panel, &gfx, MOMENT)?;
    shoot(&panel, "1-asosiy")?;

    // The brightness slider, then back to where it was.
    if let Some(before) = panel.state.brightness {
        let level = panel
            .levels
            .iter()
            .find(|level| level.slider == Slider::Brightness)
            .map(|level| (level.left, level.width, level.height));
        let (left, width, height) = level.unwrap_or_default();
        let y = panel
            .hits
            .iter()
            .find(|hit| hit.act == Act::Slide(Slider::Brightness))
            .map_or(0.0, |hit| (hit.top + hit.bottom) / 2.0);
        for percent in [55, before] {
            let x = left + fill_width(percent, width, height) - height / 2.0;
            panel.handle(&gfx, Event::Press(left + width / 2.0, y))?;
            panel.handle(&gfx, Event::Move(x, y))?;
            panel.handle(&gfx, Event::Release(x, y))?;
            pump(&mut panel, &gfx, SECOND)?;
            assert_eq!(panel.state.brightness, Some(percent));
        }
    }

    // The keyboard reaches everything and comes back to the start.
    let count = panel.hits.len();
    for step in 0..count {
        panel.handle(&gfx, Event::Key(VK_TAB.0))?;
        assert_eq!(panel.focus.as_ref(), Some(&panel.hits[step].act));
    }
    panel.handle(&gfx, Event::Key(VK_TAB.0))?;
    assert_eq!(panel.focus.as_ref(), Some(&panel.hits[0].act));
    pump(&mut panel, &gfx, MOMENT)?;
    shoot(&panel, "2-klaviatura")?;

    panel.focus = None;
    click(&mut panel, &gfx, &Act::OpenWifi)?;
    assert_eq!(panel.page(), Page::Wifi);
    pump(&mut panel, &gfx, SECOND * 5)?;
    eprintln!("{} networks", panel.state.networks.len());
    shoot(&panel, "3-wifi")?;

    // From here the state is made up, so that nothing real is touched.
    let real = panel.state.clone();
    let mut sample = real.clone();
    let model = real
        .networks
        .first()
        .cloned()
        .unwrap_or_else(veluna_shell::quick_controls::WifiNetwork::example);
    {
        let make = |name: &str, bars, security, profile: bool, connected| {
            let mut network = model.clone();
            network.ssid = name.as_bytes().to_vec();
            network.name = name.into();
            network.bars = bars;
            network.security = security;
            network.profile = profile.then(|| name.to_owned());
            network.connected = connected;
            network
        };
        sample.wifi = Some(true);
        sample.networks = vec![
            make("Uy", 4, Security::Open, true, true),
            make("Uy_5G", 4, Security::Password, true, false),
            make("Uyim", 3, Security::Password, false, false),
            make("Choyxona mehmonlari uchun bepul Wi-Fi", 3, Security::Open, false, false),
            make("TP-Link_8A2C", 2, Security::Password, false, false),
            make("Ofis", 2, Security::Other, false, false),
            make("Qo'shni", 1, Security::Password, false, false),
            make("Mehmonxona", 1, Security::Password, false, false),
            make("Do'kon", 1, Security::Password, false, false),
            make("Kutubxona", 1, Security::Password, false, false),
            make("Oxirgi", 1, Security::Password, false, false),
        ];
        panel.state = sample.clone();
        panel.build(&gfx, Entrance::None)?;
        settle(MOMENT);
        shoot(&panel, "4-royxat")?;
        for (language, name) in [
            (veluna_config::Language::Uz, "4-uz"),
            (veluna_config::Language::Ru, "4-ru"),
            (veluna_config::Language::En, "4-en"),
        ] {
            crate::strings::set_language(language);
            panel.build(&gfx, Entrance::None)?;
            settle(MOMENT);
            shoot(&panel, name)?;
        }

        // A network with a password asks for it; the button waits for 8.
        let home = Act::Network(b"Uyim".to_vec());
        click(&mut panel, &gfx, &home)?;
        assert!(panel.form.is_some());
        assert!(!panel.hits.iter().any(|hit| hit.act == Act::Submit));
        typed(&mut panel, &gfx, "sinov12")?;
        assert!(!panel.hits.iter().any(|hit| hit.act == Act::Submit));
        settle(MOMENT);
        shoot(&panel, "5-parol-qisqa")?;
        typed(&mut panel, &gfx, "3")?;
        assert!(panel.hits.iter().any(|hit| hit.act == Act::Submit));
        click(&mut panel, &gfx, &Act::Reveal)?;
        settle(MOMENT);
        shoot(&panel, "6-parol-korinadi")?;
        typed(&mut panel, &gfx, "-juda-uzun-parol-1234567890")?;
        settle(MOMENT);
        shoot(&panel, "7-parol-uzun")?;
        assert!(!panel.handle(&gfx, Event::Key(VK_ESCAPE.0))?);
        assert!(panel.form.is_none() && panel.page() == Page::Wifi);

        // Refused: the form is back, with why.
        panel.state.failed = Some(b"Uyim".to_vec());
        panel.open_form(b"Uyim".to_vec());
        panel.build(&gfx, Entrance::None)?;
        settle(MOMENT);
        shoot(&panel, "8-ulanmadi")?;
        panel.close_form();

        // The last row is reachable with the wheel, and clickable there.
        panel.state = sample.clone();
        panel.build(&gfx, Entrance::None)?;
        for _ in 0..12 {
            panel.handle(&gfx, Event::Wheel(-120))?;
        }
        let list = panel.list.as_ref().map(|l| (l.limit(), l.top, l.height));
        let (limit, top, height) = list.unwrap_or_default();
        assert!(limit > 0.0 && (panel.scroll - limit).abs() < 1.0);
        let last = &panel.hits[panel.hits.len() - 1];
        assert!(last.bottom - panel.scroll <= top + height);
        click(&mut panel, &gfx, &Act::Network(b"Oxirgi".to_vec()))?;
        assert!(panel.form.is_some());
        settle(MOMENT);
        shoot(&panel, "9-oxirgi")?;
        panel.close_form();

        panel.state.wifi = Some(false);
        panel.state.networks.clear();
        panel.build(&gfx, Entrance::None)?;
        settle(MOMENT);
        shoot(&panel, "10-ochirilgan")?;
    }
    panel.state = real;
    assert!(!panel.handle(&gfx, Event::Key(VK_ESCAPE.0))?);
    assert_eq!(panel.page(), Page::Main);
    assert!(panel.handle(&gfx, Event::Key(VK_ESCAPE.0))?);
    Ok(())
}

/// The hidden icons' panel with this PC's icons; clicks none of them.
#[test]
#[ignore = "Shows a window and reads this PC's notification area"]
fn hidden_icons() -> Result<()> {
    let _queue = prepare()?;
    let gfx = Gfx::new()?;
    let tray = veluna_shell::tray_icons::hidden().unwrap_or_default();
    let screen = system::monitor_rects().first().copied().unwrap_or_default();
    let _behind = picture(screen, 2)?;
    let place = Place {
        anchor: RECT { left: screen.right - 300, top: 0, right: screen.right - 260, bottom: 35 },
        screen,
        side: Side::Below,
        scale: 1.25,
        size: tray_size(tray.len()),
    };
    let mut panel = ControlPanel::open(&gfx, place, Page::Tray, None, tray)?;
    settle(Duration::from_millis(700));
    if let Some(hit) = panel.hits.get(1) {
        let at = ((hit.left + hit.right) / 2.0, (hit.top + hit.bottom) / 2.0);
        panel.handle(&gfx, Event::Move(at.0, at.1))?;
    }
    settle(Duration::from_millis(300));
    shoot(&panel, "tray")
}

/// The calendar and the notifications, with made-up ones: nothing of the
/// user's is shown, taken away or opened.
#[test]
#[ignore = "Shows a window"]
fn notifications() -> Result<()> {
    use veluna_shell::notices::{Notice, Open};
    let _queue = prepare()?;
    let gfx = Gfx::new()?;
    let screen = system::monitor_rects().first().copied().unwrap_or_default();
    let tall = screen.bottom as f32;
    let behind = picture(screen, 1)?;
    let place = |anchor: RECT, side, room| Place {
        anchor,
        screen,
        side,
        scale: 1.25,
        size: notices::size(room),
    };
    let under = place(
        RECT { left: screen.right - 140, top: 0, right: screen.right - 40, bottom: 35 },
        Side::Below,
        (tall - 35.0) / 1.25 - 22.0,
    );
    let mut panel = ControlPanel::open(&gfx, under, Page::Notices, None, Vec::new())?;
    let now = veluna_shell::app_badges::now_filetime();
    let hour = 36_000_000_000;
    let notice = |id: u32, app: &str, name: &str, title: &str, body: &str, at: i64| Notice {
        id: u32::MAX - id,
        app: app.into(),
        name: name.into(),
        title: title.into(),
        body: body.into(),
        at,
        open: Open::App,
    };
    let list = vec![
        notice(1, "Chrome", "web.telegram.org", "Aziza", "Ertaga soat 10 da uchrashamizmi?", now),
        notice(2, "Microsoft.ScreenSketch_8wekyb3d8bbwe!App", "Qaychi", "Skrinshot nusxalandi", "Tahrirlash uchun shu yerni bosing", now - hour),
        notice(3, "No.Such.App", "Juda ham uzun nomli bir dastur degan dastur", "Uzun sarlavha ham bir qatorga sig‘masa qisqarishi kerak bo‘ladi", "Birinchi qator juda uzun va keyingi qatorga o‘tadi, chunki matn kartochka eniga sig‘maydi.\nIkkinchi xatboshi ham bor va u ham uzun, shuning uchun to‘rt qatordan keyin uch nuqta bilan tugaydi, qolgani esa ko‘rinmaydi.", now - 30 * hour),
        notice(4, "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App", "Kalkulyator", "Matnsiz bildirishnoma", "", now - 100 * hour),
        notice(5, "Microsoft.WindowsStore_8wekyb3d8bbwe!App", "Do‘kon", "Yangilandi", "Ikki ilova yangilandi", now - 200 * hour),
        notice(7, "No.Icon", "Yana biri", "Salom", "Bir\nIkki\nUch", now - 250 * hour),
        notice(6, "Microsoft.WindowsStore_8wekyb3d8bbwe!App", "Do‘kon", "Oxirgi", "Eng pastdagi", now - 300 * hour),
    ];
    panel.set_notices(&gfx, list.clone())?;
    panel.build(&gfx, Entrance::None)?;
    settle(SECOND);
    shoot(&panel, "notices")?;
    assert!(!click(&mut panel, &gfx, &Act::Dismiss(u32::MAX - 2))?);
    assert_eq!(panel.notices_shown(), 6);
    assert!(!click(&mut panel, &gfx, &Act::Month(1))?);
    let limit = panel.list.as_ref().map_or(0.0, List::limit);
    assert!(limit > 0.0);
    panel.scroll = limit;
    panel.build(&gfx, Entrance::None)?;
    settle(MOMENT);
    shoot(&panel, "notices-scrolled")?;
    assert!(!click(&mut panel, &gfx, &Act::Today)?);
    panel.set_notices(&gfx, Vec::new())?;
    panel.build(&gfx, Entrance::None)?;
    settle(MOMENT);
    shoot(&panel, "notices-empty")?;
    drop(panel);
    drop(behind);
    let _behind = picture(screen, 8)?;
    let over = place(
        RECT { left: screen.right - 300, top: screen.bottom - 100, right: screen.right - 240, bottom: screen.bottom - 20 },
        Side::Dock(DockEdge::Bottom),
        (tall - 100.0) / 1.25 - 22.0,
    );
    let mut panel = ControlPanel::open(&gfx, over, Page::Notices, None, Vec::new())?;
    panel.set_notices(&gfx, list[..2].to_vec())?;
    panel.build(&gfx, Entrance::None)?;
    settle(SECOND);
    shoot(&panel, "notices-dock")
}

/// One of the wallpapers that come with Veluna, by its number.
pub(crate) fn wallpaper(number: u32) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../settings/wallpapers/desktop-0{number}.jpg"))
}

/// A window with a picture over the whole screen, to look at glass on it.
struct Picture(HWND);

impl Drop for Picture {
    fn drop(&mut self) {
        // SAFETY: Our own window.
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

/// A wallpaper over the whole screen.
fn picture(screen: RECT, number: u32) -> Result<Picture> {
    let image = veluna_shell::imagery::decode(&std::fs::read(wallpaper(number))?, 1920, 64 << 20)
        .ok_or_else(|| anyhow::anyhow!("the wallpaper cannot be read"))?;
    Picture::show(screen, &image.bgra, image.width as i32, image.height as i32)
}

impl Picture {
    fn show(screen: RECT, pixels: &[u8], width: i32, height: i32) -> Result<Self> {
        use windows::Win32::Graphics::Gdi::StretchDIBits;
        let (w, h) = (screen.right - screen.left, screen.bottom - screen.top);
        // SAFETY: Our own window; the pixels outlive the call.
        unsafe {
            let window = Self(CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                w!("STATIC"),
                w!(""),
                WS_POPUP,
                screen.left,
                screen.top,
                w,
                h,
                None,
                None,
                None,
                None,
            )?);
            let _ = ShowWindow(window.0, SW_SHOWNOACTIVATE);
            settle(MOMENT);
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    biHeight: -height,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let dc = GetDC(Some(window.0));
            StretchDIBits(
                dc,
                0,
                0,
                w,
                h,
                0,
                0,
                width,
                height,
                Some(pixels.as_ptr().cast()),
                &info,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
            ReleaseDC(Some(window.0), dc);
            settle(MOMENT);
            Ok(window)
        }
    }
}

/// The panel over a dark, a colourful, a light and a white screen, with
/// everything it can show made up.
#[test]
#[ignore = "opens the panel over pictures on this screen"]
fn tour_of_the_glass() -> Result<()> {
    let _queue = prepare()?;
    let gfx = Gfx::new()?;
    let screen = system::monitor_rects().first().copied().unwrap_or_default();
    let mut screens: Vec<(String, veluna_shell::icons::IconImage)> = Vec::new();
    for number in [1, 2, 8] {
        let bytes = std::fs::read(wallpaper(number))?;
        if let Some(image) = veluna_shell::imagery::decode(&bytes, 1920, 64 << 20) {
            screens.push((format!("g{number}"), image));
        }
    }
    screens.push((
        "g-oq".into(),
        veluna_shell::icons::IconImage {
            width: 64,
            height: 36,
            bgra: vec![250; 64 * 36 * 4],
        },
    ));
    for (name, image) in screens {
        let _behind = Picture::show(screen, &image.bgra, image.width as i32, image.height as i32)?;
        let place = Place {
            anchor: RECT {
                left: screen.right - 260,
                top: screen.top,
                right: screen.right - 220,
                bottom: screen.top + 35,
            },
            screen,
            side: Side::Below,
            scale: 1.25,
            size: FULL,
        };
        // The longest words of each language have to fit.
        let language = match name.as_str() {
            "g1" => veluna_config::Language::Uz,
            "g2" => veluna_config::Language::Ru,
            _ => veluna_config::Language::En,
        };
        crate::strings::set_language(language);
        let started = Instant::now();
        let mut panel = ControlPanel::open(&gfx, place, Page::Main, None, Vec::new())?;
        eprintln!("{name}: opened in {:?}", started.elapsed());
        settle(MOMENT);
        panel.state = Snapshot {
            ready: true,
            wifi: Some(true),
            bluetooth: Some(name != "g2"),
            brightness: Some(64),
            ..Snapshot::default()
        };
        panel.volume = Some(Volume {
            muted: false,
            level: 2,
            percent: 42,
        });
        panel.build(&gfx, Entrance::None)?;
        settle(MOMENT);
        shoot(&panel, &format!("{name}-panel"))?;
        drop(panel);
        settle(MOMENT);
    }
    Ok(())
}
