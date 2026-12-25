//! Opens the real island and walks through its scenes, saving pictures.
//! `VELUNA_SHOTS=<folder> cargo test -p veluna live::tour -- --ignored`

use super::*;
use windows::Win32::UI::WindowsAndMessaging::{GW_HWNDNEXT, GetTopWindow};
use crate::control_panel::tour::{settle, shoot_area};

#[test]
#[ignore = "Shows the real island on this screen"]
fn tour() -> Result<()> {
    let _queue = crate::overlay::test_queue()?;
    let gfx = Gfx::new()?;
    let monitor = system::primary_monitor().ok_or_else(|| anyhow::anyhow!("no screen"))?;
    let (screen, scale) = (monitor.screen, monitor.scale);
    let bar = RECT {
        bottom: screen.top + (28.0 * scale).round() as i32,
        ..screen
    };
    let middle = (screen.left + screen.right) / 2;
    let area = RECT {
        left: middle - (240.0 * scale) as i32,
        right: middle + (240.0 * scale) as i32,
        top: screen.top,
        bottom: screen.top + (190.0 * scale) as i32,
    };
    let place = Place { bar, scale, visible: true, taken: false };
    let mut island = LiveIsland::new(&gfx, place, Reading::default())?;
    settle(Duration::from_millis(900));
    shoot_area(area, "o0-bosh")?;
    for (index, activity) in [
        Activity::Volume(64, false),
        Activity::Volume(0, true),
        Activity::Charging(78),
        Activity::LowBattery(10),
        Activity::Online(true),
        Activity::Offline,
        Activity::Bluetooth(true),
        Activity::Input("RU".into()),
        Activity::TimerDone,
        Activity::Update("0.2.0".into()),
    ]
    .into_iter()
    .enumerate()
    {
        island.tell(&gfx, activity)?;
        settle(Duration::from_millis(550));
        shoot_area(area, &format!("o{}", index + 1))?;
    }
    // The bar puts itself on top; the island comes back right in front of it.
    let cover = Overlay::new(&gfx, w!("Veluna Bar"))?;
    // Whichever of the two comes first from the top of all windows.
    let (ours, bars) = (island.hwnd(), cover.hwnd);
    let front = || {
        let mut next = unsafe { GetTopWindow(None) }.ok();
        while let Some(window) = next {
            if window == ours || window == bars {
                return Some(window);
            }
            next = unsafe { GetWindow(window, GW_HWNDNEXT) }.ok();
        }
        None
    };
    unsafe {
        SetWindowPos(
            cover.hwnd,
            Some(HWND_TOPMOST),
            bar.left,
            bar.top,
            bar.right - bar.left,
            35,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        )?;
    }
    settle(Duration::from_millis(60));
    assert_eq!(front(), Some(bars));
    island.stay_above(cover.hwnd);
    settle(Duration::from_millis(60));
    assert_eq!(front(), Some(ours));
    drop(cover);
    // Only the button of the offer installs; the cross and the text do not.
    let (hit, (left, top, width, height)) = island.hits[0];
    assert_eq!(hit, Hit::Install);
    let from = ((CANVAS - island.size().0) * scale / 2.0).round();
    let y = TOP * scale + top + height / 2.0;
    assert_eq!(island.hit(from + left + width / 2.0, y), Some(Hit::Install));
    assert_eq!(island.hit(from + left - 20.0 * scale, y), None);
    assert!(matches!(
        island.handle(&gfx, Event::Click(from + left - 20.0 * scale, y))?,
        Outcome::Stay
    ));
    // Missed, it waits as a dot; a click on the resting island offers it again.
    island.offer(&gfx, "0.2.0".into())?;
    settle(Duration::from_millis(400));
    // The keyboard speaks over it, and then it is back.
    island.tell(&gfx, Activity::Input("RU".into()))?;
    island.handle(&gfx, Event::Timer(BACK))?;
    assert_eq!(island.scene, Scene::Pill(Activity::Update("0.2.0".into())));
    island.handle(&gfx, Event::Timer(BACK))?;
    assert_eq!(island.scene, Scene::Idle { hovered: false });
    settle(Duration::from_millis(700));
    shoot_area(area, "o11-nuqta")?;
    island.handle(&gfx, Event::Click(CANVAS * scale / 2.0, 10.0))?;
    assert_eq!(island.scene, Scene::Pill(Activity::Update("0.2.0".into())));
    settle(Duration::from_millis(550));
    assert!(matches!(
        island.handle(&gfx, Event::Click(from + left + width / 2.0, y))?,
        Outcome::Install
    ));
    island.rest(&gfx)?;
    settle(Duration::from_millis(500));
    island.handle(&gfx, Event::Click(CANVAS * scale / 2.0, 10.0))?;
    settle(Duration::from_millis(700));
    shoot_area(area, "p1-karta")?;
    let (_, (left, top, width, height)) = island.hits[2];
    let from = ((CANVAS - CARD.0) * scale / 2.0).round();
    island.handle(&gfx, Event::Click(from + left + width / 2.0, TOP * scale + top + height / 2.0))?;
    settle(Duration::from_millis(1100));
    shoot_area(area, "p2-taymer")?;
    island.rest(&gfx)?;
    settle(Duration::from_millis(900));
    shoot_area(area, "p3-sanoq")?;
    Ok(())
}
