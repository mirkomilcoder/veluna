# Reja: yordamchi va kundalik funksiyalar

Har bosqich alohida branch va PR. Relizga, tegga va versiyaga tegilmaydi.

| # | Bosqich | Qayerda | Tugadi degani |
| --- | --- | --- | --- |
| 1 | Tadqiqot, reja, Windowsda tekshiruv | `docs/`, `.github/workflows/` | tekshiruv PR da yuradi |
| 2 | Holatlar, ko'rinish, joy, menyu | `mascot/companion.rs`, `app/companion.rs`, `claude.rs`, `menu.rs` | 9 holatning rasmi, yorug'/qorong'i, Pro/Lite |
| 3 | AI ulash va suhbat oynasi | `crates/veluna-ai`, yangi `apps/dock/src/assistant/`, sozlamalar | soxta server bilan boshidan oxirigacha |
| 4 | Kompyuterdagi amallar | `veluna-ai::actions`, `quick_controls`, `media`, `veluna-search` | har amal, ruxsat va bekor qilish sinovi |
| 5 | Kundalik 6 funksiya | pastda | har biri alohida o'chiriladi |
| 6 | Gamer rejimi | `mascot/`, `desktop_icons.rs` | haqiqiy ikonkalar joyi o'zgarmaydi |
| 7 | Ovoz | alohida branch | sifati past bo'lsa, qo'shilmaydi |

## Qarorlar va sabablari

- **AI alohida crate** (`veluna-ai`): oyna yo'q, testlar tez, dockka tegmaydi. `reqwest` va `tokio` loyihada allaqachon bor, yangi tashqi kutubxona kerak emas.
- **Sarf tokenda, pulda emas.** Xizmatlar narxni API da bermaydi. Koddagi narx eskirsa, foydalanuvchini aldaydi.
- **`temperature` yuborilmaydi**: Claude API ning `2026-10-21` versiyasi uni rad etadi.
- **Himoyasiz `http` faqat shu kompyuter va uy tarmog'iga.** Aks holda kalit ochiq ketadi.
- **Begona matndan keyin har o'zgartirish so'raladi.** Nusxalangan matn yoki fayl nomi suhbatga kirsa, undagi yashirin buyruq o'zicha ovozni ham o'zgartira olmaydi.
- **Holat ustuvorligi:** ruxsat → savol → xato → tinglash → ish → o'ylash → tayyor → internet yo'q → bo'sh.
- **Bo'sh holatda taymer yo'q.** Hozirgi `companion.rs` tamoyili saqlanadi: harakat kompozitorda, amallar orasida bitta bir martalik taymer.

## Kundalik funksiyalarning joyi

| Funksiya | Joyi | Ochilishi |
| --- | --- | --- |
| Tez ko'rish | fayl ustidan o'sib chiqadigan oyna | Explorer da Space |
| Nusxalash tarixi | qidiruv oynasi ichida | qidiruvda bo'lim; tugmasi sozlanadi |
| Ilovalar ovozi | boshqaruv markazi, ovoz ostida | ovoz yonidagi o'q |
| Skrinshot rasmchasi va OCR | burchakda, 5 soniya | skrinshotdan keyin o'zi |
| Uxlatmaslik | orol kartasidagi tugma (tayyor) | bir bosish; batareya kam qolganda o'zi o'chadi |

Nusxalash tarixi `ExcludeClipboardContentFromMonitorProcessing` va
`CanIncludeInClipboardHistory = 0` belgisi bor matnni yozmaydi.

## Hali noaniq

- Bo'sh CPU, RAM va eng uzun to'xtash faqat haqiqiy kompyuterda (G1840) o'lchanadi. GitHub mashinasidagi raqam uning o'rnini bosmaydi.
- `README` dagi `npm ci` ishlamaydi: `package-lock.json` yo'q, `pnpm-lock.yaml` bor. Tekshiruv `pnpm` bilan yuradi.
