# Tadqiqot: Windowsda har kuni nima yetishmaydi

Sana: 2026-12-28. Manbalar: Microsoft hujjatlari, PowerToys GitHub, forumlar va
sharhlar. Reddit mavzulari maqolalardagi iqtiboslar orqali ko'rildi, o'zi
ochilmadi. Foyda va murakkablik (1-5) — bizning bahoyimiz, o'lchov emas.

Qoida: haftada bir necha marta kerak, foydasi 4-5, murakkabligi 1-3.

| Funksiya | Kimga kerak | Dalil | Velunada | Windowsda | Foyda | Murakkab | Qaror |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Faylni Space bilan tez ko'rish | hammaga: rasm, PDF, matnni ochmasdan ko'rish | [PowerToys Peek](https://learn.microsoft.com/windows/powertoys/peek) 0.95 dan Space ni standart qildi; [Spider's Web](https://spidersweb.pl/2025/10/windows-quick-look-peek.html): GitHubda o'nlab so'rov | yo'q | yo'q (faqat PowerToys) | 5 | 3 | **Olamiz** |
| Nusxalash tarixi: qidiruv, mahkamlash | matn bilan ishlaydigan hamma | [Microsoft](https://www.microsoft.com/en-gb/windows/tips/clipboard-history): 25 ta yozuv, qayta yoqilganda o'chadi; [Help Desk Geek](https://helpdeskgeek.com/best-clipboard-managers-windows-11/): har biri 4 MB gacha | yo'q | bor, cheklangan | 5 | 3 | **Olamiz** |
| Har ilovaga alohida ovoz | musiqa va qo'ng'iroq birga bo'lganda | [WindowsForum](https://windowsforum.com/news/eartrumpet-for-windows-11-easier-per-app-volume-and-playback-device-controls.452847/): ikki bosish va pastga surish bezovta qiladi | yo'q (faqat umumiy) | bor (Win+Ctrl+V), 21H2 da Sozlamalar ichida | 4 | 2 | **Olamiz** |
| Ekrandan matn olish (OCR) | rasm, video, xato oynasidan nusxa olish | [Pureinfotech](https://pureinfotech.com/extract-text-images-windows-11): Snipping Tool endi qiladi; [gHacks](https://www.ghacks.net/2023/11/20/how-to-copy-image-text-quickly-in-windows-11/): kamida 23H2 kerak | yo'q | yangi versiyada bor, 21H2 da yo'q | 4 | 2 | **Olamiz**, skrinshot rasmchasi ichida |
| Skrinshotdan keyingi rasmcha | xabar va hujjatga rasm qo'shadiganlar | [Geekflare](https://geekflare.com/guides/best-snipping-tools-for-mac/): macOS da bor. Qarshi fikr: [Unsung](https://unsung.aresluna.org/windows-does-it-better-pt-2/): uni har safar yopish charchatadi, o'zi ham rasmga tushadi | yo'q | qisman (bildirishnoma) | 4 | 3 | **Olamiz**: o'zi ketadi, rasmga tushmaydi, o'chiriladi |
| Uxlatmaslik (yuklash, taqdimot) | uzoq yuklash va taqdimotda | [PowerToys Awake](https://learn.microsoft.com/windows/powertoys/awake): vaqtga yoki muddatgacha | yo'q | yo'q (quvvat sozlamasini o'zgartirish kerak) | 4 | 1 | **Olamiz** |
| Ekran burchaklari | macOS dan kelganlar | [WinXCorners](https://www.thewindowsclub.com/download-mac-os-x-lions-launchpad-for-windows-7), [HotCornersWin](https://github.com/flexits/HotCornersWin) | qisman: o'ng past burchak ish stolini ochadi | faqat o'sha burchak | 3 | 2 | Yo'q: bexosdan ishga tushadi, oddiy odam topmaydi |
| Oynani chetga joylash | hammaga | [TechRadar](https://www.techradar.com/computing/software/i-started-using-a-mac-full-time-for-work-but-these-are-the-things-i-miss-from-windows-11-that-made-me-switch-back): Windowsniki macOS nikidan yaxshi | Windowsniki ishlaydi | bor, yaxshi | 2 | 4 | Yo'q: bor narsani buzish xavfi |
| Birdan qayta nomlash | fotograf, ofis | [PowerRename](https://learn.microsoft.com/windows/powertoys); [BGR](https://bgr.com/2184679/macos-features-missing-windows-11/) | yo'q | oddiysi bor | 3 | 3 | Yo'q: haftada bir necha marta kerak emas |

## Space tugmasining tuzog'i

Peek fayl nomini yozayotganda ham Space ni ushlab olgan: [xato tavsifi](https://vijaidjearam.github.io/blog/powertoys/2026/03/24/PowerToys-Peek-on-Spacebar-Is-a-UX-Trap-in-Windows-11.html),
[Microsoft Q&A](https://learn.microsoft.com/en-us/answers/questions/5765543/error-message-when-naming-file-folder-with-space);
PowerToys keyin tuzatgan (#44995). Bizda birinchi kundan: nom o'zgartirish,
qidiruv va manzil qatorida, hamda fayl tanlanmaganda Space Windowsniki.

## AI yordamchida nima bezovta qiladi

- Hamma joyga tiqishtirilgani va so'ralmagan paytda chiqishi: [Pureinfotech](https://pureinfotech.com/microsoft-windows-11-ai-brakes-copilot-recall/). → O'zicha gapirmaydi.
- Matn ustini to'sadigan suzuvchi tugma; Microsoft uni ko'chiriladigan qildi: [GB News](https://www.gbnews.com/tech/microsoft-ai-copilot-update). → Suriladi, bir bosishda yashirinadi.
- CPU va batareya sarfi: [Yahoo Finance](https://finance.yahoo.com/sectors/technology/articles/microsoft-removes-unnecessary-windows-feature-194700878.html). → Bo'sh turganda taymersiz.
- Sichqoncha ustidan o'tsa ochilishi: [The Register](https://forums.theregister.com/forum/all/2024/03/05/copilot_update_windows_11_beta_build/). → Faqat bosganda ochiladi.
- Ishonch yetishmasligi: [Windows Central](https://www.windowscentral.com/microsoft/windows-11/user-reactions-show-microsofts-ai-problem-on-windows-11-isnt-technical-its-trust). → Nima yuborilayotgani oldindan ko'rinadi, telemetriya yo'q.
