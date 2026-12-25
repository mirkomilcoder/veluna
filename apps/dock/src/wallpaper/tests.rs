use super::*;

#[test]
fn the_first_frame_is_the_still_picture_and_the_silk_stays_near_it() {
    for ribbon in &RIBBONS {
        for side in 0..2 {
            assert_eq!(ribbon.edges[0].len(), ribbon.edges[1].len());
            let still = points(ribbon, side, 0.0, (0.0, 0.0));
            assert_eq!(&still[1..still.len() - 1], ribbon.edges[side]);
            assert!(still.len() <= 16);
            for second in 0..600 {
                let now = points(ribbon, side, second as f32, (1.0, -1.0));
                for (a, b) in still.iter().zip(&now) {
                    assert!((a.0 - b.0).hypot(a.1 - b.1) < 0.20);
                }
            }
        }
    }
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

/// Draws frames without showing a window and saves them.
/// `VELUNA_SHOTS=<folder> cargo test -p veluna wallpaper::tests::frames -- --ignored`
#[test]
#[ignore = "Uses the graphics card and saves pictures"]
fn frames() -> Result<()> {
    let folder = std::path::PathBuf::from(std::env::var_os("VELUNA_SHOTS").context("no folder")?);
    let size = (1920, 1080);
    let window = {
        // SAFETY: A hidden window of this test.
        unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!(""),
                WS_POPUP,
                0,
                0,
                1920,
                1080,
                None,
                None,
                None,
                None,
            )?
        }
    };
    let painter = Painter::new(window, size, SAMPLES)?;
    for (index, time) in [0.0f32, 3.0, 6.0, 9.0].into_iter().enumerate() {
        let buffer = painter.draw(time, (0.0, 0.0))?;
        // SAFETY: A readable copy, mapped once at its own pitch.
        let rgb = unsafe {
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
            let mut rgb = Vec::with_capacity(1920 * 1080 * 3);
            for y in 0..1080 {
                let row = std::slice::from_raw_parts(
                    map.pData.cast::<u8>().add(y * map.RowPitch as usize),
                    1920 * 4,
                );
                for pixel in row.as_chunks::<4>().0 {
                    rgb.extend([pixel[2], pixel[1], pixel[0]]);
                }
            }
            painter.context.Unmap(&copy, 0);
            rgb
        };
        let file = std::fs::File::create(folder.join(format!("jonli{index}.png")))?;
        let mut encoder = png::Encoder::new(file, 1920, 1080);
        encoder.set_color(png::ColorType::Rgb);
        encoder.write_header()?.write_image_data(&rgb)?;
    }
    let start = Instant::now();
    for frame in 0..120 {
        painter.draw(frame as f32 / 30.0, (0.0, 0.0))?;
    }
    // SAFETY: As above.
    unsafe { painter.context.Flush() };
    println!("120 frames sent in {:?}", start.elapsed());
    Ok(())
}

/// How long the graphics card works on a frame.
#[test]
#[ignore = "Uses the graphics card"]
fn cost() -> Result<()> {
    // SAFETY: A hidden window of this test.
    let window = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("STATIC"),
            w!(""),
            WS_POPUP,
            0,
            0,
            1920,
            1080,
            None,
            None,
            None,
            None,
        )?
    };
    for samples in [4, 2, 1, 4, 2, 1] {
        // A window has one swap chain at a time: the last painter is gone.
        let painter = Painter::new(window, (1920, 1080), samples)?;
        // SAFETY: A readable copy; mapping it waits until all is drawn.
        let wait = |buffer: &ID3D11Texture2D| -> Result<()> {
            unsafe {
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
                painter.context.CopyResource(&copy, buffer);
                let mut map = D3D11_MAPPED_SUBRESOURCE::default();
                painter
                    .context
                    .Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
                painter.context.Unmap(&copy, 0);
            }
            Ok(())
        };
        for frame in 0..60 {
            wait(&painter.draw(frame as f32 / 30.0, (0.0, 0.0))?)?;
        }
        let start = Instant::now();
        for frame in 0..240 {
            let buffer = painter.draw(frame as f32 / 30.0, (0.0, 0.0))?;
            if frame % 8 == 7 {
                wait(&buffer)?;
            }
        }
        println!(
            "{samples} samples: {:.2} ms a frame",
            start.elapsed().as_secs_f32() * 1000.0 / 240.0
        );
        drop(painter);
    }
    Ok(())
}
