//! Opens the real switcher and overview over this PC's windows, walks through
//! them and saves what they look like. It activates and closes nothing.
//!
//! `VELUNA_SHOTS=<folder> cargo test -p veluna overlay::tour -- --ignored`

use std::time::{Duration, Instant};

use veluna_shell::{icons, tracker::WindowTracker};
use windows::Win32::System::WinRT::{
    CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT, DispatcherQueueOptions,
};

use super::*;
use crate::{
    control_panel::tour::{settle, shoot_area},
    overview::{self, Item, Overview},
    switcher::{SwitchApp, Switcher},
};

fn icon(gfx: &Gfx, id: &str, side: u32) -> Result<windows::UI::Composition::CompositionSurfaceBrush> {
    match icons::load_icon(id, 256).or_else(|_| icons::load_icon(&format!("shell:AppsFolder\\{id}"), 256)).ok() {
        Some(image) => gfx.icon_brush(&image, side),
        None => gfx.placeholder_brush(side, false),
    }
}

#[test]
#[ignore = "Shows the real switcher and overview on this screen"]
fn tour() -> Result<()> {
    // SAFETY: Before any window of this thread; the queue lives to the end.
    let _queue = unsafe {
        windows::Win32::UI::HiDpi::SetThreadDpiAwarenessContext(
            windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        );
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let monitor = system::primary_monitor().ok_or_else(|| anyhow::anyhow!("no screen"))?;
    let screen = monitor.screen;
    let windows = WindowTracker::default().list();
    println!("{} windows", windows.len());
    let mut apps: Vec<SwitchApp> = Vec::new();
    for window in &windows {
        if let Some(app) = apps.iter_mut().find(|app| app.id == window.app_id) {
            app.windows.push(window.hwnd);
        } else {
            apps.push(SwitchApp {
                id: window.app_id.clone(),
                name: crate::assets::fallback_name(&window.app_id),
                windows: vec![window.hwnd],
            });
        }
    }
    let ids: Vec<String> = apps.iter().map(|app| app.id.clone()).collect();
    let mut big = Vec::new();
    let mut small = Vec::new();
    for id in &ids {
        big.push((id.clone(), icon(&gfx, id, 115)?));
        small.push((id.clone(), icon(&gfx, id, 25)?));
    }

    let mut switcher = Switcher::open(&gfx, monitor, apps)?;
    switcher.move_app(&gfx, 1)?;
    let start = Instant::now();
    switcher.show(&gfx, &big)?;
    println!("switcher ready after {:?}", start.elapsed());
    settle(Duration::from_millis(400));
    shoot_area(screen, "s1-ochildi")?;
    let start = Instant::now();
    switcher.move_app(&gfx, 1)?;
    println!("next after {:?}", start.elapsed());
    settle(Duration::from_millis(250));
    shoot_area(screen, "s2-keyingisi")?;
    drop(switcher);
    settle(Duration::from_millis(250));

    let items = windows
        .iter()
        .map(|window| Item {
            hwnd: window.hwnd,
            id: window.app_id.clone(),
            app: String::new(),
        })
        .collect();
    let start = Instant::now();
    let mut overview = Overview::open(
        &gfx,
        monitor,
        items,
        ["Ish stoli 1", "Ish stoli 2", "Kassa"]
            .into_iter()
            .enumerate()
            .map(|(index, name)| crate::overview::SpaceCard {
                name: name.to_owned(),
                current: index == 1,
                ids: small.iter().take(3 * index).map(|(id, _)| id.clone()).collect(),
            })
            .collect(),
        small,
        &[],
    )?;
    println!("overview ready after {:?}", start.elapsed());
    let glide = |overview: &mut Overview, name: &str| -> Result<()> {
        let (start, mut frames, mut shot) = (Instant::now(), 0, false);
        while start.elapsed() < Duration::from_millis(700) {
            frames += 1;
            let slow = Instant::now();
            if overview.handle(&gfx, Event::Frame)? == overview::Outcome::Done {
                println!("{name}: done, {frames} frames in {:?}", start.elapsed());
                return Ok(());
            }
            assert!(slow.elapsed() < Duration::from_millis(400));
            if !shot && start.elapsed() > Duration::from_millis(40) {
                shot = true;
                shoot_area(screen, name)?;
            }
            settle(Duration::from_millis(1));
        }
        println!("{name}: {frames} turns");
        // Whatever the picture took, the way is over now.
        overview.handle(&gfx, Event::Frame)?;
        Ok(())
    };
    glide(&mut overview, "m1-yo'lda")?;
    shoot_area(screen, "m2-ochiq")?;
    overview.key(&gfx, 0x09, false)?;
    overview.key(&gfx, 0x27, false)?;
    settle(Duration::from_millis(200));
    shoot_area(screen, "m3-tanlangan")?;
    // Escape: nothing is activated.
    assert_eq!(overview.key(&gfx, 0x1B, false)?, overview::Outcome::Stay);
    assert!(overview.closing());
    glide(&mut overview, "m4-qaytish")?;
    Ok(())
}
