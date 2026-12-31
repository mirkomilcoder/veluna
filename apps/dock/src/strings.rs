//! User-facing dock text. The language follows
//! the Windows display language unless the user overrides it in Settings.
//! `&` marks the menu access key.

use std::sync::atomic::{AtomicU8, Ordering};

use veluna_config::Language;
use veluna_shell::system::{UiLanguage, ui_language};

mod ar;
mod bn;
mod de;
mod en;
mod es;
mod fa;
mod fr;
mod hi;
mod ko;
mod pt;
mod ru;
mod tr;
mod uz;
mod zh;
mod zh_tw;

pub struct Strings {
    pub open: &'static str,
    pub new_window: &'static str,
    pub keep_in_dock: &'static str,
    pub show_in_explorer: &'static str,
    pub quit_app: &'static str,
    pub end_task: &'static str,
    pub end_task_failed: &'static str,
    pub empty_bin: &'static str,
    pub turn_hiding_on: &'static str,
    pub turn_hiding_off: &'static str,
    pub quit_dock: &'static str,
    pub start: &'static str,
    pub remove: &'static str,
    pub close_window: &'static str,
    pub ungroup: &'static str,
    /// Adds a separator after a pinned app or group (issue #152).
    pub add_separator: &'static str,
    pub settings: &'static str,
    pub run_as_admin: &'static str,
    pub task_manager: &'static str,
    pub windows_settings: &'static str,
    pub usage_title: &'static str,
    /// The five-hour and seven-day limits, short, on the Dock's usage card.
    pub usage_session: &'static str,
    pub usage_weekly: &'static str,
    pub usage_refresh: &'static str,
    pub claude_permission: &'static str,
    pub claude_question: &'static str,
    pub claude_done: &'static str,
    pub notice_open: &'static str,
    pub usage_refreshing: &'static str,
    pub usage_sign_in: &'static str,
    pub usage_claude_sign_in: &'static str,
    pub usage_gemini_sign_in: &'static str,
    pub usage_unavailable: &'static str,
    pub usage_loading: &'static str,
    pub usage_stale: &'static str,
    pub usage_resets: &'static str,
    pub usage_updated: &'static str,
    pub usage_used: &'static str,
    pub media_title: &'static str,
    /// The island's label for Veluna's own player with no track yet.
    pub media_idle: &'static str,
    pub media_no_output: &'static str,
    pub media_no_progress: &'static str,
    pub media_search: &'static str,
    pub media_scanning: &'static str,
    pub media_empty: &'static str,
    pub media_no_matches: &'static str,
    pub folder_empty: &'static str,
    pub folder_unavailable: &'static str,
    pub change_folder: &'static str,
    pub remove_from_dock: &'static str,
    pub shell_operation_failed: &'static str,
    pub keyboard_settings: &'static str,
    /// The island's context menu: hide the part right-clicked, or open its page.
    pub island_hide_player: &'static str,
    pub island_hide_usage: &'static str,
    pub island_settings: &'static str,
    /// The shelf's popup title.
    pub shelf_title: &'static str,
    /// Shown while a file is dragged over the bar.
    pub shelf_drop: &'static str,
    /// The shelf's limits, under the drop hint.
    pub shelf_limit: &'static str,
    /// Empties the shelf.
    pub shelf_clear: &'static str,
    /// Under a file still being copied.
    pub shelf_copying: &'static str,
    /// A dropped file was over the size limit.
    pub shelf_too_large: &'static str,
    /// The shelf had no room for a dropped file.
    pub shelf_full: &'static str,
    /// A dropped folder was left out.
    pub shelf_folder: &'static str,
    /// A dropped file could not be copied.
    pub shelf_failed: &'static str,
    /// A Dock item's tile (#195): the item that opens the colors, then the
    /// colors' menu.
    pub icon_color: &'static str,
    pub icon_color_auto: &'static str,
    pub icon_color_more: &'static str,
    pub icon_color_none: &'static str,
    /// The names of `tiles::PALETTE`, in its order.
    pub tile_colors: [&'static str; 10],
    /// The menu bar's speaker menu: its two lists and Windows' sound page.
    pub sound_output: &'static str,
    pub sound_input: &'static str,
    pub sound_settings: &'static str,
    /// Windows' volume mixer, where each app's volume is set.
    pub volume_mixer: &'static str,
    /// The menu of the user's phrases in the bar.
    pub edit_quotes: &'static str,
    /// The battery's menu: Windows' power modes, in `PowerMode::ALL` order.
    pub power_mode: &'static str,
    pub power_modes: [&'static str; 3],
    pub battery_saver: &'static str,
    pub battery_settings: &'static str,
    pub keyboard: &'static str,
    pub jump_pinned: &'static str,
    pub jump_frequent: &'static str,
    pub jump_recent: &'static str,
    pub jump_tasks: &'static str,
    pub system_about: &'static str,
    pub system_windows_settings: &'static str,
    pub system_veluna_settings: &'static str,
    pub system_force_quit_app: &'static str,
    pub system_force_quit: &'static str,
    pub system_no_apps: &'static str,
    pub system_sleep: &'static str,
    pub system_restart: &'static str,
    pub system_shut_down: &'static str,
    pub system_lock: &'static str,
    pub system_sign_out: &'static str,
    pub system_ask_restart: &'static str,
    pub system_ask_shut_down: &'static str,
    pub system_ask_sign_out: &'static str,
    pub system_ask_force_quit: &'static str,
    /// The Dock clock's menu (issue #159).
    pub date_time_settings: &'static str,
    pub hide_clock: &'static str,
    /// Pinned dock folder stacks (issue #176).
    pub add_folder_to_dock: &'static str,
    pub open_in_explorer: &'static str,
    pub folder_sort_by: &'static str,
    pub folder_sort_name: &'static str,
    pub folder_sort_date_added: &'static str,
    pub folder_sort_date_modified: &'static str,
    pub folder_sort_kind: &'static str,
    pub folder_view_as: &'static str,
    pub folder_view_grid: &'static str,
    pub folder_view_fan: &'static str,
    pub folder_view_list: &'static str,
    /// Right-click Start button options (Windows Win+X style, issue #285).
    pub start_apps_and_features: &'static str,
    pub start_mobility_center: &'static str,
    pub start_event_viewer: &'static str,
    pub start_system: &'static str,
    pub start_device_manager: &'static str,
    pub start_network_connections: &'static str,
    pub start_disk_management: &'static str,
    pub start_computer_management: &'static str,
    pub start_powershell: &'static str,
    pub start_powershell_admin: &'static str,
    pub start_terminal: &'static str,
    pub start_terminal_admin: &'static str,
    pub start_run: &'static str,
    pub start_desktop: &'static str,
}

/// 0 = not chosen yet (follow Windows). Nonzero values identify static catalogs.
static LANGUAGE: AtomicU8 = AtomicU8::new(0);

pub fn set_language(language: Language) {
    CHOSEN.store(u8::from(language != Language::Auto), Ordering::Relaxed);
    let chosen = match language {
        Language::Auto => ui_language(),
        Language::Es => UiLanguage::Spanish,
        Language::En => UiLanguage::English,
        Language::Fr => UiLanguage::French,
        Language::De => UiLanguage::German,
        Language::Zh => UiLanguage::ChineseSimplified,
        Language::ZhTw => UiLanguage::ChineseTraditional,
        Language::Hi => UiLanguage::Hindi,
        Language::Ar => UiLanguage::Arabic,
        Language::Bn => UiLanguage::Bengali,
        Language::Pt => UiLanguage::Portuguese,
        Language::Ru => UiLanguage::Russian,
        Language::Ko => UiLanguage::Korean,
        Language::Fa => UiLanguage::Persian,
        Language::Tr => UiLanguage::Turkish,
        Language::Uz => UiLanguage::Uzbek,
    };
    let stored = match chosen {
        UiLanguage::Spanish => 1,
        UiLanguage::English => 2,
        UiLanguage::French => 3,
        UiLanguage::ChineseSimplified => 4,
        UiLanguage::ChineseTraditional => 14,
        UiLanguage::Hindi => 5,
        UiLanguage::Arabic => 6,
        UiLanguage::Bengali => 7,
        UiLanguage::Portuguese => 8,
        UiLanguage::Russian => 9,
        UiLanguage::Korean => 10,
        UiLanguage::Persian => 11,
        UiLanguage::Turkish => 13,
        UiLanguage::Uzbek => 15,
        UiLanguage::German => 12,
    };
    LANGUAGE.store(stored, Ordering::Relaxed);
}

fn chosen_language() -> u8 {
    let language = LANGUAGE.load(Ordering::Relaxed);
    if language == 0 {
        set_language(Language::Auto);
        LANGUAGE.load(Ordering::Relaxed)
    } else {
        language
    }
}

pub fn text() -> &'static Strings {
    match chosen_language() {
        1 => &es::TEXT,
        3 => &fr::TEXT,
        4 => &zh::TEXT,
        14 => &zh_tw::TEXT,
        5 => &hi::TEXT,
        6 => &ar::TEXT,
        7 => &bn::TEXT,
        8 => &pt::TEXT,
        9 => &ru::TEXT,
        10 => &ko::TEXT,
        11 => &fa::TEXT,
        13 => &tr::TEXT,
        15 => &uz::TEXT,
        12 => &de::TEXT,
        _ => &en::TEXT,
    }
}

/// The button that installs a new version, on the live island.
pub fn install_now() -> &'static str {
    match language() {
        Language::Es => "Instalar",
        Language::Fr => "Installer",
        Language::De => "Installieren",
        Language::Zh => "安装",
        Language::ZhTw => "安裝",
        Language::Hi => "इंस्टॉल करें",
        Language::Ar => "تثبيت",
        Language::Bn => "ইনস্টল করুন",
        Language::Pt => "Instalar",
        Language::Ru => "Установить",
        Language::Ko => "설치",
        Language::Fa => "نصب",
        Language::Tr => "Yükle",
        Language::Uz => "O‘rnatish",
        Language::En | Language::Auto => "Install",
    }
}

