//! What the buddy is drawn with: a palette, the robot's parts and faces, and
//! the sheet of things it eats, holds and wears (`sprites.txt`).

use std::{collections::HashMap, sync::OnceLock};

/// A small picture, one color a cell; alpha 0 is nothing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sprite {
    pub width: usize,
    pub height: usize,
    pub cells: Vec<[u8; 4]>,
}

impl Sprite {
    /// From rows of letters, `.` being nothing.
    pub fn from_rows<R: AsRef<[u8]>>(rows: &[R], color: impl Fn(u8) -> Option<[u8; 3]>) -> Self {
        let width = rows.iter().map(|row| row.as_ref().len()).max().unwrap_or(0);
        let mut cells = vec![[0; 4]; width * rows.len()];
        for (y, row) in rows.iter().enumerate() {
            for (x, &cell) in row.as_ref().iter().enumerate() {
                if let Some([r, g, b]) = color(cell) {
                    cells[y * width + x] = [r, g, b, 255];
                }
            }
        }
        Self {
            width,
            height: rows.len(),
            cells,
        }
    }
}

/// The terracotta of Claude Code's robot.
pub const CLAY: [u8; 3] = [217, 119, 87];

/// The colors of `sprites.txt` and of the robot.
#[must_use]
pub fn color(cell: u8) -> Option<[u8; 3]> {
    Some(match cell {
        b'k' => [43, 20, 18],
        // The robot: Claude Code's own flat terracotta, and its eyes.
        b'O' => CLAY,
        b'e' => [24, 18, 18],
        b'w' => [255, 255, 255],
        b'c' => [255, 241, 222],
        b'r' => [236, 72, 72],
        b'R' => [255, 158, 158],
        b'o' => [246, 150, 62],
        b'y' => [255, 212, 74],
        b'Y' => [236, 168, 40],
        b'g' => [126, 200, 86],
        b'G' => [70, 146, 62],
        b'b' => [72, 152, 236],
        b'B' => [174, 220, 252],
        b'p' => [250, 160, 190],
        b'P' => [150, 108, 220],
        b'm' => [236, 74, 140],
        b't' => [64, 196, 190],
        b'n' => [140, 84, 48],
        b'N' => [222, 166, 98],
        b's' => [204, 210, 222],
        b'S' => [98, 104, 122],
        _ => return None,
    })
}

fn sheet() -> &'static HashMap<&'static str, Sprite> {
    static SHEET: OnceLock<HashMap<&'static str, Sprite>> = OnceLock::new();
    SHEET.get_or_init(|| {
        let mut sheet = HashMap::new();
        for block in include_str!("sprites.txt").split('@').skip(1) {
            let mut lines = block.lines();
            let Some(name) = lines.next() else { continue };
            let rows: Vec<&str> = lines.filter(|line| !line.is_empty()).collect();
            sheet.insert(name, Sprite::from_rows(&rows, color));
        }
        sheet
    })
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

    /// The robot's: 16 columns over its body, from its fourth row down.
    fn rows(self) -> [&'static str; 6] {
        match self {
            Self::Calm => [
                "................",
                "...ee......ee...",
                "...ee......ee...",
                "...ee......ee...",
                "................",
                "................",
            ],
            Self::Happy => [
                "................",
                "...ee......ee...",
                "..eeee....eeee..",
                "..e..e....e..e..",
                ".......ee.......",
                "................",
            ],
            Self::Love => [
                "..r.r......r.r..",
                ".rrrrr....rrrrr.",
                ".rrrrr....rrrrr.",
                "..rrr......rrr..",
                "...r...ee...r...",
                "................",
            ],
            Self::Sad => [
                "................",
                "...ee......ee...",
                "...ee......ee...",
                "...ee..ee..ee...",
                "...b..e..e......",
                "...b............",
            ],
            Self::Sleep => [
                "................",
                "................",
                "................",
                "..eeee....eeee..",
                "................",
                ".......ee.......",
            ],
            Self::Wide => [
                "..wwww....wwww..",
                "..weew....weew..",
                "..weew....weew..",
                "..wwww....wwww..",
                ".......ee.......",
                ".......ee.......",
            ],
            Self::Cool => [
                "................",
                ".eeeeeeeeeeeeee.",
                ".ewweee..ewweee.",
                "..eeee....eeee..",
                "................",
                "......eeee......",
            ],
            Self::Angry => [
                "..e..........e..",
                "..eee......eee..",
                "...ee......ee...",
                "...ee......ee...",
                "................",
                "......eeee......",
            ],
            Self::Wink => [
                "................",
                "...ee...........",
                "...ee.....eeee..",
                "...ee...........",
                "......e..e......",
                ".......ee.......",
            ],
            Self::Dizzy => [
                "..e..e....e..e..",
                "...ee......ee...",
                "...ee......ee...",
                "..e..e....e..e..",
                "................",
                "......eeee......",
            ],
            Self::Star => [
                "...yy......yy...",
                ".yyyyyy..yyyyyy.",
                "..yyyy....yyyy..",
                "..y..y....y..y..",
                ".......ee.......",
                "................",
            ],
            Self::Focus => [
                "................",
                "................",
                "..eeee....eeee..",
                "...ee......ee...",
                "................",
                ".......ee.......",
            ],
            Self::Open => [
                "...ee......ee...",
                "...ee......ee...",
                "................",
                ".....eeeeee.....",
                ".....errrre.....",
                "......eeee......",
            ],
            Self::Chew => [
                "................",
                "...ee......ee...",
                "..eeee....eeee..",
                "................",
                "pp...eeeeee...pp",
                "................",
            ],
        }
    }
}

