//! The signs, without a screen.
use super::*;
use crate::mascot::art::{color, pose_image};

pub(in crate::mascot) const MOODS: [(&str, Mood); 10] = [
    ("tinglash", Mood::Listening),
    ("oylash", Mood::Thinking),
    ("qidirish", Mood::Working(Job::Search)),
    ("yozish", Mood::Working(Job::Write)),
    ("yuklash", Mood::Working(Job::Load)),
    ("savol", Mood::Question),
    ("ruxsat", Mood::Permission),
    ("tayyor", Mood::Done),
    ("xato", Mood::Failed),
    ("internetsiz", Mood::Offline),
];

const CHARACTERS: [Character; 7] = [
    Character::Crab,
    Character::Cat,
    Character::Fox,
    Character::Capybara,
    Character::Mochi,
    Character::Girl,
    Character::Santa,
];

#[test]
fn every_sign_fits_over_its_head_and_no_two_are_alike() {
    let mut seen = Vec::new();
    for (name, mood) in MOODS {
        let pieces = mood.pieces();
        assert!(!pieces.is_empty(), "{name}");
        for (grid, _, y) in &pieces {
            // The companion's window has 14 cells of room over its head.
            assert!(y + grid.len() as f32 + GAP <= 14.0, "{name}");
            for cell in grid.iter().flatten().filter(|cell| **cell != b'.') {
                assert!(color(*cell).is_some(), "{name}: {}", *cell as char);
            }
        }
        let grids: Vec<_> = pieces.into_iter().map(|(grid, ..)| grid).collect();
        assert!(!seen.contains(&grids), "{name}");
        seen.push(grids);
    }
}

/// `VELUNA_SHOTS=<folder> cargo test -p veluna signs_sheet -- --ignored`
#[test]
#[ignore = "Saves every sign over every mascot, without a screen"]
fn signs_sheet() -> Result<()> {
    let folder = std::env::var_os("VELUNA_SHOTS")
        .ok_or_else(|| anyhow::anyhow!("set VELUNA_SHOTS to a folder"))?;
    let (cell, tile) = (4u32, (34 * 4u32, 46 * 4u32));
    let (width, height) = (
        tile.0 * MOODS.len() as u32,
        tile.1 * CHARACTERS.len() as u32,
    );
    // A middle grey: the outline must hold on light and dark alike.
    let mut rgba = [140, 146, 158, 255].repeat((width * height) as usize);
    let mut put = |image: &IconImage, left: i32, top: i32| {
        for y in 0..image.height as i32 {
            for x in 0..image.width as i32 {
                let from = ((y * image.width as i32 + x) * 4) as usize;
                let p = &image.bgra[from..from + 4];
                let (x, y) = (left + x, top + y);
                if p[3] > 0 && x >= 0 && y >= 0 && x < width as i32 && y < height as i32 {
                    let to = ((y * width as i32 + x) * 4) as usize;
                    rgba[to..to + 4].copy_from_slice(&[p[2], p[1], p[0], 255]);
                }
            }
        }
    };
    let unit = cell as f32;
    for (row, character) in CHARACTERS.into_iter().enumerate() {
        for (column, (_, mood)) in MOODS.into_iter().enumerate() {
            let body = pose_image(character, mood.face(), false, cell);
            let left = (column as u32 * tile.0 + (tile.0 - body.width) / 2) as i32;
            let top = ((row as u32 + 1) * tile.1 - body.height - 8) as i32;
            put(&body, left, top);
            if mood == Mood::Question {
                let (x, y) = arm_at(character);
                put(
                    &image(&arm(character), unit),
                    left + (x * unit) as i32,
                    top + (y * unit) as i32,
                );
            }
            let pieces = mood.pieces();
            let wide = pieces
                .iter()
                .map(|(grid, x, _)| x + grid[0].len() as f32)
                .fold(0.0, f32::max);
            let tall = pieces
                .iter()
                .map(|(grid, _, y)| y + grid.len() as f32)
                .fold(0.0, f32::max);
            for (grid, x, y) in &pieces {
                put(
                    &image(grid, unit),
                    left + ((body.width as f32 - wide * unit) / 2.0 + x * unit) as i32,
                    top + ((y - tall - GAP) * unit) as i32,
                );
            }
        }
    }
    let file = std::fs::File::create(std::path::Path::new(&folder).join("yordamchi-belgilar.png"))?;
    let mut encoder = png::Encoder::new(file, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(&rgba)?;
    Ok(())
}