/// The words of the live island's card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IslandWord {
    Above,
    Halves,
    Awake,
    Breath,
    BreatheIn,
    BreatheOut,
    /// What the resting island offers: find, reckon, ask.
    Ask,
    /// The user goes away from the PC.
    Leave,
}

/// How many files and folders there are in one.
pub fn items(count: usize) -> String {
    let word = match language() {
        Language::Uz => return format!("{count} ta element"),
        Language::Ru => {
            let (ones, tens) = (count % 10, count % 100);
            match ones {
                1 if tens != 11 => "элемент",
                2..=4 if !(12..=14).contains(&tens) => "элемента",
                _ => "элементов",
            }
        }
        Language::Es | Language::Pt => if count == 1 { "elemento" } else { "elementos" },
        Language::Fr => if count < 2 { "élément" } else { "éléments" },
        Language::De => if count == 1 { "Element" } else { "Elemente" },
        Language::Tr => "öğe",
        Language::Zh => "个项目",
        Language::ZhTw => "個項目",
        Language::Ko => "개 항목",
        Language::Hi => "आइटम",
        Language::Ar => "عنصر",
        Language::Fa => "مورد",
        Language::Bn => "টি আইটেম",
        _ => if count == 1 { "item" } else { "items" },
    };
    format!("{count} {word}")
}

