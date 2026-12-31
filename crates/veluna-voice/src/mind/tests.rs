use super::*;

/// Wednesday, a quarter past three in the afternoon.
const NOW: Now = Now { hour: 15, minute: 15, weekday: 2 };

fn check(cases: &[(&str, Intent)]) {
    let wrong: Vec<String> = cases
        .iter()
        .filter_map(|(text, meant)| {
            let heard = understand(text, NOW);
            (heard != *meant).then(|| format!("{text}\n    kerak: {meant:?}\n    chiqdi: {heard:?}"))
        })
        .collect();
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

fn open(what: &str) -> Intent {
    Intent::Open { what: what.into() }
}
fn find(site: Site, query: &str) -> Intent {
    Intent::Find { site, query: query.into() }
}
fn play(query: &str) -> Intent {
    Intent::Play { query: query.into() }
}
fn sum(shown: &str, answer: &str) -> Intent {
    Intent::Sum { shown: shown.into(), answer: answer.into() }
}
fn message(who: &str, text: &str) -> Intent {
    Intent::Message { app: Messenger::Telegram, who: who.into(), text: text.into() }
}
fn call(who: &str) -> Intent {
    Intent::Call { app: Messenger::Telegram, who: who.into() }
}
fn at(days: u32, hour: u32, minute: u32) -> Moment {
    Moment::At { days, hour, minute }
}
fn remind(at: Moment, what: &str) -> Intent {
    Intent::Remind { at, what: what.into() }
}
fn note(text: &str) -> Intent {
    Intent::Note { text: text.into() }
}

#[test]
fn apps_and_sites_open_and_close() {
    check(&[
        ("YouTube och", open("youtube")),
        ("yutubni ochib ber", open("youtube")),
        ("hey veluna telegramni och", open("telegram")),
        ("bloknotni och", open("notepad")),
        ("notepad och", open("notepad")),
        ("kalkulyatorni ishga tushir", open("calculator")),
        ("brauzerni ochgin iltimos", open("chrome")),
        ("sozlamalarga kir", open("settings")),
        ("Photoshop dasturini och", open("Photoshop")),
        ("Counter Strike och", open("Counter Strike")),
        ("telegramni yop", Intent::Close { what: "telegram".into() }),
        ("ютубни оч", open("youtube")),
    ]);
}

#[test]
fn songs_are_played_and_videos_found() {
    check(&[
        ("youtubeda Xamdam Sobirov qidir", find(Site::Youtube, "Xamdam Sobirov")),
        ("yutubdan python darslari top", find(Site::Youtube, "python darslari")),
        ("Ummon guruhi qo'shig'ini qo'y", play("Ummon guruhi")),
        ("qo'shiq qo'y", play("")),
        ("musiqa qo'yib ber", play("")),
        ("Yulduz Usmonova qo‘shig‘ini qidirib qo‘y", play("Yulduz Usmonova")),
        ("keyingi qo'shiq", Intent::Media { act: Media::Next }),
        ("oldingisini qo'y", Intent::Media { act: Media::Previous }),
        ("musiqani to'xtat", Intent::Media { act: Media::Pause }),
        ("davom ettir", Intent::Media { act: Media::Resume }),
        ("googledan ob havo ilovasi qidir", find(Site::Google, "ob havo ilovasi")),
        ("Toshkent metrosi haqida qidir", find(Site::Google, "Toshkent metrosi")),
        ("internetdan arzon noutbuk top", find(Site::Google, "arzon noutbuk")),
    ]);
}

#[test]
fn sums_are_worked_out() {
    check(&[
        ("beshga uchni qo'sh", sum("5 + 3", "8")),
        ("o'ndan uchni ayir", sum("10 − 3", "7")),
        ("uchni o'ndan ayir", sum("10 − 3", "7")),
        ("yetti karra sakkiz", sum("7 × 8", "56")),
        ("yuz yigirma beshni sakkizga ko'paytir", sum("125 × 8", "1000")),
        ("yuzni to'rtga bo'l", sum("100 ÷ 4", "25")),
        ("to'rtga yuzni bo'l", sum("100 ÷ 4", "25")),
        ("ikki qo'shuv ikki karra uch", sum("2 + 2 × 3", "8")),
        ("o'n minus uch minus ikki necha", sum("10 − 3 − 2", "5")),
        ("ikki yuz mingning o'n besh foizi", sum("200\u{a0}000 dan 15%", "30\u{a0}000")),
        ("125*8", sum("125 × 8", "1000")),
        ("5 + 7", sum("5 + 7", "12")),
        ("beshni nolga bo'l", Intent::NoAnswer),
    ]);
}

#[test]
fn alarms_and_reminders_know_their_moment() {
    check(&[
        ("ertaga ertalab yettiga budilnik qo'y", Intent::Alarm { at: at(1, 7, 0) }),
        ("soat 6 yarimda uyg'ot", Intent::Alarm { at: at(0, 18, 30) }),
        ("meni ertaga soat 7 da uyg'otgin", Intent::Alarm { at: at(1, 7, 0) }),
        ("5 minutga taymer qo'y", Intent::Alarm { at: Moment::After { seconds: 300 } }),
        ("budunlik qo'y", Intent::AskWhen { what: String::new() }),
        ("ertaga soat 9 da onamga telefon qilishni eslat", remind(at(1, 9, 0), "onamga telefon qilishni")),
        ("yarim soatdan keyin suv ichishni eslat", remind(Moment::After { seconds: 1800 }, "suv ichishni")),
        ("kalendarga juma kuni soat o'nda uchrashuv qo'sh", remind(at(2, 10, 0), "uchrashuv")),
        ("kitob olishni eslat", Intent::AskWhen { what: "kitob olishni".into() }),
    ]);
}

#[test]
fn people_are_written_to_and_called() {
    check(&[
        ("telegramda Azizga yoz bugun kechikaman", message("Aziz", "bugun kechikaman")),
        ("Azizga bugun kechikaman deb yoz", message("Aziz", "bugun kechikaman")),
        ("telegramdan onamga yetib keldim deb xabar yubor", message("onam", "yetib keldim")),
        ("Dilshod akaga salom deb yozib yubor", message("Dilshod aka", "salom")),
        ("Azizga xabar yoz", message("Aziz", "")),
        ("telegramda Azizga telefon qil", call("Aziz")),
        ("onamga qo'ng'iroq qil", call("onam")),
        ("Dilshod akaga telefon qilib ber", call("Dilshod aka")),
        (
            "vatsapda Azizga qo'ng'iroq qil",
            Intent::Call { app: Messenger::Whatsapp, who: "Aziz".into() },
        ),
    ]);
}

#[test]
fn notes_keep_their_words() {
    check(&[
        ("bloknotga yoz ertaga non olish kerak", note("ertaga non olish kerak")),
        ("yozib qo'y wifi paroli o'zgardi", note("wifi paroli o'zgardi")),
        ("notepadni ochib salom dunyo deb yoz", note("salom dunyo")),
    ]);
}

#[test]
fn the_pc_does_as_it_is_told() {
    check(&[
        ("ovozni balandlat", Intent::Volume { change: Change::Up }),
        ("ovozni 50 ga qo'y", Intent::Volume { change: Change::To(50) }),
        ("ovozni o'chir", Intent::Volume { change: Change::Off }),
        ("ovozni pasaytir", Intent::Volume { change: Change::Down }),
        ("yorug'likni oshir", Intent::Brightness { change: Change::Up }),
        ("yorug'likni o'ttiz foiz qil", Intent::Brightness { change: Change::To(30) }),
        ("wifi ni yoq", Intent::Switch { what: Radio::Wifi, on: true }),
        ("bluetoothni o'chir", Intent::Switch { what: Radio::Bluetooth, on: false }),
        ("skrinshot ol", Intent::Screenshot),
        ("xayr", Intent::Bye),
        ("yangi suhbat", Intent::NewTalk),
        ("kompyuterni qulfla", Intent::Lock),
        ("kompyuterni o'chir", Intent::Power { restart: false }),
        ("kompyuterni qayta yoq", Intent::Power { restart: true }),
        ("hamma ilovalarni ko'rsat", Intent::Launchpad),
        ("ilovalarni ko'rsat", Intent::Launchpad),
        ("ish stolini ko'rsat", Intent::Desktop),
        ("fonni almashtir", Intent::Wallpaper),
        ("soat necha", Intent::Tell { what: Fact::Time }),
        ("bugun nechanchi chislo", Intent::Tell { what: Fact::Date }),
        ("ob-havo qanday", Intent::Tell { what: Fact::Weather }),
        ("batareya necha foiz", Intent::Tell { what: Fact::Battery }),
        ("sen kimsan", Intent::Tell { what: Fact::Self_ }),
    ]);
}

#[test]
fn answers_and_politeness() {
    check(&[
        ("ha", Intent::Yes),
        ("ha yubor", Intent::Yes),
        ("yo'q", Intent::No),
        ("bekor qil", Intent::Cancel),
        ("rahmat", Intent::Thanks),
        ("hey veluna", Intent::Hello),
    ]);
}

/// What is not a command does nothing.
#[test]
fn talk_that_is_no_command_is_not_guessed_at() {
    for text in [
        "", "bugun juda charchadim", "u menga nima dedi bilasanmi", "olma va nok", "besh olti yetti", "azizga ayt",
        "men uyga ketyapman", "kecha futbol ko'rdim", "bu juda qimmat ekan",
    ] {
        assert_eq!(understand(text, NOW), Intent::Unknown, "{text}");
    }
}
