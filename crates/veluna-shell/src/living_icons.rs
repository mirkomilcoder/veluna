//! Icons of glass in the living wallpaper's own colours.
//!
//! Each look of the wallpaper has a sheet of small pictures, ray traced once
//! from its silk (`assets/shisha`): Windows' everyday apps as glass signs, and
//! bare tiles for every other app, whose own logo is laid on one unchanged.
//! Nothing is worked out per frame, so it is the same on every PC.

use veluna_config::WallpaperWorld as World;

use crate::{icons::IconImage, tiles};

/// Pixels of a picture's side on a sheet, and how many lie in a row.
const CELL: u32 = 192;
const ROW: u32 = 6;
const ROWS: u32 = 5;

/// The sheets' order: `assets/shisha/<name>.jpg`.
pub const LOOKS: [&str; 10] = [
    "dawn", "noon", "dusk", "evening", "night", "rest", "ocean", "emerald", "violet", "silver",
];

/// Which sheet belongs to the wallpaper of this world at this hour.
#[must_use]
pub fn look(world: World, hour: f32) -> usize {
    match world {
        World::Dawn => 0,
        World::Noon => 1,
        World::Dusk => 2,
        World::Evening => 3,
        World::Night => 4,
        World::Rest => 5,
        World::Ocean => 6,
        World::Emerald => 7,
        World::Violet => 8,
        World::Silver => 9,
        World::Day => match hour.rem_euclid(24.0) {
            4.0..7.0 => 0,
            7.0..16.0 => 1,
            16.0..19.0 => 2,
            19.0..23.0 => 3,
            _ => 4,
        },
    }
}

/// A sign on the sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Sign {
    Files,
    Bin,
    FullBin,
    Downloads,
    Settings,
    Veluna,
    Terminal,
    Notes,
    Calculator,
    Paint,
    Photos,
    Store,
    Camera,
    Clock,
    Calendar,
    Video,
    Tasks,
    Mail,
    Weather,
    Web,
    Music,
}

/// The first bare tile, and how many there are.
const BARE: u32 = 21;
const BARES: u32 = 5;

impl Sign {
    /// The sign of one of Windows' or Veluna's own apps; `None` for every
    /// other app, which keeps its logo. `id` is a path, or an app's name in
    /// Windows.
    #[must_use]
    pub fn of(id: &str) -> Option<Self> {
        let id = id.to_lowercase();
        let program = id.rsplit(['\\', '/']).next().unwrap_or_default();
        let exact = match program {
            "explorer.exe" | "file explorer.lnk" => Some(Self::Files),
            "downloads" => Some(Self::Downloads),
            "veluna-settings.exe" | "systemsettings.exe" | "control.exe" | "control panel.lnk"
            | "veluna settings.lnk" => Some(Self::Settings),
            "cmd.exe" | "powershell.exe" | "pwsh.exe" | "wt.exe" | "windowsterminal.exe"
            | "command prompt.lnk" | "windows powershell.lnk" => {
                Some(Self::Terminal)
            }
            "notepad.exe" | "notepad.lnk" => Some(Self::Notes),
            "calc.exe" | "calculatorapp.exe" => Some(Self::Calculator),
            "mspaint.exe" => Some(Self::Paint),
            "taskmgr.exe" | "task manager.lnk" => Some(Self::Tasks),
            "photos.exe" => Some(Self::Photos),
            _ => None,
        };
        exact.or_else(|| {
            [
                ("windows.immersivecontrolpanel", Self::Settings),
                ("microsoft.windowsterminal", Self::Terminal),
                ("microsoft.windowsnotepad", Self::Notes),
                ("microsoft.windowscalculator", Self::Calculator),
                ("microsoft.paint", Self::Paint),
                ("microsoft.windows.photos", Self::Photos),
                ("microsoft.windowsstore", Self::Store),
                ("microsoft.windowscamera", Self::Camera),
                ("microsoft.windowsalarms", Self::Clock),
                ("microsoft.zunevideo", Self::Video),
                ("microsoft.zunemusic", Self::Music),
                ("microsoft.windowscommunicationsapps", Self::Mail),
                ("microsoft.bingweather", Self::Weather),
            ]
            .into_iter()
            .find(|(name, _)| id.contains(name))
            .map(|(_, sign)| sign)
        })
    }
}

/// How far a point is from the tile's edge, in halves of the picture's side:
/// the outline the pictures were drawn with.
fn outline(x: f32, y: f32) -> f32 {
    const HALF: f32 = 0.90;
    const ROUND: f32 = 0.50;
    const BEND: f32 = 2.7;
    let (x, y) = (x.abs() - HALF + ROUND, y.abs() - HALF + ROUND);
    (x.max(0.0).powf(BEND) + y.max(0.0).powf(BEND)).powf(1.0 / BEND) + x.max(y).min(0.0) - ROUND
}

/// The sheet in use, for the other programs of Veluna.
#[must_use]
pub fn shared() -> Option<std::path::PathBuf> {
    let folder = std::env::var_os("LOCALAPPDATA")?;
    Some(std::path::Path::new(&folder).join(r"Veluna\shisha.jpg"))
}

/// A sheet, decoded.
pub struct Sheet(IconImage);

impl Sheet {
    /// `jpeg` is one of `assets/shisha`. The caller has entered COM.
    #[must_use]
    pub fn read(jpeg: &[u8]) -> Option<Self> {
        let (width, height) = (CELL * ROW, CELL * ROWS);
        crate::imagery::decode(jpeg, width, 4_000_000)
            .filter(|sheet| (sheet.width, sheet.height) == (width, height))
            .map(Self)
    }

