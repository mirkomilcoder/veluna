use super::*;

#[test]
fn the_silk_gets_coarser_only_when_the_card_is_too_busy_and_finer_only_after_a_while() {
    const FRAME: f32 = 1.0 / 60.0;
    let mut weaver = Weaver::new(false);
    for _ in 0..5_000 {
        assert_eq!(weaver.heard(FRAME * 0.3, FRAME), None);
    }
    let changed = (0..200)
        .filter_map(|_| weaver.heard(FRAME * 0.9, FRAME))
        .next();
    assert_eq!(changed, Some(FINENESS[1]));
    // At ease again: not at once, but in the end.
    let mut waited = 0;
    while weaver.heard(FRAME * 0.1, FRAME).is_none() {
        waited += 1;
        assert!(waited < 10_000);
    }
    assert!(waited > 1_000);
    assert_eq!(weaver.fineness(), FINENESS[0]);
    // However slow the card, there is a coarsest and it stays there.
    for _ in 0..5_000 {
        weaver.heard(FRAME * 3.0, FRAME);
    }
    assert_eq!(weaver.fineness(), FINENESS[3]);
    assert!(Weaver::new(true).fineness() < 0.6);
}

#[test]
fn only_a_window_over_the_whole_desktop_covers_it() {
    let work = RECT {
        left: 0,
        top: 35,
        right: 1920,
        bottom: 1080,
    };
    assert!(
        share(
            RECT {
                left: 0,
                top: 35,
                right: 1920,
                bottom: 1080
            },
            work
        ) >= COVERED
    );
    assert!(
        share(
            RECT {
                left: 0,
                top: 35,
                right: 1920,
                bottom: 985
            },
            work
        ) < COVERED
    );
    assert!(
        share(
            RECT {
                left: 0,
                top: 35,
                right: 960,
                bottom: 1080
            },
            work
        ) < COVERED
    );
    assert!(
        share(
            RECT {
                left: 3000,
                top: 0,
                right: 4000,
                bottom: 900
            },
            work
        ) == 0.0
    );
}

/// A window nobody sees, to draw into.
fn hidden(size: (u32, u32)) -> Result<HWND> {
    // SAFETY: A plain window of this test, never shown.
    Ok(unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("STATIC"),
            w!(""),
            WS_POPUP,
            0,
            0,
            size.0 as i32,
            size.1 as i32,
            None,
            None,
            None,
            None,
        )?
    })
}

/// The frame just drawn, in rows of red, green and blue; waits for the card.
fn taken(painter: &Painter) -> Result<Vec<u8>> {
    let (width, height) = (painter.size.0 as usize, painter.size.1 as usize);
    // SAFETY: A readable copy, mapped once at its own pitch.
    unsafe {
        let buffer: ID3D11Texture2D = painter.swap.GetBuffer(0)?;
        let mut description = D3D11_TEXTURE2D_DESC::default();
        buffer.GetDesc(&mut description);
        description.Usage = D3D11_USAGE_STAGING;
        description.BindFlags = 0;
        description.MiscFlags = 0;
        description.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
        let mut copy = None;
        painter
            .device
            .CreateTexture2D(&description, None, Some(&mut copy))?;
        let copy = copy.context("no copy")?;
        painter.context.CopyResource(&copy, &buffer);
        let mut map = D3D11_MAPPED_SUBRESOURCE::default();
        painter
            .context
            .Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
        let mut rgb = Vec::with_capacity(width * height * 3);
        for y in 0..height {
            let row = std::slice::from_raw_parts(
                map.pData.cast::<u8>().add(y * map.RowPitch as usize),
                width * 4,
            );
            for pixel in row.as_chunks::<4>().0 {
                rgb.extend([pixel[2], pixel[1], pixel[0]]);
            }
        }
        painter.context.Unmap(&copy, 0);
        Ok(rgb)
    }
}

