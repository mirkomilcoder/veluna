//! What the buddy is drawn with: its measures and faces, and the pictures of
//! what it eats, holds and wears (`things.png`, see `tools/things.py`).

use std::{collections::HashMap, sync::OnceLock};

/// A small picture, straight red, green, blue and alpha.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sprite {
    /// In its own pixels, `fine` of them to one of the buddy's units.
    pub width: usize,
    pub height: usize,
    pub fine: f32,
    pub cells: Vec<[u8; 4]>,
}

impl Sprite {
    /// Its size in units.
    #[must_use]
    pub fn size(&self) -> (f32, f32) {
        (
            self.width as f32 / self.fine,
            self.height as f32 / self.fine,
        )
    }
}

/// The terracotta of Claude Code's robot.
pub const CLAY: [u8; 3] = [218, 119, 86];

fn sheet() -> &'static HashMap<&'static str, Sprite> {
    static SHEET: OnceLock<HashMap<&'static str, Sprite>> = OnceLock::new();
    SHEET.get_or_init(|| read_sheet().unwrap_or_default())
}

/// Cuts the sheet up by its index: the size of a place and how many stand in
/// a row; then each picture's name, its pixels and its larger side in units.
fn read_sheet() -> Option<HashMap<&'static str, Sprite>> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(include_bytes!("things.png")))
        .read_info()
        .ok()?;
    let mut pixels = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut pixels).ok()?;
    if (info.color_type, info.bit_depth) != (png::ColorType::Rgba, png::BitDepth::Eight) {
        return None;
    }
    let (pixels, _) = pixels.as_chunks::<4>();
    let across = info.width as usize;
    let mut lines = include_str!("things.txt").lines();
    let mut numbers = lines.next()?.split(' ').map(str::parse::<usize>);
    let (place, row) = (numbers.next()?.ok()?, numbers.next()?.ok()?);
    let mut sheet = HashMap::new();
    for (at, line) in lines.enumerate() {
        let mut parts = line.split(' ');
        let name = parts.next()?;
        let width: usize = parts.next()?.parse().ok()?;
        let height: usize = parts.next()?.parse().ok()?;
        let units: f32 = parts.next()?.parse().ok()?;
        let (left, top) = (at % row * place + 1, at / row * place + 1);
        let mut cells = Vec::with_capacity(width * height);
        for y in top..top + height {
            cells.extend_from_slice(pixels.get(y * across + left..y * across + left + width)?);
        }
        sheet.insert(
            name,
            Sprite {
                width,
                height,
                fine: width.max(height) as f32 / units,
                cells,
            },
        );
    }
    Some(sheet)
}

/// A picture of the sheet, by its name.
#[must_use]
pub fn sprite(name: &str) -> Option<&'static Sprite> {
    sheet().get(name)
}

pub const FOODS: [&str; 31] = [
    "apple",
    "banana",
    "burger",
    "pizza",
    "icecream",
    "cookie",
    "donut",
    "cake",
    "sushi",
    "taco",
    "fries",
    "watermelon",
    "strawberry",
    "cherry",
    "grapes",
    "plov",
    "samsa",
    "bread",
    "egg",
    "cheese",
    "carrot",
    "corn",
    "mushroom",
    "candy",
    "lollipop",
    "popcorn",
    "ramen",
    "pepper",
    "coffee",
    "tea",
    "boba",
];

pub const THINGS: [&str; 32] = [
    "guitar",
    "mic",
    "trumpet",
    "drum",
    "ball",
    "football",
    "basketball",
    "balloon",
    "kite",
    "umbrella",
    "flower",
    "gift",
    "trophy",
    "flag",
    "lamp",
    "sword",
    "wand",
    "camera",
    "gamepad",
    "dumbbell",
    "rocket",
    "plane",
    "duck",
    "fish",
    "cactus",
    "bell",
    "clock",
    "key",
    "snowman",
    "phone",
    "globe",
    "paper",
];

pub const HATS: [&str; 16] = [
    "tophat",
    "crown",
    "partyhat",
    "cap",
    "chefhat",
    "cowboy",
    "wizard",
    "santahat",
    "headphones",
    "halo",
    "helmet",
    "pirate",
    "doppi",
    "beanie",
    "bow",
    "gradcap",
];

/// How it feels, drawn over the body.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Face {
    #[default]
    Calm,
    Happy,
    Love,
    Sad,
    Sleep,
    Wide,
    Cool,
    Angry,
    Wink,
    Dizzy,
    Star,
    Focus,
    Open,
    Chew,
}

impl Face {
    pub const ALL: [Self; 14] = [
        Self::Calm,
        Self::Happy,
        Self::Love,
        Self::Sad,
        Self::Sleep,
        Self::Wide,
        Self::Cool,
        Self::Angry,
        Self::Wink,
        Self::Dizzy,
        Self::Star,
        Self::Focus,
        Self::Open,
        Self::Chew,
    ];
}

/// Where the robot's parts go, in units from the middle of its feet (up is
/// negative). Claude Code's square robot, by its own measures: every edge
/// falls on a whole unit, so at rest it is as sharp as the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Skin {
    pub width: f32,
    pub height: f32,
    /// How high the body's lower edge is over the floor.
    pub lift: f32,
    /// The middle of each leg.
    pub legs: [f32; 4],
    /// Where an arm begins, right of the middle; the left one mirrors it.
    pub shoulder: (f32, f32),
    /// The top of its head, for a hat.
    pub crown: f32,
    /// How far a resting arm shows.
    pub resting_arm: f32,
}

impl Skin {
    #[must_use]
    pub const fn robot() -> Self {
        Self {
            width: 18.0,
            height: 13.0,
            lift: 4.0,
            legs: [-8.0, -4.0, 4.0, 8.0],
            shoulder: (9.0, -11.0),
            crown: -17.0,
            resting_arm: 2.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_named_thing_is_on_the_sheet_and_drawn() {
        for name in FOODS.iter().chain(&THINGS).chain(&HATS) {
            let sprite = sprite(name);
            assert!(
                sprite.is_some_and(|sprite| sprite.cells.iter().any(|cell| cell[3] != 0)),
                "{name}"
            );
        }
    }
}