/// What the island tells of (`live::news`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewsWord {
    Copied,
    PictureCopied,
    Downloaded,
    Screenshot,
    DriveCame,
    DriveGone,
    Saver,
    Microphone,
    Camera,
    On,
    Off,
}

pub fn news(word: NewsWord) -> &'static str {
    let words: [&str; 11] = match language() {
        Language::Es => ["Copiado", "Imagen copiada", "Descargado", "Captura guardada", "Unidad conectada", "Unidad retirada", "Ahorro de energía", "Micrófono en uso", "Cámara en uso", "Activado", "Desactivado"],
        Language::Fr => ["Copié", "Image copiée", "Téléchargé", "Capture enregistrée", "Lecteur connecté", "Lecteur retiré", "Économie d’énergie", "Micro utilisé", "Caméra utilisée", "Activé", "Désactivé"],
        Language::De => ["Kopiert", "Bild kopiert", "Heruntergeladen", "Screenshot gespeichert", "Laufwerk verbunden", "Laufwerk entfernt", "Energiesparmodus", "Mikrofon in Benutzung", "Kamera in Benutzung", "Ein", "Aus"],
        Language::Zh => ["已复制", "图片已复制", "下载完成", "截图已保存", "驱动器已连接", "驱动器已移除", "节电模式", "正在使用麦克风", "正在使用摄像头", "开", "关"],
        Language::ZhTw => ["已複製", "圖片已複製", "下載完成", "截圖已儲存", "磁碟機已連接", "磁碟機已移除", "省電模式", "正在使用麥克風", "正在使用相機", "開", "關"],
        Language::Hi => ["कॉपी हुआ", "चित्र कॉपी हुआ", "डाउनलोड पूरा", "स्क्रीनशॉट सहेजा गया", "ड्राइव जुड़ी", "ड्राइव हटाई गई", "बैटरी सेवर", "माइक्रोफ़ोन चालू है", "कैमरा चालू है", "चालू", "बंद"],
        Language::Ar => ["تم النسخ", "تم نسخ الصورة", "اكتمل التنزيل", "حُفظت لقطة الشاشة", "تم توصيل القرص", "أُزيل القرص", "توفير الطاقة", "الميكروفون قيد الاستخدام", "الكاميرا قيد الاستخدام", "تشغيل", "إيقاف"],
        Language::Bn => ["কপি হয়েছে", "ছবি কপি হয়েছে", "ডাউনলোড শেষ", "স্ক্রিনশট সংরক্ষিত", "ড্রাইভ যুক্ত হয়েছে", "ড্রাইভ সরানো হয়েছে", "ব্যাটারি সেভার", "মাইক্রোফোন চালু", "ক্যামেরা চালু", "চালু", "বন্ধ"],
        Language::Pt => ["Copiado", "Imagem copiada", "Baixado", "Captura salva", "Unidade conectada", "Unidade removida", "Economia de energia", "Microfone em uso", "Câmera em uso", "Ativado", "Desativado"],
        Language::Ru => ["Скопировано", "Картинка скопирована", "Загружено", "Снимок сохранён", "Диск подключён", "Диск извлечён", "Экономия заряда", "Микрофон используется", "Камера используется", "Включено", "Выключено"],
        Language::Ko => ["복사됨", "이미지 복사됨", "다운로드 완료", "스크린샷 저장됨", "드라이브 연결됨", "드라이브 제거됨", "절전 모드", "마이크 사용 중", "카메라 사용 중", "켜짐", "꺼짐"],
        Language::Fa => ["کپی شد", "تصویر کپی شد", "دانلود شد", "اسکرین‌شات ذخیره شد", "درایو وصل شد", "درایو جدا شد", "صرفه‌جویی باتری", "میکروفون در حال استفاده", "دوربین در حال استفاده", "روشن", "خاموش"],
        Language::Tr => ["Kopyalandı", "Resim kopyalandı", "İndirildi", "Ekran görüntüsü kaydedildi", "Sürücü takıldı", "Sürücü çıkarıldı", "Pil tasarrufu", "Mikrofon kullanılıyor", "Kamera kullanılıyor", "Açık", "Kapalı"],
        Language::Uz => ["Nusxa olindi", "Rasm nusxalandi", "Yuklab olindi", "Ekran rasmi saqlandi", "Disk ulandi", "Disk uzildi", "Quvvat tejash", "Mikrofon ishlayapti", "Kamera ishlayapti", "Yoqildi", "O‘chirildi"],
        Language::En | Language::Auto => ["Copied", "Picture copied", "Downloaded", "Screenshot saved", "Drive connected", "Drive removed", "Battery saver", "Microphone in use", "Camera in use", "On", "Off"],
    };
    words[word as usize]
}

