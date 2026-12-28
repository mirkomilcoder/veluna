//! The companion's rounds, and its native windows offscreen.
use super::*;

#[test]
fn every_dock_round_is_mostly_rest_and_returns_home() {
    for trip in [false, true] {
        let acts = dock_cycle(trip);
        let walks: Vec<_> = acts
            .iter()
            .filter_map(|act| match act {
                Act::Walk(spot) => Some(*spot),
                _ => None,
            })
            .collect();
        assert_eq!(walks, [Spot::Away, Spot::Home]);
        let rest: f32 = acts
            .iter()
            .map(|act| match act {
                Act::Rest(time) => time.as_secs_f32(),
                _ => 0.0,
            })
            .sum();
        assert!(rest >= 20.0, "{rest}");
        assert_eq!(acts.last() == Some(&Act::Travel), trip);
    }
}

#[test]
fn a_bar_visit_crosses_and_comes_back_then_travels() {
    let acts = bar_cycle();
    let walks: Vec<_> = acts
        .iter()
        .filter(|act| matches!(act, Act::Walk(_)))
        .collect();
    assert_eq!(walks, [&Act::Walk(Spot::Away), &Act::Walk(Spot::Home)]);
    assert_eq!(&acts[acts.len() - 2..], [Act::Leave, Act::Travel]);
    assert_eq!(acts.iter().filter(|act| **act == Act::Workout).count(), 1);
}

#[test]
fn each_dock_cycle_includes_one_complete_workout() {
    for trip in [false, true] {
        assert_eq!(
            dock_cycle(trip)
                .iter()
                .filter(|act| **act == Act::Workout)
                .count(),
            1
        );
    }
}

#[test]
fn the_dock_and_each_bar_visit_put_the_sunglasses_on_once() {
    for acts in [dock_cycle(false), dock_cycle(true), bar_cycle()] {
        assert_eq!(acts.iter().filter(|act| **act == Act::Groove).count(), 1);
        // Never straight after the workout: a rest in between.
        for pair in acts.windows(2) {
            assert!(!matches!(
                pair,
                [Act::Workout, Act::Groove] | [Act::Groove, Act::Workout]
            ));
        }
    }
}

#[test]
fn no_rest_leaves_it_still_more_than_five_seconds() {
    for act in dock_cycle(true).into_iter().chain(bar_cycle()) {
        if let Act::Rest(time) = act {
            assert!(time <= Duration::from_secs(5), "{time:?}");
        }
    }
}

#[test]
fn walking_stays_inside_tiny_and_large_docks_at_every_scale() {
    for width in [40.0, 120.0, 400.0, 1600.0] {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let body = 22.0 * 1.6 * scale;
            let (left, home) = stops(width, body, scale);
            assert!(left >= 0.0 && left <= home, "{width} {scale}");
            assert!(home + body <= width.max(body), "{width} {scale}");
            assert!(home - left <= 200.0 * scale + 0.5, "{width} {scale}");
        }
    }
}

