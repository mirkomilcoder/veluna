//! Draws a contact sheet of animations, to look at them: one row a clip.
//! `cargo run -p veluna-buddy --example sheet -- out.pam 3 wave-happy eat-plov`
use std::io::Write;
use veluna_buddy::{
    art::Skin,
    clips::{find, library},
    pose::{ABOVE, HALF_WIDTH, canvas_size, draw},
    raster::Canvas,
};

fn main() -> std::io::Result<()> {
    let mut args = std::env::args().skip(1);
    let out = args.next().unwrap_or_else(|| "sheet.pam".into());
    let cell: f32 = args
        .next()
        .and_then(|text| text.parse().ok())
        .unwrap_or(3.0);
    let names: Vec<String> = args.collect();
    let clips: Vec<usize> = if names.is_empty() {
        (0..library().len()).step_by(29).collect()
    } else {
        names.iter().filter_map(|name| find(name)).collect()
    };
    let columns = if cell > 5.0 { 4usize } else { 8 };
    let (w, h) = canvas_size(cell);
    let mut sheet = vec![0u8; w * columns * h * clips.len() * 4];
    let skin = Skin::robot();
    for (row, &clip) in clips.iter().enumerate() {
        let clip = &library()[clip];
        for column in 0..columns {
            let mut canvas = Canvas::new(w, h);
            let t = clip.seconds * (column as f32 + 0.5) / columns as f32;
            let pose = clip.pose(t, skin.resting_arm);
            draw(
                &mut canvas,
                &skin,
                &pose,
                cell,
                HALF_WIDTH * cell,
                ABOVE * cell,
            );
            for y in 0..h {
                for x in 0..w {
                    let from = (y * w + x) * 4;
                    let to = ((row * h + y) * w * columns + column * w + x) * 4;
                    let p = &canvas.pixels[from..from + 4];
                    let under = f32::from(255 - p[3]) / 255.0;
                    let ground = if (row + column) % 2 == 0 {
                        [214.0, 226.0, 240.0]
                    } else {
                        [198.0, 214.0, 232.0]
                    };
                    for n in 0..3 {
                        sheet[to + n] = (f32::from(p[2 - n]) + ground[n] * under) as u8;
                    }
                    sheet[to + 3] = 255;
                }
            }
        }
    }
    let mut file = std::fs::File::create(out)?;
    write!(
        file,
        "P7\nWIDTH {}\nHEIGHT {}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n",
        w * columns,
        h * clips.len()
    )?;
    file.write_all(&sheet)
}