/// The language chosen in Settings; `Auto` follows Windows.
static CHOSEN: AtomicU8 = AtomicU8::new(0);

pub fn chosen() -> Language {
    if CHOSEN.load(Ordering::Relaxed) == 0 {
        Language::Auto
    } else {
        language()
    }
}

/// What the island says it is there for.
pub fn ask_line() -> &'static str {
    match language() {
        Language::Es => "Busca, pide o pregunta",
        Language::Fr => "Chercher, agir, demander",
        Language::De => "Suchen, machen, fragen",
        Language::Zh => "查找、执行或提问",
        Language::ZhTw => "尋找、執行或提問",
        Language::Hi => "खोजें, करें या पूछें",
        Language::Ar => "ابحث أو نفّذ أو اسأل",
        Language::Bn => "খুঁজুন, করুন বা জিজ্ঞাসা করুন",
        Language::Pt => "Buscar, fazer, perguntar",
        Language::Ru => "Найти, сделать, спросить",
        Language::Ko => "찾기, 실행, 질문",
        Language::Fa => "جستجو، انجام یا پرسش",
        Language::Tr => "Bul, yap veya sor",
        Language::Uz => "Top, buyur yoki so‘ra",
        Language::En | Language::Auto => "Find, do or ask",
    }
}

/// So many minutes, or an hour, as short as it is said.
pub fn minutes(count: u32) -> String {
    let [minute, hour] = match language() {
        Language::Es | Language::Fr | Language::Pt => ["min", "h"],
        Language::De => ["Min.", "Std."],
        Language::Zh => ["分钟", "小时"],
        Language::ZhTw => ["分鐘", "小時"],
        Language::Hi => ["मिनट", "घंटा"],
        Language::Ar => ["د", "ساعة"],
        Language::Bn => ["মিনিট", "ঘণ্টা"],
        Language::Ru => ["мин", "час"],
        Language::Ko => ["분", "시간"],
        Language::Fa => ["دقیقه", "ساعت"],
        Language::Tr => ["dk", "saat"],
        Language::Uz => ["daq", "soat"],
        Language::En | Language::Auto => ["min", "hour"],
    };
    if count % 60 == 0 {
        format!("{} {hour}", count / 60)
    } else {
        format!("{count} {minute}")
    }
}

