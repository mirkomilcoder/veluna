# "Veluna"ni tovushidan tanish

`crates/veluna-voice/src/veluna.f32` shu yerda yasaladi. Hech kimning ovozi yozib olinmagan.

1. `gen.py`, `gen2.py`: Piper ovozlari ismni, unga o'xshash so'zlarni va oddiy gaplarni aytadi (ovozlar sherpa-onnx relizlaridan).
2. `data2.py`: xona, shovqin (faqat ESC-10, CC BY) va balandlik qo'shiladi, `emb.py` Google'ning ochiq nutq modelidan o'tkazadi.
3. `train2.py`: bir necha qatlam ismni o'rganadi. `mine2.py` xatolarini topib, darsga qo'shadi.
4. `roc2.py`: darsda qatnashmagan ovozlarda o'lchaydi. `sinov.sh`: soatlab haqiqiy gapda necha marta adashadi.

Nutq modeli: Google `speech_embedding`, Apache 2.0, openWakeWord v0.5.1 relizidagi `embedding_model.onnx`.
