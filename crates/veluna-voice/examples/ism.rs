//! Where "Veluna" is heard in recordings (16 kHz, one channel, 16 bits):
//! `cargo run --release -p veluna-voice --example ism -- a.wav b.wav`.

use veluna_voice::spot::{CERTAIN, SOON, SURE, Spotter};

fn main() -> std::io::Result<()> {
    let mut bars = [(0.5, 0), (0.65, 0), (SURE, 0), (0.9, 0), (0.95, 0)];
    let mut soon = 0;
    let mut seconds = 0.0;
    for path in std::env::args().skip(1) {
        let bytes = std::fs::read(&path)?;
        let samples: Vec<i16> =
            bytes.get(44..).unwrap_or_default().as_chunks::<2>().0.iter().map(|two| i16::from_le_bytes(*two)).collect();
        seconds += samples.len() as f32 / 16_000.0;
        let mut spotter = Spotter::default();
        let (mut best, mut at) = (0.0, 0.0);
        // As in the dock: at the start of what is said, or very surely.
        let begin = samples.iter().position(|sample| sample.unsigned_abs() > 900).unwrap_or(0);
        let mut wakes = false;
        for (piece, sound) in samples.chunks(1000).enumerate() {
            let sure = spotter.hear(sound, true);
            let begun = ((piece + 1) * 1000).saturating_sub(begin) + 8000;
            wakes |= sure >= SURE && (begun <= SOON || sure >= CERTAIN);
            if sure > best {
                (best, at) = (sure, (piece + 1) as f32 / 16.0);
            }
        }
        soon += usize::from(wakes);
        for (bar, count) in &mut bars {
            *count += usize::from(best >= *bar);
        }
        println!("{best:.3} {at:.1} {path}");
    }
    println!("{seconds:.0} soniya, eshitildi: {bars:?}, uyg'ondi: {soon}");
    Ok(())
}
