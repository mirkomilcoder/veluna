//! The guardian's words in every language.

use veluna_config::Language;

use super::Pool;
use crate::strings::language;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Word {
    Pause,
    Later,
    Urgent,
    Fine,
    OpenAll,
    Choose,
    Open,
    No,
    Yes,
    WarnLong,
    WarnLongLine,
    WarnNight,
    WarnNightLine,
    /// With `{app}`.
    LimitTitle,
    WarnLimitLine,
    ReopenTitle,
    /// With `{apps}`.
    ReopenLine,
    AwayTitle,
    AwayLine,
    Back,
    /// With `{minutes}`.
    LimitLine,
    Sleep,
}

pub fn word(word: Word) -> &'static str {
    words(language())[word as usize]
}

/// The word with `name` of it replaced by `value`.
pub fn filled(own: Word, name: &str, value: &str) -> String {
    word(own).replace(name, value)
}

fn words(language: Language) -> &'static [&'static str; 22] {
    match language {
        Language::Uz => &["Tanaffus", "Keyinroq", "Shoshilinch ishim bor", "Yig‘ish", "Hammasini och", "Tanlayman", "Ochish", "Yo‘q", "Ha", "Tanaffus boshlanadi", "Faylingizni saqlab oling. Hech narsa yopilmaydi.", "Ekran qulflanadi", "Kech bo‘ldi. Dasturlaringiz ochiq qoladi.", "{app}: bugunga yetdi", "Oyna yig‘iladi, yopilmaydi.", "Qayerda to‘xtagan edik?", "{apps} ochiq edi. Ochaymi?", "Ketdingizmi?", "Musiqani to‘xtatib, ekranni qulflayman.", "Qaytdim", "Bugun {minutes} daqiqa bo‘ldi. Yig‘ib qo‘yaymi?", "Uxlayman"],
        Language::Ru => &["Перерыв", "Позже", "Срочное дело", "Свернуть", "Открыть всё", "Выберу", "Открыть", "Нет", "Да", "Начинается перерыв", "Сохраните файл. Ничего не закроется.", "Экран заблокируется", "Уже поздно. Программы останутся открытыми.", "{app}: на сегодня хватит", "Окно свернётся, но не закроется.", "На чём мы остановились?", "Были открыты: {apps}. Открыть?", "Вы ушли?", "Остановлю музыку и заблокирую экран.", "Я вернулся", "Сегодня уже {minutes} мин. Свернуть?", "Иду спать"],
        Language::Es => &["Descanso", "Más tarde", "Es urgente", "Guardar", "Abrir todo", "Elegir", "Abrir", "No", "Sí", "Empieza un descanso", "Guarda tu archivo. No se cerrará nada.", "La pantalla se bloqueará", "Es tarde. Tus apps siguen abiertas.", "{app}: suficiente por hoy", "La ventana se minimiza, no se cierra.", "¿Dónde lo dejamos?", "Estaban abiertas: {apps}. ¿Las abro?", "¿Te has ido?", "Pausaré la música y bloquearé la pantalla.", "He vuelto", "{minutes} minutos hoy. ¿La guardo?", "A dormir"],
        Language::Fr => &["Pause", "Plus tard", "C’est urgent", "Ranger", "Tout ouvrir", "Choisir", "Ouvrir", "Non", "Oui", "Une pause commence", "Enregistrez votre fichier. Rien ne sera fermé.", "L’écran va se verrouiller", "Il est tard. Vos applis restent ouvertes.", "{app} : assez pour aujourd’hui", "La fenêtre est réduite, pas fermée.", "Où en étions-nous ?", "Étaient ouvertes : {apps}. Les rouvrir ?", "Vous êtes parti ?", "Je mets la musique en pause et verrouille l’écran.", "Me revoilà", "{minutes} minutes aujourd’hui. La ranger ?", "Au lit"],
        Language::De => &["Pause", "Später", "Etwas Dringendes", "Weglegen", "Alle öffnen", "Auswählen", "Öffnen", "Nein", "Ja", "Eine Pause beginnt", "Sichere deine Datei. Nichts wird geschlossen.", "Der Bildschirm wird gesperrt", "Es ist spät. Deine Apps bleiben offen.", "{app}: genug für heute", "Das Fenster wird minimiert, nicht geschlossen.", "Wo waren wir?", "Offen waren: {apps}. Wieder öffnen?", "Bist du weg?", "Ich halte die Musik an und sperre den Bildschirm.", "Bin zurück", "Heute {minutes} Minuten. Weglegen?", "Ich gehe schlafen"],
        Language::Pt => &["Pausa", "Mais tarde", "É urgente", "Guardar", "Abrir tudo", "Escolher", "Abrir", "Não", "Sim", "Uma pausa vai começar", "Salve seu arquivo. Nada será fechado.", "A tela será bloqueada", "Está tarde. Seus apps continuam abertos.", "{app}: chega por hoje", "A janela é minimizada, não fechada.", "Onde paramos?", "Estavam abertos: {apps}. Abrir de novo?", "Você saiu?", "Vou pausar a música e bloquear a tela.", "Voltei", "{minutes} minutos hoje. Guardar?", "Vou dormir"],
        Language::Tr => &["Mola", "Sonra", "Acil işim var", "Kenara al", "Hepsini aç", "Seçeyim", "Aç", "Hayır", "Evet", "Mola başlıyor", "Dosyanı kaydet. Hiçbir şey kapanmaz.", "Ekran kilitlenecek", "Geç oldu. Uygulamaların açık kalır.", "{app}: bugünlük yeter", "Pencere küçültülür, kapanmaz.", "Nerede kalmıştık?", "{apps} açıktı. Yeniden açayım mı?", "Gittin mi?", "Müziği durdurup ekranı kilitleyeceğim.", "Döndüm", "Bugün {minutes} dakika oldu. Kenara alayım mı?", "Uyuyacağım"],
        Language::Zh => &["休息", "稍后", "有急事", "收起", "全部打开", "我来选", "打开", "不", "是", "休息即将开始", "请保存文件，不会关闭任何内容。", "屏幕即将锁定", "已经很晚了，应用会保持打开。", "{app}：今天够了", "窗口会最小化，不会关闭。", "上次到哪里了？", "之前打开了 {apps}，要重新打开吗？", "你离开了吗？", "我会暂停音乐并锁定屏幕。", "我回来了", "今天已用 {minutes} 分钟，要收起吗？", "去睡觉"],
        Language::ZhTw => &["休息", "稍後", "有急事", "收起", "全部開啟", "我來選", "開啟", "不", "是", "休息即將開始", "請儲存檔案，不會關閉任何內容。", "螢幕即將鎖定", "已經很晚了，應用程式會保持開啟。", "{app}：今天夠了", "視窗會最小化，不會關閉。", "上次到哪裡了？", "之前開啟了 {apps}，要重新開啟嗎？", "你離開了嗎？", "我會暫停音樂並鎖定螢幕。", "我回來了", "今天已用 {minutes} 分鐘，要收起嗎？", "去睡覺"],
        Language::Ko => &["휴식", "나중에", "급한 일이 있어요", "내려놓기", "모두 열기", "고를게요", "열기", "아니요", "예", "곧 휴식이 시작됩니다", "파일을 저장하세요. 아무것도 닫히지 않습니다.", "화면이 잠깁니다", "늦었어요. 앱은 열린 채로 있습니다.", "{app}: 오늘은 충분해요", "창은 최소화될 뿐 닫히지 않습니다.", "어디까지 했죠?", "{apps}이(가) 열려 있었어요. 다시 열까요?", "자리를 비우셨나요?", "음악을 멈추고 화면을 잠글게요.", "돌아왔어요", "오늘 {minutes}분 사용했어요. 내려놓을까요?", "잘게요"],
        Language::Hi => &["विराम", "बाद में", "ज़रूरी काम है", "हटाएँ", "सब खोलें", "मैं चुनूँ", "खोलें", "नहीं", "हाँ", "विराम शुरू हो रहा है", "फ़ाइल सहेज लें। कुछ बंद नहीं होगा।", "स्क्रीन लॉक होगी", "देर हो गई है। आपके ऐप खुले रहेंगे।", "{app}: आज के लिए बस", "विंडो छोटी होगी, बंद नहीं।", "हम कहाँ थे?", "{apps} खुले थे। फिर खोलूँ?", "क्या आप चले गए?", "मैं संगीत रोककर स्क्रीन लॉक कर दूँगा।", "मैं आ गया", "आज {minutes} मिनट हुए। हटा दूँ?", "सोने जा रहा हूँ"],
        Language::Ar => &["استراحة", "لاحقًا", "أمر عاجل", "إبعاده", "فتح الكل", "سأختار", "فتح", "لا", "نعم", "ستبدأ استراحة", "احفظ ملفك. لن يُغلق شيء.", "ستُقفل الشاشة", "الوقت متأخر. ستبقى تطبيقاتك مفتوحة.", "{app}: يكفي لليوم", "ستُصغَّر النافذة ولن تُغلق.", "أين توقفنا؟", "كانت مفتوحة: {apps}. أأفتحها؟", "هل غادرت؟", "سأوقف الموسيقى وأقفل الشاشة.", "لقد عدت", "{minutes} دقيقة اليوم. أأُبعده؟", "سأنام"],
        Language::Fa => &["استراحت", "بعداً", "کار فوری دارم", "کنار بگذار", "باز کردن همه", "انتخاب می‌کنم", "باز کردن", "نه", "بله", "استراحت شروع می‌شود", "فایلت را ذخیره کن. چیزی بسته نمی‌شود.", "صفحه قفل می‌شود", "دیر شده. برنامه‌ها باز می‌مانند.", "{app}: برای امروز بس است", "پنجره کوچک می‌شود، بسته نمی‌شود.", "کجا بودیم؟", "{apps} باز بودند. دوباره باز کنم؟", "رفتی؟", "آهنگ را نگه می‌دارم و صفحه را قفل می‌کنم.", "برگشتم", "امروز {minutes} دقیقه شد. کنار بگذارم؟", "می‌خوابم"],
        Language::Bn => &["বিরতি", "পরে", "জরুরি কাজ আছে", "সরিয়ে রাখুন", "সব খুলুন", "আমি বাছব", "খুলুন", "না", "হ্যাঁ", "বিরতি শুরু হচ্ছে", "ফাইল সেভ করুন। কিছুই বন্ধ হবে না।", "স্ক্রিন লক হবে", "দেরি হয়ে গেছে। অ্যাপ খোলাই থাকবে।", "{app}: আজকের মতো যথেষ্ট", "উইন্ডো ছোট হবে, বন্ধ হবে না।", "আমরা কোথায় ছিলাম?", "{apps} খোলা ছিল। আবার খুলব?", "আপনি কি চলে গেছেন?", "আমি গান থামিয়ে স্ক্রিন লক করব।", "ফিরে এসেছি", "আজ {minutes} মিনিট হলো। সরিয়ে রাখব?", "ঘুমাতে যাচ্ছি"],
        _ => &["Take a break", "Later", "Something urgent", "Put it away", "Open all", "Let me pick", "Open", "No", "Yes", "A break is starting", "Save your file. Nothing will be closed.", "The screen will lock", "It is late. Your apps stay open.", "{app}: enough for today", "The window is minimized, not closed.", "Where were we?", "{apps} were open. Open them again?", "Did you leave?", "I will pause the music and lock the screen.", "I am back", "{minutes} minutes today. Put it away?", "Going to sleep"],
    }
}

