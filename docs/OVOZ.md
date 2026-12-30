# Hey Veluna

Muallif talablari va ular qayerda bajariladi.

| # | Nima | Qayerda | Holati |
| --- | --- | --- | --- |
| 1 | Miya: o'zbekcha buyruqlar, sonlar, vaqt | `crates/veluna-voice` | tayyor, testlar bilan |
| 2 | Quloq: mikrofon, shovqin, Vosk o'zbekcha model | alohida jarayon, `veluna.exe --voice` | keyingi |
| 3 | Qo'l: ilova, qo'shiq, budilnik, eslatma, ovoz | dockdagi bor funksiyalar | keyingi |
| 4 | Sozlash: yuklash, "Hey Veluna" ni o'rganish, egasini tanish | sozlamalarda "Ovoz" sahifasi | keyingi |
| 5 | 4 xil ovoz | tirik ovoz yozuvlari, `reply::Line` ro'yxati | ovoz yozuvi kerak |
| 6 | AI: API kalit yoki lokal model | `tools.rs` dagi asboblar | asboblar tayyor |
| 7 | Telegram: yozish va qo'ng'iroq | rasmiy `tg://` havolalari, so'ragandan keyin | keyingi |
| 8 | Orolda ko'rinishi | `apps/dock/src/live.rs` | orol yangi dizayni bilan |

## Qoidalar

- **Ovoz kompyuterdan chiqmaydi.** Tanish ham, tushunish ham shu yerda.
- **Boshqalarga ta'sir qiladigan ish so'raladi:** xabar, qo'ng'iroq, o'chirish. Ovozdan ham, AI dan ham bir xil (`reply::question`).
- **AI faqat ro'yxatdagi asboblarni ishlatadi.** Buyruq qatori, skript va administrator huquqi ro'yxatda yo'q.
- **Ekran va Chrome'ni ko'rish** sozlamada ruxsat berilmaguncha AI ga taklif ham qilinmaydi. Ekrandagi matn buyruq emas.
- **Egasining ovozi qulf emas.** Yozib olingan ovoz aldashi mumkin, shuning uchun pul va o'chirish ishlari ovozga ishonib topshirilmaydi.
- **Kuchsiz kompyuterda** doim tinglamaydi, tugma bosilganda ishlaydi.

## Ovoz yozuvi uchun matnlar

`crates/veluna-voice/src/reply.rs` dagi 23 ta gap. Har ovozga bitta odam, tinch xonada, 48 kHz, har gap alohida fayl: `labbay.wav`, `salom.wav` va hokazo.