    /// One picture as a tile `side` pixels square, premultiplied, its margin
    /// that of the other tiles at `scale_percent`.
    fn picture(&self, at: u32, side: u32, scale_percent: u32) -> IconImage {
        let (left, top) = ((at % ROW) * CELL, (at / ROW) * CELL);
        // The pictures were drawn with the usual margin.
        let grow = (1.0 - 2.0 * tiles::INSET) / (1.0 - 2.0 * tiles::inset_for(scale_percent));
        let half = side as f32 / 2.0;
        let step = CELL as f32 / side as f32 * grow;
        let sheet = |x: usize, y: usize| {
            let x = x.min(CELL as usize - 1) + left as usize;
            let y = y.min(CELL as usize - 1) + top as usize;
            &self.0.bgra[(y * self.0.width as usize + x) * 4..][..3]
        };
        let mut bgra = Vec::with_capacity((side * side * 4) as usize);
        for y in 0..side {
            for x in 0..side {
                let away = |at: u32| (at as f32 + 0.5 - half) / half * grow;
                let edge = outline(away(x), away(y)) / grow * half;
                let cover = (0.5 - edge).clamp(0.0, 1.0);
                if cover <= 0.0 {
                    bgra.extend([0; 4]);
                    continue;
                }
                // The mean of what falls under the pixel, or between pixels
                // where the picture is made larger.
                let place = |at: u32| (away(at) + 1.0) / 2.0 * CELL as f32;
                let (cx, cy) = (place(x), place(y));
                let reach = (step / 2.0).max(0.5);
                let (mut sum, mut weight) = ([0.0f32; 3], 0.0f32);
                let span = |middle: f32| {
                    (middle - reach).floor().max(0.0) as usize
                        ..=((middle + reach).ceil().max(1.0) as usize - 1)
                };
                let share = |middle: f32, at: usize| {
                    ((middle + reach).min(at as f32 + 1.0) - (middle - reach).max(at as f32))
                        .max(0.0)
                };
                for sy in span(cy) {
                    let tall = share(cy, sy);
                    for sx in span(cx) {
                        let part = tall * share(cx, sx);
                        for (sum, value) in sum.iter_mut().zip(sheet(sx, sy)) {
                            *sum += f32::from(*value) * part;
                        }
                        weight += part;
                    }
                }
                let weight = weight.max(1e-6);
                bgra.extend(sum.map(|sum| (sum / weight * cover + 0.5) as u8));
                bgra.push((cover * 255.0 + 0.5) as u8);
            }
        }
        IconImage {
            width: side,
            height: side,
            bgra,
        }
    }

    #[must_use]
    pub fn sign(&self, sign: Sign, side: u32, scale_percent: u32) -> IconImage {
        self.picture(sign as u32, side, scale_percent)
    }

    /// `image`, an app's own logo, on a bare tile. Which of the bare tiles
    /// depends on `id`, so that neighbours differ and each app keeps its own.
    #[must_use]
    pub fn logo(
        &self,
        id: &str,
        image: &IconImage,
        glyph: &tiles::Glyph,
        side: u32,
        scale_percent: u32,
    ) -> IconImage {
        let mixed = id
            .to_lowercase()
            .bytes()
            .fold(0x811c_9dc5_u32, |hash, byte| {
                (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
            });
        let plate = self.picture(BARE + (mixed >> 8) % BARES, side, scale_percent);
        tiles::on_glass(plate, image, glyph, scale_percent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet() -> Sheet {
        let mut bgra = Vec::new();
        for y in 0..CELL * ROWS {
            for x in 0..CELL * ROW {
                let at = (y / CELL) * ROW + x / CELL;
                bgra.extend([(at * 9) as u8, 100, 200, 255]);
            }
        }
        Sheet(IconImage {
            width: CELL * ROW,
            height: CELL * ROWS,
            bgra,
        })
    }

    #[test]
    fn everyday_apps_have_signs_and_others_keep_their_logos() {
        let store = r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App";
        assert_eq!(Sign::of(store), Some(Sign::Calculator));
        assert_eq!(Sign::of(r"C:\Windows\explorer.exe"), Some(Sign::Files));
        assert_eq!(Sign::of(r"C:\Windows\System32\cmd.exe"), Some(Sign::Terminal));
        for other in [
            r"C:\Users\a\AppData\Roaming\Telegram Desktop\Telegram.exe",
            r"C:\Program Files\Google\Chrome\Application\chrome.exe",
            r"C:\Program Files\Microsoft Office\root\Office16\EXCEL.EXE",
            r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        ] {
            assert_eq!(Sign::of(other), None);
        }
    }

    #[test]
    fn a_picture_is_cut_from_its_own_place_at_every_size() {
        let sheet = sheet();
        for side in [24, 48, 60, 137, 192, 256] {
            for scale in [75, 100, 125] {
                let image = sheet.sign(Sign::Settings, side, scale);
                assert_eq!((image.width, image.height), (side, side));
                let at = |x: u32, y: u32| &image.bgra[((y * side + x) * 4) as usize..][..4];
                assert_eq!(at(side / 2, side / 2), [36, 100, 200, 255], "{side} {scale}");
                assert_eq!(at(0, 0), [0; 4]);
                for pixel in image.bgra.as_chunks::<4>().0 {
                    assert!(pixel[..3].iter().all(|value| *value <= pixel[3]));
                }
            }
        }
    }

    #[test]
    fn every_world_has_a_look_and_the_day_goes_through_five() {
        let mut seen = std::collections::BTreeSet::new();
        for hour in 0..24 {
            seen.insert(look(World::Day, hour as f32));
        }
        assert_eq!(seen.len(), 5);
        assert_eq!(LOOKS[look(World::Silver, 3.0)], "silver");
        assert_eq!(LOOKS[look(World::Rest, 3.0)], "rest");
    }
}
