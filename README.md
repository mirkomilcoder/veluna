# Veluna OS

Windows 11 uchun macOS Tahoe uslubidagi qobiq: suyuq shishali dock va tepa
panel, Dynamic Island, boshqaruv markazi, Alt+Tab va Win+Tab, jonli fon.

A macOS Tahoe style shell for Windows 11: a Liquid Glass dock and menu bar, a
Dynamic Island, a control center, window switchers and a living wallpaper.

Muallif / Author: **Mirkomil Noraliyev**

## Yig'ish / Build

```
cargo build --release -p veluna -p veluna-hook
cd apps/settings && npm ci && npm run tauri build
```

## Yangilanish / Updates

Veluna kuniga bir marta shu sahifadagi nashrlarni tekshiradi va orolda taklif
qiladi. Har bir nashr imzolanadi; yangi versiya ishga tushmasa, eskisi o'zi
qaytadi.

Veluna looks at this page's releases once a day and offers them on the island.
Every release is signed, and if a new version does not start, the previous one
comes back by itself.

## Litsenziya / License

MIT, see [LICENSE](LICENSE).