#[test]
#[ignore = "Offscreen test-owned companion windows only; no input or system setting changes"]
fn native_companions_greet_walk_visit_the_bar_and_release_their_windows() -> Result<()> {
    use veluna_core::frame::DockEdge;
    use windows::Win32::{
        System::WinRT::{
            CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
            DispatcherQueueOptions,
        },
        UI::WindowsAndMessaging::{GetForegroundWindow, IsWindow},
    };
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let foreground = unsafe { GetForegroundWindow() };
    for character in [
        Character::Crab,
        Character::Cat,
        Character::Fox,
        Character::Capybara,
        Character::Mochi,
        Character::Girl,
        Character::Santa,
    ] {
        for scale in [1.0, 1.25, 2.0] {
            let places = [
                Place::Along {
                    left: -32000,
                    right: -31200,
                    top: -32000,
                    edge: DockEdge::Bottom,
                },
                Place::Along {
                    left: -32000,
                    right: -31200,
                    top: -32000,
                    edge: DockEdge::Left,
                },
                Place::Bar {
                    left: -32000,
                    right: -31500,
                    top: -32000,
                    bottom: -32000 + (28.0 * scale) as i32,
                },
                Place::Along {
                    left: -32000,
                    right: -31200,
                    top: -32000,
                    edge: DockEdge::Right,
                },
            ];
            for place in places {
                let mut view =
                    Companion::new(&gfx, character, place, scale, Entrance::Greet, None)?;
                view.set_trip_due(true);
                let hwnd = view.hwnd;
                let poses = view.path.Children()?;
                assert_eq!(poses.Count()?, 5);
                let retained = view.neutral.Brush()?;
                assert_eq!(view.set_motion(false)?, None);
                assert_eq!(view.advance(&gfx)?, Next::Wait(Duration::MAX));
                // Turned on: hello at once, two hops.
                assert_eq!(view.set_motion(true)?, Some(AT_ONCE));
                assert_eq!(view.advance(&gfx)?, Next::Wait(HOP * 2));
                // Then its round, out and back home, ending in a trip
                // (the first round of a greeted one).
                let mut traveled = false;
                for _ in 0..20 {
                    if view.advance(&gfx)? == Next::Travel {
                        traveled = true;
                        break;
                    }
                }
                assert!(traveled, "{character:?} {place:?}");
                {
                    let workout = view
                        .workout
                        .as_ref()
                        .ok_or_else(|| anyhow::anyhow!("missing cached workout"))?;
                    let cached = workout.root.clone();
                    let body = cached
                        .Children()?
                        .First()?
                        .Current()?
                        .cast::<ContainerVisual>()?;
                    for face in body.Children()? {
                        assert_eq!(face.Size()?, Vector2::new(view.size.0, view.size.1));
                    }
                    // An interrupted lift must leave neither equipment nor
                    // moving limbs behind when reduced motion takes over.
                    view.set_motion(false)?;
                    assert_eq!(cached.Opacity()?, 0.0);
                    assert_eq!(view.neutral.Opacity()?, 1.0);
                    assert!(view.set_motion(true)?.is_some());
                    view.script = VecDeque::from([Act::Workout]);
                    assert_eq!(view.advance(&gfx)?, Next::Wait(workout::DURATION));
                    assert!(!view.still);
                    assert_eq!(view.workout.as_ref().map(|w| &w.root), Some(&cached));
                    assert_eq!(cached.Opacity()?, 1.0);
                    assert_eq!(view.set_motion(false)?, None);
                    assert_eq!(cached.Opacity()?, 0.0);
                    assert_eq!(view.neutral.Opacity()?, 1.0);
                }
                // In style: made once, then reused; interrupted, it takes
                // the prop off and stands upright.
                assert!(view.set_motion(true)?.is_some());
                for _ in 0..2 {
                    view.script = VecDeque::from([Act::Groove]);
                    assert_eq!(view.advance(&gfx)?, Next::Wait(groove::DURATION));
                    assert!(!view.still);
                }
                let poses = view.path.Children()?.Count()?;
                view.script = VecDeque::from([Act::Groove]);
                view.advance(&gfx)?;
                assert_eq!(view.path.Children()?.Count()?, poses);
                assert_eq!(view.set_motion(false)?, None);
                let groove = view
                    .groove
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("missing cached groove"))?;
                assert_eq!(groove.root.Opacity()?, 0.0);
                assert_eq!(view.path.RotationAngleInDegrees()?, 0.0);
                assert_eq!(view.neutral.Opacity()?, 1.0);
                assert_eq!(view.happy.Opacity()?, 0.0);
                assert_eq!(view.blink.Opacity()?, 0.0);
                assert_eq!(view.x, view.home);
                assert_eq!(
                    view.neutral.Brush()?,
                    retained,
                    "acts must not regenerate sprite textures"
                );
                drop(view);
                assert!(!unsafe { IsWindow(Some(hwnd)) }.as_bool());
            }
            // An arrival starts unseen and appears at once.
            let mut view =
                Companion::new(&gfx, character, places[2], scale, Entrance::Arrive, None)?;
            assert_eq!(view.set_motion(true)?, Some(AT_ONCE));
            assert_eq!(view.path.Opacity()?, 0.0);
            assert_eq!(view.advance(&gfx)?, Next::Wait(APPEAR));
            assert!(view.on_bar());
        }
    }
    assert_eq!(unsafe { GetForegroundWindow() }, foreground);
    Ok(())
}