pub fn stop_word() -> &'static str {
    match language() {
        Language::Es | Language::Pt => "Parar",
        Language::Fr => "Arrêter",
        Language::De => "Stopp",
        Language::Zh | Language::ZhTw => "停止",
        Language::Hi => "रोकें",
        Language::Ar => "إيقاف",
        Language::Bn => "থামান",
        Language::Ru => "Стоп",
        Language::Ko => "중지",
        Language::Fa => "توقف",
        Language::Tr => "Durdur",
        Language::Uz => "To‘xtat",
        Language::En | Language::Auto => "Stop",
    }
}

pub fn island(word: IslandWord) -> &'static str {
    let words: [&str; 8] = match language() {
        Language::Es => [
            "Al frente",
            "Lado a lado",
            "Despierto",
            "Respirar",
            "Inspira",
            "Espira",
            "Preguntar",
            "Me voy",
        ],
        Language::Fr => [
            "Au-dessus",
            "Côte à côte",
            "Éveillé",
            "Respirer",
            "Inspirez",
            "Expirez",
            "Demander",
            "Je pars",
        ],
        Language::De => [
            "Oben halten",
            "Zu zweit",
            "Wach",
            "Atmen",
            "Einatmen",
            "Ausatmen",
            "Fragen",
            "Ich gehe",
        ],
        Language::Zh => [
            "置顶",
            "并排",
            "不休眠",
            "呼吸",
            "吸气",
            "呼气",
            "提问",
            "我走了",
        ],
        Language::ZhTw => [
            "置頂",
            "並排",
            "不休眠",
            "呼吸",
            "吸氣",
            "吐氣",
            "提問",
            "我走了",
        ],
        Language::Hi => [
            "सबसे ऊपर",
            "साथ-साथ",
            "जागता रहे",
            "साँस",
            "साँस लें",
            "साँस छोड़ें",
            "पूछें",
            "मैं चला",
        ],
        Language::Ar => [
            "في الأعلى",
            "جنبًا لجنب",
            "بلا نوم",
            "تنفّس",
            "شهيق",
            "زفير",
            "اسأل",
            "أنا ذاهب",
        ],
        Language::Bn => [
            "সবার উপরে",
            "পাশাপাশি",
            "জেগে থাকুক",
            "শ্বাস",
            "শ্বাস নিন",
            "শ্বাস ছাড়ুন",
            "জিজ্ঞাসা",
            "আমি গেলাম",
        ],
        Language::Pt => [
            "No topo",
            "Lado a lado",
            "Acordado",
            "Respirar",
            "Inspire",
            "Expire",
            "Perguntar",
            "Vou sair",
        ],
        Language::Ru => [
            "Поверх",
            "Рядом",
            "Не спать",
            "Дыхание",
            "Вдох",
            "Выдох",
            "Спросить",
            "Я ушёл",
        ],
        Language::Ko => [
            "항상 위",
            "나란히",
            "잠들지 않기",
            "호흡",
            "들이쉬기",
            "내쉬기",
            "묻기",
            "나갈게요",
        ],
        Language::Fa => [
            "همیشه رو",
            "کنار هم",
            "بیدار",
            "نفس",
            "دم",
            "بازدم",
            "بپرس",
            "من رفتم",
        ],
        Language::Tr => [
            "Üstte",
            "Yan yana",
            "Uyumasın",
            "Nefes",
            "Nefes al",
            "Nefes ver",
            "Sor",
            "Ben gittim",
        ],
        Language::Uz => [
            "Ustda tursin",
            "Yonma-yon",
            "Uxlamasin",
            "Nafas olish",
            "Nafas ol",
            "Nafas chiqar",
            "So‘rash",
            "Ketdim",
        ],
        Language::En | Language::Auto => [
            "On top",
            "Side by side",
            "Awake",
            "Breathe",
            "Breathe in",
            "Breathe out",
            "Ask",
            "I’m off",
        ],
    };
    words[word as usize]
}

