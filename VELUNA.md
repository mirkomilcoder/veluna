# Veluna ichidan

| Nima | Qayerda |
| --- | --- |
| Shisha (Liquid Glass): orqadagi rasmni chetlarida sindiradi | `apps/dock/src/glass.rs` |
| Harakatlar: prujina, bitta uslub | `apps/dock/src/motion.rs` |
| Boshqaruv paneli: Wi-Fi, Bluetooth, yorug'lik, ovoz, musiqa | `apps/dock/src/control_panel.rs` |
| Yashirin ikonkalar paneli | `crates/veluna-shell/src/tray_icons.rs`, `control_panel.rs` dagi `draw_tray` |
| Yashirin vazifalar paneliga joy qoldirgan oynalarni to'ldirish | `crates/veluna-shell/src/fit.rs` |
| Windows'ning eski ovoz oynasini yopish | `crates/veluna-shell/src/osd.rs` |
| Jonli orol | `apps/dock/src/live.rs` |
| Oroldagi tez tugmalar: ustda tutish, yonma-yon, uxlatmaslik, nafas | `apps/dock/src/live/quick.rs`, `crates/veluna-shell/src/arrange.rs` |
| Dock to'lqini: sichqoncha ortidan silliq ergashish | `crates/veluna-core/src/magnify.rs` dagi `glide`, `app/input.rs` dagi `lead_to` |
| Alt+Tab | `apps/dock/src/switcher.rs` |
| Win+Tab va ish stollari | `apps/dock/src/overview.rs`, `crates/veluna-shell/src/desktops.rs` |
| Win+Tab: oynalarning yumaloq burchagi | `apps/dock/src/overview/veil.rs` |
| Jonli fonning kichik surati (Win+Tab orqasi uchun) | `apps/dock/src/wallpaper/still.rs` |
| Shisha ikonkalar: orqasidan fon ko'rinadi, logo o'zgarmaydi | `crates/veluna-shell/src/tiles.rs` dagi `Clear`, `apps/dock/src/scene.rs` dagi `Pane` |
| Ish stolida chap tugma bilan belgilash: tanlash Explorer ichida, ramka dockda | `crates/veluna-hook` dagi `selecting`, `apps/dock/src/desktop_frame.rs` |
| Tugmalar | `crates/veluna-shell/src/switch_keys.rs` |
| Jonli fon: jarayon va chizish | `apps/dock/src/wallpaper.rs` |
| Jonli fon: ranglar, kun vaqti, V ning harakati | `apps/dock/src/wallpaper/scene.rs`, shader `ipak.hlsl` |
| Yangilanish | `apps/dock/src/update.rs` |
| O'rnatuvchi (nashr zipi oxiriga qo'shiladi) | `apps/setup` |
| Tepa panel shishasi: fon rasmining tepasidan yasaladi | `apps/dock/src/menubar/wall.rs` |
| Oldingi dasturni tez tutish (Pace) | `crates/veluna-shell/src/pace.rs`: `mind.rs` qaror, `windows_side.rs` ko'z va qo'l |
| Tepa paneldagi ko'rsatkich yorlig'i | `apps/dock/src/menubar/status_tip.rs` |

- Alt+Tab va Win+Tab: `config.json` ichida `windowSwitcher` (`false` = Windows'niki).
- Dock javob bermay qolsa, 0,7 soniyadan keyin Alt+Tab Windows'ga qaytadi.
- Yangilanish: GitHub'dagi so'nggi nashr imzosi tekshiriladi, bosilsagina o'rnatiladi, yangi versiya ishlamasa eskisi qaytadi.
- Pace: `config.json` ichida `keepFast` (`false` = o'chiq). Ushlab turilganlar `%LOCALAPPDATA%\Veluna\pace.txt` da yoziladi, Veluna qulasa qo'riqchi asliga qaytaradi. O'lchov: Actions → Tekshiruv → `tezlik`.
  - Natijalar (GitHub, 4 yadro, sun'iy yuk): protsessor band paytda dastur ochilishi to'rt o'lchovda 2,8-4,5 barobar tez. Disk: bir o'lchovda o'qish 3 barobar tez, keyingisida farq deyarli yo'q, fondagi yozish esa ikki barobar sekin. Xotira kam paytda yangi xotira olish 2,4 barobar tez, dastur ochilishida foyda yo'q.
- Inter o'rnatilgan bo'lsa Inter, bo'lmasa Segoe UI.
- Ko'z bilan tekshirish: `VELUNA_SHOTS=<papka>` bilan `tour::tour` testlari (`--ignored`).

## Reliz chiqarish

Bir martalik: Settings → Environments → `reliz`. Unda *Required reviewers* ga o'zingni, *Environment secrets* ga imzo kalitini (`VELUNA_KALIT`) qo'yasan. Kalit PEM yoki base64 ko'rinishida bo'ladi.

Har safar: `Cargo.toml` da versiyani oshirib main'ga qo'shasan, keyin Actions → Reliz → Run workflow. Yig'ish tugagach GitHub tasdiq so'raydi. Kalit noto'g'ri bo'lsa yoki versiya oldin chiqqan bo'lsa, nashr chiqmaydi. Yig'ish `tools/nashr.py` da.

Asos: Muelle v0.1.50, MIT. `LICENSE` undagi mualliflik yozuvini saqlaydi.