#[test]
fn a_walk_knows_where_it_is_when_it_is_interrupted() {
    let began = Instant::now();
    let stride = Stride {
        from: 100.0,
        to: 20.0,
        began,
        time: Duration::from_secs(4),
    };
    assert_eq!(stride.at(began), 100.0);
    assert!((stride.at(began + Duration::from_secs(1)) - 80.0).abs() < 0.01);
    assert_eq!(stride.at(began + Duration::from_secs(9)), 20.0);
}

/// Every mood on the real screen, on the dock's rim and in the menu bar.
/// `VELUNA_SHOTS=<folder> cargo test -p veluna mood_tour -- --ignored`
#[test]
#[ignore = "Shows the real companion on this screen"]
fn mood_tour() -> Result<()> {
    use crate::{
        control_panel::tour::{settle, shoot_area},
        mascot::mood::tests::MOODS,
    };
    use veluna_core::frame::DockEdge;
    use windows::Win32::{
        Foundation::RECT,
        UI::WindowsAndMessaging::{SetWindowDisplayAffinity, WDA_NONE},
    };
    let _queue = crate::overlay::test_queue()?;
    let gfx = Gfx::new()?;
    let (left, right) = (100, 420);
    for (where_, scale, place) in [
        (
            "dock",
            1.5,
            Place::Along {
                left,
                right,
                top: 400,
                edge: DockEdge::Bottom,
            },
        ),
        (
            "panel",
            1.5,
            Place::Bar {
                left,
                right,
                top: 200,
                bottom: 242,
            },
        ),
    ] {
        let mut view = Companion::new(&gfx, Character::Crab, place, scale, Entrance::Quiet, None)?;
        // SAFETY: Our own window: the dock's mascot is left out of pictures.
        unsafe { SetWindowDisplayAffinity(view.hwnd, WDA_NONE)? };
        view.set_motion(true)?;
        let poses = view.path.Children()?.Count()?;
        let area = match place {
            Place::Bar { top, bottom, .. } => RECT {
                left,
                top,
                right,
                bottom,
            },
            _ => RECT {
                left,
                top: 300,
                right,
                bottom: 410,
            },
        };
        for (name, mood) in MOODS {
            let delay = view.set_mood(&gfx, Some(mood))?;
            // Only thinking wakes the dock again.
            assert_eq!(delay.is_some(), mood == Mood::Thinking, "{name}");
            assert_eq!(view.mood(), Some(mood));
            assert_eq!(view.react(&gfx, Poke::Hover)?, None);
            // The sign, and at most the one folding away.
            assert!(view.path.Children()?.Count()? <= poses + 2, "{name}");
            settle(Duration::from_millis(700));
            shoot_area(area, &format!("holat-{where_}-{name}"))?;
        }
        // Interrupted while it walks, it goes on from where it is seen.
        view.set_mood(&gfx, Some(Mood::Thinking))?;
        let stride = view
            .stride
            .ok_or_else(|| anyhow::anyhow!("it does not walk"))?;
        settle(Duration::from_millis(300));
        view.set_mood(&gfx, Some(Mood::Question))?;
        assert!(view.stride.is_none());
        assert!(view.x > stride.from.min(stride.to) && view.x < stride.from.max(stride.to));
        // Back to its rounds, nothing of it is left.
        assert_eq!(view.set_mood(&gfx, None)?, Some(MOOD_OVER));
        assert_eq!(view.mood(), None);
        assert_eq!(view.neutral.Opacity()?, 1.0);
        view.set_motion(true)?;
        assert_eq!(view.path.Children()?.Count()?, poses);
        // Without motion a mood is a still picture.
        view.set_motion(false)?;
        assert_eq!(view.set_mood(&gfx, Some(Mood::Thinking))?, None);
        view.set_mood(&gfx, None)?;
        assert_eq!(view.path.Children()?.Count()?, poses);
    }
    Ok(())
}