/// Everything that makes a character: its body without arms, and where its
/// parts go, in cells from the middle of its feet (up is negative).
#[derive(Clone, Debug, PartialEq)]
pub struct Skin {
    pub body: Sprite,
    /// The body mid-step, for one drawn in one piece.
    pub step: Option<Sprite>,
    /// A separate leg and where the four stand.
    pub leg: Option<Sprite>,
    pub legs: [f32; 4],
    /// How high the body's lower edge is over the floor.
    pub lift: f32,
    /// Drawn over the body, as large as it: calm, happy, love, sad, asleep.
    /// Empty for the robot, which has a face of its own for each feeling.
    pub faces: Vec<Sprite>,
    /// Where an arm begins, right of the middle; the left one mirrors it.
    pub shoulder: (f32, f32),
    /// The top of its head, for a hat.
    pub crown: f32,
    /// Outline, fill and light of its arms and hands.
    pub arm: [[u8; 3]; 3],
    /// How far a resting arm shows; none for a body with paws of its own.
    pub resting_arm: f32,
}

impl Skin {
    /// Claude Code's square robot: flat, without an outline, two dark eyes,
    /// two short arms and four legs.
    #[must_use]
    pub fn robot() -> Self {
        const ROW: &str = "OOOOOOOOOOOOOOOO";
        Self {
            body: Sprite::from_rows(&[ROW; 11], color),
            step: None,
            leg: Some(Sprite::from_rows(&["OO"; 4], color)),
            legs: [-7.0, -4.0, 4.0, 7.0],
            lift: 3.0,
            faces: Vec::new(),
            shoulder: (7.0, -7.5),
            crown: -14.0,
            // A darker edge, or an arm before the body would not show.
            arm: [[186, 92, 64], CLAY, CLAY],
            resting_arm: 4.0,
        }
    }

    /// The face to draw and how large it is against the body's first cell.
    pub(crate) fn face(&self, face: Face) -> (Sprite, usize) {
        if self.faces.len() == 5 {
            let index = match face {
                Face::Calm | Face::Wide | Face::Focus | Face::Angry => 0,
                Face::Happy | Face::Cool | Face::Wink | Face::Star | Face::Open | Face::Chew => 1,
                Face::Love => 2,
                Face::Sad | Face::Dizzy => 3,
                Face::Sleep => 4,
            };
            return (self.faces[index].clone(), 0);
        }
        (Sprite::from_rows(&face.rows(), color), 2)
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

    #[test]
    fn every_letter_of_the_sheet_has_a_color() {
        for line in include_str!("sprites.txt").lines() {
            if line.starts_with(['#', '@']) {
                continue;
            }
            for cell in line.bytes() {
                assert!(cell == b'.' || color(cell).is_some(), "{line}");
            }
        }
    }
}
