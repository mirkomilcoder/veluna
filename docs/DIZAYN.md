# Dizayn qoidalari

Muallif talabi. Har bir ish shu ro'yxat bilan boshlanadi va shu bilan tugaydi.

## Boshlashdan oldin

1. Hozir ekranda nima turganiga qara: rasm, haqiqiy oyna, haqiqiy fon.
2. Uni qattiq tanqid qil: nima ortiqcha, nima xunuk, nima o'ylantiradi.
3. Bitta gap bilan yoz: odam buni ochganda nima qilmoqchi?

## Qanday bo'lishi kerak

- Birinchi qarashda "vov". Keyin charchatmaydi va zeriktirmaydi.
- Kam rang, kam narsa. Rang fondan keladi, tugmadan emas.
- Tanish shakl: odam o'rganmaydi, ko'rgan zahoti biladi.
- Ortiqcha so'z va qadam yo'q. Ikonka aytgan narsani matn takrorlamaydi.
- Hamma joyda bir xil: shisha, burchak, harakat, soya.
- Harakat 200-350 ms. Tez-tez ko'rinadigani qisqaroq.
- Boshqa ilovalarning logosi o'zgarmaydi.
- Eski kompyuterda ham silliq: og'ir effekt o'zi yengiliga o'tadi yoki o'chadi.
- Ko'rinmayotgan narsa ishlamaydi: na chizish, na taymer.

## Namuna

Muallif tasdiqlagan ikki sahifa: "Jonli muhit" (tepa panel, orol, boshqaruv
markazi, taqvim) va "To'liq Veluna" (ish stoli, dock, ikonkalar). O'lcham, rang
va harakat shulardan raqamma-raqam olinadi, chamalab emas.

- Shishani jonli fonning o'zi chizadi (`glass_board`, `ipak.hlsl: panes`).
- Shisha doim to'q: fonning yorug' joyini o'zi xiralashtiradi, yozuv oq.
- Papka, savat, sozlama kabi standart belgilar shisha, rangi fondan. Telegram,
  Chrome, Excel kabi ilovalar o'z logosida, faqat orqasi shisha.
- Ochiladigan panel bo'laklarga bo'lingan: har biri alohida tushadi, bosilganda
  ozgina cho'kadi (`control_panel.rs: fall, sink`). Yoqilgan narsa bitta ko'k.
- Belgilash: jonli fonda shisha varaq (`Slot::Choice`), ostida fon yuraveradi.
- Sozlamalar: har sahifa jonli rasm bilan boshlanadi (`Stage.tsx`), keyin bir
  necha asosiy sozlama, qolgani nomi ortida yig'ilgan (`Fold`). Uzun izoh "?"
  ortida. Sahifa belgilari bitta shishadan, har biriga rang berilmaydi.
- Hey Veluna: ekran chetida nur yo'q. Tepadagi orol silliq tushadi, ishini
  qiladi va yig'iladi.

## Tugatgandan keyin

1. Yana qattiq tanqid qil: rasmda va haqiqiy Windowsda.
2. Och va qorong'i fonda, 100% va 200% kattalikda ko'r.
3. "Animatsiyalarsiz" va "Yengil" rejimda ham sina.
4. Topilgan kamchilik tuzatilmaguncha ish tugamagan.