type Lines = &'static [(&'static str, &'static str)];

/// Title and line of everything that can be said at that time.
pub fn advice(pool: Pool) -> Lines {
    let (morning, day, night) = pools(language());
    match pool {
        Pool::Morning if morning.is_empty() => day,
        Pool::Morning => morning,
        Pool::Day => day,
        Pool::Night => night,
    }
}

fn pools(language: Language) -> (Lines, Lines, Lines) {
    match language {
        Language::Uz => (
            &[
                ("Xayrli tong mashqi", "Yelkani 10 marta orqaga aylantiring, bo‘yin yumshaydi."),
                ("Bir stakan suv", "Tundan keyin tana suvni birinchi so‘raydi."),
                ("Derazani oching", "Bir daqiqa toza havo uyquni quvadi."),
                ("Cho‘zilib oling", "Qo‘llarni yuqoriga cho‘zib, 5 marta chuqur nafas oling."),
            ],
            &[
                ("Ko‘zlar dam so‘rayapti", "20 soniya derazadan uzoqqa qarang."),
                ("Turib yuring", "Ikki daqiqa yursangiz, bel ham, fikr ham ochiladi."),
                ("Suv ichdingizmi?", "Yarim stakan suv yetadi, hozir borib keling."),
                ("Yelkalaringiz ko‘tarilib qolgan", "Pastga tushiring va sekin nafas chiqaring."),
                ("Ko‘zni yumib turing", "10 soniya yuming, keyin tez-tez pirpirating."),
                ("Bo‘yinga dam", "Boshni sekin o‘ngga, keyin chapga eging. Har tomonga 10 soniya."),
                ("Zinadan bir chiqib tushing", "Bir daqiqada qon yurishadi, uyqu qochadi."),
                ("Qo‘l va bilaklar", "Mushtni siqib oching, 10 marta. Bilakni aylantiring."),
                ("Uzoqdan yaqinga", "Uzoq nuqtaga qarang, keyin barmog‘ingizga. 10 marta."),
                ("Belni to‘g‘rilang", "Tik turing, qo‘llarni belga qo‘yib, orqaga engashing."),
                ("5 marta nafas", "4 gacha sanab oling, 6 gacha sanab chiqaring."),
                ("Muammo yechilmayaptimi?", "Stoldan turing. Ko‘p javoblar yo‘lda topiladi."),
                ("10 marta o‘tirib turing", "Oyoqlar uyg‘onadi, bir daqiqa ham ketmaydi."),
                ("Telefonni emas, osmonni ko‘ring", "Tanaffus boshqa ekran bo‘lmasin."),
                ("Yaqinlaringizga bir so‘z", "Kimningdir oldiga borib, hol so‘rab keling."),
                ("Stolni tartiblang", "Bir daqiqada stol ham, bosh ham yengil bo‘ladi."),
            ],
            &[
                ("Kech bo‘ldi", "Ertaga shu ish ikki barobar tez bitadi."),
                ("Bugunga yetadi", "Qayerda to‘xtaganingizni yozib qo‘ying, qolganini ertaga."),
                ("Ko‘zlar ham uxlashi kerak", "Ekranni o‘chirib, 5 marta sekin nafas oling."),
                ("Ertangi kun hozir boshlanadi", "Yaxshi uyqu ertangi kunning yarmi."),
                ("Oxirgi bir ish?", "Uni ertaga birinchi qiling, hozir dam oling."),
                ("Tun jim, siz ham dam oling", "Hammasi joyida turadi, men eslab qolaman."),
                ("Charchoq xato qildiradi", "Shu soatda yozilgan kodni ertalab tuzatasiz."),
                ("Uxlashdan oldin", "Ekransiz 10 daqiqa uyquni tezlatadi."),
            ],
        ),
        Language::Ru => (
            &[
                ("Доброе утро телу", "10 кругов плечами назад, и шея станет мягче."),
                ("Стакан воды", "После ночи тело первым делом просит воды."),
                ("Откройте окно", "Минута свежего воздуха прогоняет сон."),
            ],
            &[
                ("Глаза просят отдыха", "20 секунд смотрите вдаль, в окно."),
                ("Встаньте и пройдитесь", "Две минуты ходьбы освежают и спину, и мысли."),
                ("Пили воду?", "Полстакана хватит, сходите сейчас."),
                ("Плечи поднялись", "Опустите их и медленно выдохните."),
                ("Закройте глаза", "На 10 секунд, потом часто поморгайте."),
                ("Шее нужен отдых", "Наклоните голову вправо, потом влево, по 10 секунд."),
                ("Кисти рук", "Сожмите и разожмите кулаки 10 раз."),
                ("Выпрямите спину", "Встаньте, руки на пояс и прогнитесь назад."),
                ("Пять вдохов", "Вдох на 4 счёта, выдох на 6."),
                ("Не решается задача?", "Отойдите от стола. Ответы часто находятся в пути."),
                ("10 приседаний", "Ноги проснутся, минуты не пройдёт."),
                ("Смотрите на небо, не в телефон", "Пусть перерыв не будет другим экраном."),
            ],
            &[
                ("Уже поздно", "Завтра это дело пойдёт вдвое быстрее."),
                ("На сегодня хватит", "Запишите, где остановились, остальное завтра."),
                ("Глазам тоже пора спать", "Выключите экран и сделайте 5 медленных вдохов."),
                ("Завтра начинается сейчас", "Хороший сон это половина дня."),
                ("Последнее дело?", "Сделайте его завтра первым."),
                ("Усталость делает ошибки", "Код этого часа утром придётся чинить."),
            ],
        ),
        Language::Es => (
            &[],
            &[
                ("Tus ojos piden descanso", "Mira lejos por la ventana 20 segundos."),
                ("Levántate y camina", "Dos minutos despejan la espalda y la mente."),
                ("¿Has bebido agua?", "Medio vaso basta. Ve ahora."),
                ("Baja los hombros", "Y suelta el aire despacio."),
                ("Cierra los ojos", "Diez segundos, y luego parpadea rápido."),
                ("Cinco respiraciones", "Inhala contando 4, exhala contando 6."),
            ],
            &[
                ("Es tarde", "Mañana esto te llevará la mitad."),
                ("Suficiente por hoy", "Anota dónde lo dejaste."),
                ("Los ojos también duermen", "Apaga la pantalla y respira despacio."),
            ],
        ),
        Language::Fr => (
            &[],
            &[
                ("Vos yeux demandent une pause", "Regardez au loin pendant 20 secondes."),
                ("Levez-vous et marchez", "Deux minutes libèrent le dos et l’esprit."),
                ("Un peu d’eau ?", "Un demi-verre suffit. Allez-y maintenant."),
                ("Baissez les épaules", "Et expirez lentement."),
                ("Fermez les yeux", "Dix secondes, puis clignez vite."),
                ("Cinq respirations", "Inspirez sur 4, expirez sur 6."),
            ],
            &[
                ("Il est tard", "Demain, cela ira deux fois plus vite."),
                ("Assez pour aujourd’hui", "Notez où vous en êtes."),
                ("Les yeux dorment aussi", "Éteignez l’écran et respirez lentement."),
            ],
        ),
        Language::De => (
            &[],
            &[
                ("Deine Augen brauchen Ruhe", "Schau 20 Sekunden weit aus dem Fenster."),
                ("Steh auf und geh ein Stück", "Zwei Minuten tun Rücken und Kopf gut."),
                ("Schon Wasser getrunken?", "Ein halbes Glas reicht. Hol es jetzt."),
                ("Schultern runter", "Und langsam ausatmen."),
                ("Augen zu", "Zehn Sekunden, dann schnell blinzeln."),
                ("Fünf Atemzüge", "Ein bis 4, aus bis 6."),
            ],
            &[
                ("Es ist spät", "Morgen geht das doppelt so schnell."),
                ("Genug für heute", "Notiere, wo du aufgehört hast."),
                ("Auch Augen brauchen Schlaf", "Bildschirm aus und langsam atmen."),
            ],
        ),
        Language::Pt => (
            &[],
            &[
                ("Seus olhos pedem descanso", "Olhe longe pela janela por 20 segundos."),
                ("Levante e caminhe", "Dois minutos aliviam as costas e a mente."),
                ("Já bebeu água?", "Meio copo basta. Vá agora."),
                ("Baixe os ombros", "E solte o ar devagar."),
                ("Feche os olhos", "Dez segundos, depois pisque rápido."),
                ("Cinco respirações", "Inspire contando 4, expire contando 6."),
            ],
            &[
                ("Está tarde", "Amanhã isso leva metade do tempo."),
                ("Chega por hoje", "Anote onde parou."),
                ("Os olhos também dormem", "Apague a tela e respire devagar."),
            ],
        ),
        Language::Tr => (
            &[],
            &[
                ("Gözlerin dinlenmek istiyor", "20 saniye pencereden uzağa bak."),
                ("Kalk ve yürü", "İki dakika sırtını da zihnini de açar."),
                ("Su içtin mi?", "Yarım bardak yeter. Şimdi al."),
                ("Omuzlarını indir", "Ve yavaşça nefes ver."),
                ("Gözlerini kapat", "On saniye, sonra hızlıca kırp."),
                ("Beş nefes", "4 sayarak al, 6 sayarak ver."),
            ],
            &[
                ("Geç oldu", "Yarın bu iş yarı sürede biter."),
                ("Bugünlük yeter", "Nerede kaldığını not et."),
                ("Gözler de uyumalı", "Ekranı kapat ve yavaşça nefes al."),
            ],
        ),
        Language::Zh => (
            &[],
            &[
                ("眼睛该休息了", "看窗外远处 20 秒。"),
                ("站起来走走", "两分钟，腰背和思路都会舒展。"),
                ("喝水了吗？", "半杯就够，现在就去。"),
                ("放下肩膀", "慢慢呼气。"),
                ("闭上眼睛", "十秒钟，然后快速眨眼。"),
                ("五次呼吸", "吸气数到 4，呼气数到 6。"),
            ],
            &[
                ("已经很晚了", "明天做只要一半时间。"),
                ("今天够了", "记下停在哪里。"),
                ("眼睛也要睡觉", "关掉屏幕，慢慢呼吸。"),
            ],
        ),
        Language::ZhTw => (
            &[],
            &[
                ("眼睛該休息了", "看窗外遠處 20 秒。"),
                ("站起來走走", "兩分鐘，腰背和思路都會舒展。"),
                ("喝水了嗎？", "半杯就夠，現在就去。"),
                ("放下肩膀", "慢慢吐氣。"),
                ("閉上眼睛", "十秒鐘，然後快速眨眼。"),
                ("五次呼吸", "吸氣數到 4，吐氣數到 6。"),
            ],
            &[
                ("已經很晚了", "明天做只要一半時間。"),
                ("今天夠了", "記下停在哪裡。"),
                ("眼睛也要睡覺", "關掉螢幕，慢慢呼吸。"),
            ],
        ),
        Language::Ko => (
            &[],
            &[
                ("눈이 쉬고 싶어 해요", "20초 동안 창밖 먼 곳을 보세요."),
                ("일어나서 걸어요", "2분이면 허리도 머리도 가벼워져요."),
                ("물 마셨나요?", "반 잔이면 충분해요. 지금 다녀오세요."),
                ("어깨를 내려요", "그리고 천천히 숨을 내쉬세요."),
                ("눈을 감아요", "10초 뒤에 빠르게 깜빡이세요."),
                ("다섯 번 호흡", "4까지 들이쉬고 6까지 내쉬세요."),
            ],
            &[
                ("늦었어요", "내일 하면 절반의 시간이면 돼요."),
                ("오늘은 여기까지", "어디서 멈췄는지 적어 두세요."),
                ("눈도 자야 해요", "화면을 끄고 천천히 숨 쉬세요."),
            ],
        ),
        Language::Hi => (
            &[],
            &[
                ("आँखें आराम माँग रही हैं", "20 सेकंड खिड़की से दूर देखें।"),
                ("उठकर थोड़ा चलें", "दो मिनट में पीठ और मन दोनों खुलते हैं।"),
                ("पानी पिया?", "आधा गिलास काफ़ी है। अभी ले आएँ।"),
                ("कंधे नीचे करें", "और धीरे से साँस छोड़ें।"),
                ("आँखें बंद करें", "दस सेकंड, फिर जल्दी-जल्दी झपकाएँ।"),
                ("पाँच साँसें", "4 तक गिनकर लें, 6 तक छोड़ें।"),
            ],
            &[
                ("देर हो गई है", "कल यह आधे समय में होगा।"),
                ("आज के लिए बस", "लिख लें कि कहाँ रुके।"),
                ("आँखों को भी नींद चाहिए", "स्क्रीन बंद करें और धीरे साँस लें।"),
            ],
        ),
        Language::Ar => (
            &[],
            &[
                ("عيناك تطلبان الراحة", "انظر بعيدًا من النافذة 20 ثانية."),
                ("قم وامشِ قليلًا", "دقيقتان تريحان الظهر والذهن."),
                ("هل شربت ماء؟", "نصف كوب يكفي. اذهب الآن."),
                ("أنزل كتفيك", "وازفر ببطء."),
                ("أغمض عينيك", "عشر ثوانٍ ثم ارمش بسرعة."),
                ("خمسة أنفاس", "شهيق حتى 4 وزفير حتى 6."),
            ],
            &[
                ("الوقت متأخر", "غدًا ستنجزه في نصف الوقت."),
                ("يكفي لليوم", "اكتب أين توقفت."),
                ("العيون تنام أيضًا", "أطفئ الشاشة وتنفس ببطء."),
            ],
        ),
        Language::Fa => (
            &[],
            &[
                ("چشم‌ها استراحت می‌خواهند", "20 ثانیه از پنجره به دور نگاه کن."),
                ("بلند شو و راه برو", "دو دقیقه پشت و ذهن را باز می‌کند."),
                ("آب خوردی؟", "نصف لیوان کافی است. همین حالا برو."),
                ("شانه‌ها را پایین بیاور", "و آرام نفس را بیرون بده."),
                ("چشم‌ها را ببند", "ده ثانیه، بعد تند پلک بزن."),
                ("پنج نفس", "تا 4 دم، تا 6 بازدم."),
            ],
            &[
                ("دیر شده", "فردا نصف این زمان می‌برد."),
                ("برای امروز بس است", "بنویس کجا ماندی."),
                ("چشم‌ها هم می‌خوابند", "صفحه را خاموش کن و آرام نفس بکش."),
            ],
        ),
        Language::Bn => (
            &[],
            &[
                ("চোখ বিশ্রাম চাইছে", "২০ সেকেন্ড জানালা দিয়ে দূরে তাকান।"),
                ("উঠে একটু হাঁটুন", "দুই মিনিটে পিঠ ও মন হালকা হয়।"),
                ("পানি খেয়েছেন?", "আধা গ্লাসই যথেষ্ট। এখনই যান।"),
                ("কাঁধ নামান", "আর ধীরে শ্বাস ছাড়ুন।"),
                ("চোখ বন্ধ করুন", "দশ সেকেন্ড, তারপর দ্রুত পলক ফেলুন।"),
                ("পাঁচটি শ্বাস", "৪ পর্যন্ত নিন, ৬ পর্যন্ত ছাড়ুন।"),
            ],
            &[
                ("দেরি হয়ে গেছে", "কাল এটা অর্ধেক সময়ে হবে।"),
                ("আজকের মতো যথেষ্ট", "কোথায় থেমেছেন লিখে রাখুন।"),
                ("চোখেরও ঘুম দরকার", "স্ক্রিন বন্ধ করে ধীরে শ্বাস নিন।"),
            ],
        ),
        _ => (
            &[
                ("A morning stretch", "Roll your shoulders back ten times."),
                ("A glass of water", "After the night, that is what the body asks for first."),
                ("Open the window", "A minute of fresh air wakes you up."),
            ],
            &[
                ("Your eyes ask for a rest", "Look far out of the window for 20 seconds."),
                ("Stand up and walk", "Two minutes clear both back and mind."),
                ("Had any water?", "Half a glass will do. Go and get it now."),
                ("Your shoulders crept up", "Let them fall and breathe out slowly."),
                ("Close your eyes", "For ten seconds, then blink quickly."),
                ("A rest for the neck", "Tilt your head right, then left, ten seconds each."),
                ("Hands and wrists", "Close and open your fists ten times."),
                ("Straighten your back", "Stand, hands on hips, and lean back."),
                ("Five breaths", "In while counting to four, out to six."),
                ("Stuck on something?", "Leave the desk. Many answers are found on the way."),
                ("Ten squats", "Your legs wake up in under a minute."),
                ("Look at the sky, not the phone", "Let the break not be another screen."),
            ],
            &[
                ("It is late", "Tomorrow this will take half the time."),
                ("Enough for today", "Write down where you stopped. The rest is for tomorrow."),
                ("Eyes need sleep too", "Turn off the screen and take five slow breaths."),
                ("Tomorrow begins now", "Good sleep is half of the next day."),
                ("One last thing?", "Make it the first thing tomorrow."),
                ("Tired hands make mistakes", "What is written now is mended in the morning."),
            ],
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_filled_in_has_its_place_in_every_language() {
        for own in [Language::Uz, Language::Ru, Language::En, Language::Es, Language::Fr, Language::De, Language::Pt, Language::Tr, Language::Zh, Language::ZhTw, Language::Ko, Language::Hi, Language::Ar, Language::Fa, Language::Bn] {
            let words = words(own);
            for (word, name) in [(Word::LimitTitle, "{app}"), (Word::ReopenLine, "{apps}"), (Word::LimitLine, "{minutes}")] {
                assert!(words[word as usize].contains(name), "{own:?} {word:?}");
            }
            let (_, day, night) = pools(own);
            assert!(day.len() >= 6 && night.len() >= 3, "{own:?}");
        }
    }
}