/// The shader compiles and the V stands before the silk, whichever card or
/// none this machine has.
#[test]
fn a_frame_shows_silk_and_the_mark() -> Result<()> {
    let size = (640, 360);
    let mut painter = Painter::new(hidden(size)?, size, 0.75)?;
    let colors = Palette::of(veluna_config::WallpaperWorld::Day, 20.5);
    let look = |painter: &Painter, scene: &Scene| -> Result<Vec<u8>> {
        painter.draw(scene, &Panes::default(), [0.5; 2])?;
        taken(painter)
    };
    let with = look(&painter, &Scene::settled(colors, 10.0))?;
    let without = look(&painter, &Scene::bare(colors, 10.0))?;
    let (least, most) = (with.iter().min(), with.iter().max());
    assert!(least.is_some_and(|v| *v < 30) && most.is_some_and(|v| *v > 200));
    let middle = |rgb: &[u8], x: usize, y: usize| {
        let at = (y * size.0 as usize + x) * 3;
        rgb[at..at + 3].iter().map(|v| u32::from(*v)).sum::<u32>()
    };
    // The front half of the V is pearl; without it the dark silk is there.
    assert!(middle(&with, 280, 185) > middle(&without, 280, 185) + 60);
    // The still is that picture, only smaller.
    painter.draw(&Scene::settled(colors, 10.0), &Panes::default(), [0.5; 2])?;
    let still = painter.still()?;
    assert_eq!((still.width, still.height), size);
    let brightness = |sum: u64, count: usize| sum / count as u64;
    let whole = brightness(with.iter().map(|v| u64::from(*v)).sum(), with.len());
    let small = still
        .bgra
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|pixel| &pixel[..3])
        .map(|v| u64::from(*v))
        .sum();
    let small = brightness(small, still.bgra.len() / 4 * 3);
    assert!(whole.abs_diff(small) <= 2, "{whole} {small}");
    // Coarser silk is the same picture.
    painter.weave(FINENESS[3])?;
    let coarse = look(&painter, &Scene::settled(colors, 10.0))?;
    let apart: u64 = with
        .iter()
        .zip(&coarse)
        .map(|(a, b)| u64::from(a.abs_diff(*b)))
        .sum();
    assert!(
        apart / (with.len() as u64) < 6,
        "{}",
        apart / with.len() as u64
    );
    Ok(())
}

/// Draws frames without showing a window and saves them.
/// `VELUNA_SHOTS=<folder> cargo test -p veluna wallpaper_tour -- --ignored`
#[test]
#[ignore = "Uses the graphics card and saves pictures"]
fn wallpaper_tour() -> Result<()> {
    use veluna_config::WallpaperWorld as World;
    let folder = std::path::PathBuf::from(std::env::var_os("VELUNA_SHOTS").context("no folder")?);
    let size = (1920, 1080);
    let painter = Painter::new(hidden(size)?, size, 1.0)?;
    for (name, world, hour, time) in [
        ("tong", World::Day, 6.5, 30.0),
        ("kun", World::Day, 12.0, 50.0),
        ("kech", World::Day, 20.5, 10.0),
        ("okean", World::Ocean, 20.0, 20.0),
        ("zumrad", World::Emerald, 20.0, 40.0),
        ("binafsha", World::Violet, 20.0, 70.0),
        ("kumush", World::Silver, 20.0, 60.0),
    ] {
        painter.draw(&Scene::settled(Palette::of(world, hour), time), &Panes::default(), [0.5; 2])?;
        let file = std::fs::File::create(folder.join(format!("fon-{name}.png")))?;
        let mut encoder = png::Encoder::new(file, size.0, size.1);
        encoder.set_color(png::ColorType::Rgb);
        encoder
            .write_header()?
            .write_image_data(&taken(&painter)?)?;
    }
    Ok(())
}

/// How long the graphics card works on a frame.
#[test]
#[ignore = "Uses the graphics card"]
fn cost() -> Result<()> {
    let window = hidden((1920, 1080))?;
    let scene = Scene::settled(Palette::of(veluna_config::WallpaperWorld::Day, 20.5), 10.0);
    for fineness in FINENESS {
        // A window has one swap chain at a time: the last painter is gone.
        let painter = Painter::new(window, (1920, 1080), fineness)?;
        for _ in 0..10 {
            painter.draw(&scene, &Panes::default(), [0.5; 2])?;
        }
        taken(&painter)?;
        let start = Instant::now();
        for _ in 0..60 {
            painter.draw(&scene, &Panes::default(), [0.5; 2])?;
        }
        taken(&painter)?;
        println!(
            "{fineness}: {:.2} ms a frame",
            start.elapsed().as_secs_f32() * 1000.0 / 60.0
        );
    }
    Ok(())
}
