# Veluna OS

Windows 11 uchun macOS Tahoe uslubidagi qobiq: suyuq shishali dock va tepa
panel, Dynamic Island, boshqaruv markazi, Alt+Tab va Win+Tab, jonli fon.

A macOS Tahoe style shell for Windows 11: a Liquid Glass dock and menu bar, a
Dynamic Island, a control center, window switchers and a living wallpaper.

Muallif / Author: **Mirkomil Noraliyev**

## O'rnatish / Install

[Veluna-Setup-0.4.3.exe](https://github.com/mirkomilcoder/veluna/releases/download/v0.4.3/Veluna-Setup-0.4.3.exe)
ni yuklab oling va oching. Administrator huquqi kerak emas. Dastur kod imzosi
sertifikatisiz, shuning uchun Windows SmartScreen ogohlantirishi mumkin.

Download and open
[Veluna-Setup-0.4.3.exe](https://github.com/mirkomilcoder/veluna/releases/download/v0.4.3/Veluna-Setup-0.4.3.exe).
No administrator rights are needed. It has no code signing certificate, so
Windows SmartScreen may warn about it.

Zaif kompyuterda Veluna o'zi yengil ishlaydi (Lite), kuchlisida hamma bezaklari
bilan (Pro). Sozlamalar → Tizim → Unumdorlik da o'zingiz ham tanlay olasiz.

On a modest PC Veluna runs light by itself (Lite), on others with all its looks
(Pro). Settings → System → Performance lets you choose.

Oldingi dastur kutib qolsa, unga xalaqit berayotgan fon ishlari yo'l beradi va
shu zahoti yana to'liq tezlikda ishlaydi. Hech narsa to'xtatilmaydi va
yopilmaydi. Sozlamalar → Tizim da o'chirsa bo'ladi.

While the app in front waits, background jobs in its way step back, and run at
full speed again right after. Nothing is stopped or closed. Settings → System
turns it off.

## Versiyalar / Versions

[Barcha versiyalar / All versions](https://github.com/mirkomilcoder/veluna/releases):
har bir versiyaning o'rnatuvchisi "Assets" ostida turadi (0.3.0 dan). Each
version's installer is under its "Assets" (from 0.3.0).

## Yig'ish / Build

```
cargo build --release -p veluna -p veluna-hook -p veluna-setup
cd apps/settings && npm ci && npm run tauri build
```

## Yangilanish / Updates

Veluna har ikki daqiqada shu sahifadagi nashrlarni bitta kichik so‘rov bilan tekshiradi va orolda taklif
qiladi. Har bir nashr imzolanadi; yangi versiya ishga tushmasa, eskisi o'zi
qaytadi.

Veluna glances at this page's releases every two minutes, with one small request, and offers them on the island.
Every release is signed, and if a new version does not start, the previous one
comes back by itself.

## Litsenziya / License

MIT, see [LICENSE](LICENSE).