/// A virtual desktop without a name of its own.
pub fn desktop_name(number: usize) -> String {
    let word = match language() {
        Language::Es => "Escritorio",
        Language::Fr => "Bureau",
        Language::De => "Desktop",
        Language::Zh => "桌面",
        Language::ZhTw => "桌面",
        Language::Hi => "डेस्कटॉप",
        Language::Ar => "سطح المكتب",
        Language::Bn => "ডেস্কটপ",
        Language::Pt => "Área de trabalho",
        Language::Ru => "Рабочий стол",
        Language::Ko => "데스크톱",
        Language::Fa => "میز کار",
        Language::Tr => "Masaüstü",
        Language::Uz => "Ish stoli",
        Language::En | Language::Auto => "Desktop",
    };
    format!("{word} {number}")
}

/// Shown when the overview has nothing to show.
pub fn no_windows() -> &'static str {
    match language() {
        Language::Es => "No hay ventanas abiertas",
        Language::Fr => "Aucune fenêtre ouverte",
        Language::De => "Keine offenen Fenster",
        Language::Zh => "没有打开的窗口",
        Language::ZhTw => "沒有開啟的視窗",
        Language::Hi => "कोई विंडो खुली नहीं है",
        Language::Ar => "لا توجد نوافذ مفتوحة",
        Language::Bn => "কোনো উইন্ডো খোলা নেই",
        Language::Pt => "Nenhuma janela aberta",
        Language::Ru => "Нет открытых окон",
        Language::Ko => "열린 창 없음",
        Language::Fa => "پنجره‌ای باز نیست",
        Language::Tr => "Açık pencere yok",
        Language::Uz => "Ochiq oyna yo‘q",
        Language::En | Language::Auto => "No open windows",
    }
}

/// The language the text is in, never `Auto`. Part of the menu bar's
/// rendered-content key.
pub fn language() -> Language {
    match chosen_language() {
        1 => Language::Es,
        3 => Language::Fr,
        4 => Language::Zh,
        14 => Language::ZhTw,
        5 => Language::Hi,
        6 => Language::Ar,
        7 => Language::Bn,
        8 => Language::Pt,
        9 => Language::Ru,
        10 => Language::Ko,
        11 => Language::Fa,
        13 => Language::Tr,
        15 => Language::Uz,
        12 => Language::De,
        _ => Language::En,
    }
}
