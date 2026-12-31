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
        left: middle - (270.0 * scale) as i32,
        right: middle + (270.0 * scale) as i32,
        top: screen.top,
        bottom: screen.top + (350.0 * scale) as i32,
    };
    let place = Place {
        bar,
        scale,
        visible: true,
        taken: false,
        align: 0.5,
        at: middle,
        notch: false,
        hover_opens: false,
    };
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
    // What happened on the PC, in two lines each.
    use veluna_shell::happenings::Happening;
    for (index, happening) in [
        Happening::Copied("Ertaga soat 10:00 da uchrashamizmi?".into()),
        Happening::CopiedFiles("hisobot.xlsx".into(), 3),
        Happening::Downloaded("C:\\Downloads\\Veluna-0.4.5.exe".into()),
        Happening::Screenshot("C:\\Pictures\\Ekran 1.png".into()),
        Happening::Drive("KINGSTON".into(), "E:\\".into()),
    ]
    .into_iter()
    .enumerate()
    {
        island.hear(&gfx, vec![happening])?;
        settle(Duration::from_millis(700));
        shoot_area(area, &format!("n{}", index + 1))?;
    }
    island.hear(&gfx, vec![Happening::Downloading(true)])?;
    island.rest(&gfx)?;
    settle(Duration::from_millis(700));
    shoot_area(area, "n6-yuklanmoqda")?;
    island.hear(&gfx, vec![Happening::Downloading(false)])?;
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
    // An offer stays: over the volume, and however long it is left alone.
    island.offer(&gfx, Some("0.2.0".into()))?;
    settle(Duration::from_millis(600));
    let offer = Scene::Pill(Activity::Update("0.2.0".into()));
    assert_eq!(island.scene, offer);
    shoot_area(area, "o11-taklif")?;
    island.tell(&gfx, Activity::Input("RU".into()))?;
    island.handle(&gfx, Event::Timer(BACK))?;
    assert_eq!(island.scene, offer);
    settle(Duration::from_millis(600));
    // Its button installs, its cross closes it for good.
    let from = ((CANVAS - island.size().0) * scale / 2.0).round();
    let middle = |area: (f32, f32, f32, f32)| {
        (from + area.0 + area.2 / 2.0, TOP * scale + area.1 + area.3 / 2.0)
    };
    let [(Hit::Install, install), (Hit::Later, later)] = island.hits[..] else {
        anyhow::bail!("the offer has no buttons");
    };
    let (x, y) = middle(install);
    assert_eq!(island.handle(&gfx, Event::Click(x, y))?, Outcome::Install);
    let (x, y) = middle(later);
    assert_eq!(island.handle(&gfx, Event::Click(x, y))?, Outcome::Stay);
    assert_eq!(island.scene, Scene::Idle { hovered: false });
    assert_eq!(island.offered(), None);
    island.rest(&gfx)?;
    settle(Duration::from_millis(500));
    // The day's first word comes down and goes back by itself.
    island.say(&gfx, super::hello::Hello::now())?;
    settle(Duration::from_millis(1_400));
    shoot_area(area, "o12-salom")?;
    island.handle(&gfx, Event::Timer(BACK))?;
    settle(Duration::from_millis(500));
    // A click asks; the right button opens the card.
    let outcome = island.handle(&gfx, Event::Click(CANVAS * scale / 2.0, 10.0))?;
    assert_eq!(outcome, Outcome::Voice(voice::Act::Start));
    island.handle(&gfx, Event::Menu(CANVAS * scale / 2.0, 10.0))?;
    settle(Duration::from_millis(700));
    shoot_area(area, "p1-karta")?;
    let (_, (left, top, width, height)) = *island
        .hits
        .iter()
        .find(|(hit, _)| *hit == Hit::Start(15))
        .ok_or_else(|| anyhow::anyhow!("no minutes"))?;
    let from = ((CANVAS - CARD.0) * scale / 2.0).round();
    island.handle(&gfx, Event::Click(from + left + width / 2.0, TOP * scale + top + height / 2.0))?;
    settle(Duration::from_millis(1100));
    shoot_area(area, "p2-taymer")?;
    island.rest(&gfx)?;
    settle(Duration::from_millis(900));
    shoot_area(area, "p3-sanoq")?;
    // Opened and closed again and again, it is never an empty black shape:
    // every scene that is shown is still there afterwards, with its buttons.
    for _ in 0..3 {
        island.rest(&gfx)?;
        settle(Duration::from_millis(300));
        island.show(&gfx, Scene::Card)?;
        settle(Duration::from_millis(700));
        assert_eq!(island.scene, Scene::Card, "the card could not be drawn");
        assert!(island.hits.len() >= 6, "{}", island.hits.len());
    }
    shoot_area(area, "p4-qayta")?;
    // Somebody listens and looks: a wave and a green light beside the word.
    // The timer of before would have the place.
    island.ends = None;
    island.stop(SECOND);
    island.rest(&gfx)?;
    let listened = Reading { microphone: true, camera: true, ..Reading::default() };
    island.follow(&gfx, place, listened)?;
    island.rest(&gfx)?;
    settle(Duration::from_millis(700));
    assert!(island.hits.iter().any(|(hit, _)| *hit == Hit::Mute));
    shoot_area(area, "k1-mikrofon")?;
    island.follow(&gfx, place, Reading::default())?;
    settle(Duration::from_millis(400));
    // What it asks: a kind word, one that counts down, and a list to pick from.
    use care::{Answer, Care, Subject};
    use veluna_core::care::Reason;
    let ask = |subject, title: &str, line: &str, seconds| {
        Care::new(subject, title.into(), line.into(), seconds)
            .answer(Answer::Yes, "Tanaffus")
            .answer(Answer::Later, "Keyinroq")
    };
    let long = "20 soniya derazadan uzoqqa qarang, keyin ko‘zingizni bir oz yumib turing.";
    for (name, mut own) in [
        ("m1-maslahat", ask(Subject::Advice(Reason::Long), "Ko‘zlar dam so‘rayapti", long, 16)),
        ("m2-ogohlantirish", ask(Subject::Warning(Reason::Long), "Tanaffus boshlanadi", "Faylingizni saqlab oling.", 60)),
        ("m3-royxat", ask(Subject::Reopen, "Qayerda to‘xtagan edik?", "Chrome, VS Code +2 ochiq edi. Ochaymi?", 25)),
    ] {
        if own.subject == Subject::Reopen {
            own.rows = ["Google Chrome", "Visual Studio Code", "Hujjatlar", "Telegram"].map(|name| (name.into(), true)).into();
            own.picks = true;
        }
        island.say_care(&gfx, own)?;
        settle(Duration::from_millis(900));
        assert!(island.is_asking(), "{name}: could not be drawn");
        shoot_area(area, name)?;
    }
    island.hush(&gfx, |_| true)?;
    // It listens, thinks, answers and asks, and is never an empty shape.
    use voice::{Act, Stage, Voice};
    let long = "Bugun Toshkentda havo ochiq, kunduzi 12 daraja iliq bo‘ladi, kechqurun esa sovuqroq, qalinroq kiyinib oling.";
    for (name, voice) in [
        ("v1-tinglash", Voice::new(Stage::Listening, "Labbay?")),
        ("v2-gap", Voice::new(Stage::Listening, "telegramni och va menga ertaga ertalab soat yettida uyg‘onishni eslat")),
        ("v3-oylash", Voice::new(Stage::Thinking, "O‘ylayapman…").heard("bugun havo qanday")),
        ("v4-javob", Voice::new(Stage::Telling, long).heard("bugun havo qanday")),
        ("v5-qisqa", Voice::new(Stage::Telling, "Telegram ochilyapti").heard("telegramni och")),
        (
            "v6-savol",
            Voice::new(Stage::Telling, "Kompyuterni o‘chiraymi?").button(Act::Yes, "Ha").button(Act::No, "Yo‘q"),
        ),
        (
            "v7-taklif",
            Voice::new(Stage::Telling, "Meni ovoz bilan chaqirsangiz bo‘ladi")
                .line("O‘zbekcha tinglash bir marta yuklanadi (65 MB), keyin internetsiz ishlaydi. Ovozingiz kompyuterdan chiqmaydi.")
                .button(Act::Fetch, "Yuklash")
                .button(Act::Type, "Yozib so‘rash"),
        ),
        ("v8-yuklash", Voice::new(Stage::Fetching, "O‘zbekcha tinglash yuklanyapti").line("65 MB, bir marta.").share(0.43)),
    ] {
        let listens = voice.stage == Stage::Listening;
        let buttons = voice.buttons.len();
        island.voice_say(&gfx, voice, None)?;
        settle(Duration::from_millis(700));
        if listens {
            assert_eq!(island.moving.bars.len(), 7, "{name}");
            for level in [0.3, 0.8, 0.6, 0.9] {
                island.voice_level(level)?;
                settle(Duration::from_millis(90));
            }
        }
        assert!(island.is_voice(), "{name}: could not be drawn");
        assert_eq!(island.hits.len(), buttons, "{name}");
        shoot_area(area, name)?;
    }
    island.voice_over(&gfx)?;
    assert!(!island.is_voice());
    // The quick row: awake is a switch, breathing opens and ends by a click.
    let press = |island: &mut LiveIsland, wanted: Quick| -> Result<()> {
        island.show(&gfx, Scene::Card)?;
        settle(Duration::from_millis(700));
        let (_, area) = *island
            .hits
            .iter()
            .find(|(hit, _)| *hit == Hit::Quick(wanted))
            .ok_or_else(|| anyhow::anyhow!("no button"))?;
        let from = ((CANVAS - CARD.0) * scale / 2.0).round();
        let (x, y) = (from + area.0 + area.2 / 2.0, TOP * scale + area.1 + area.3 / 2.0);
        island.handle(&gfx, Event::Click(x, y))?;
        Ok(())
    };
    press(&mut island, Quick::Awake)?;
    assert!(veluna_shell::arrange::awake());
    settle(Duration::from_millis(300));
    shoot_area(area, "p4-uyqusiz")?;
    island.ends = None;
    island.rest(&gfx)?;
    settle(Duration::from_millis(900));
    shoot_area(area, "p5-uyqusiz-kichik")?;
    press(&mut island, Quick::Awake)?;
    assert!(!veluna_shell::arrange::awake());
    press(&mut island, Quick::Breath)?;
    assert_eq!(island.scene, Scene::Breath);
    settle(Duration::from_millis(700));
    shoot_area(area, "p6-nafas")?;
    settle(Duration::from_millis(3_600));
    shoot_area(area, "p7-nafas")?;
    island.handle(&gfx, Event::Click(CANVAS * scale / 2.0, 60.0))?;
    assert_eq!(island.scene, Scene::Idle { hovered: false });
    settle(Duration::from_millis(700));
    // A notch, then at both ends; a card opened there stays on the screen.
    for (name, align, at) in [("orta", 0.5, place.at), ("chap", 0.0, area.left), ("ong", 1.0, area.right)] {
        let place = Place { align, at, notch: true, hover_opens: true, ..place };
        island.follow(&gfx, place, Reading::default())?;
        island.rest(&gfx)?;
        settle(Duration::from_millis(700));
        shoot_area(area, &format!("q1-{name}"))?;
        island.tell(&gfx, Activity::Volume(64, false))?;
        settle(Duration::from_millis(700));
        shoot_area(area, &format!("q2-{name}"))?;
        island.rest(&gfx)?;
        island.handle(&gfx, Event::Move(0.0, 0.0))?;
        settle(Duration::from_millis(400));
        island.handle(&gfx, Event::Timer(OPEN))?;
        settle(Duration::from_millis(700));
        assert_eq!(island.scene, Scene::Card, "resting on it opens it");
        shoot_area(area, &format!("q3-{name}"))?;
    }
    Ok(())
}
