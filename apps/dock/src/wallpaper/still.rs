//! A small still of the living wallpaper, for what has to know its colours
//! and cannot ask Windows: Win+Tab lays the windows out over it.
//!
//! The wallpaper's own process leaves it in a file whenever it stops because
//! the desktop is covered, so making it never costs a moving frame.

use std::path::PathBuf;

use anyhow::{Context, Result};
use veluna_shell::icons::IconImage;
use windows::Win32::Graphics::{
    Direct3D11::{
        D3D11_CPU_ACCESS_READ, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_TEXTURE2D_DESC,
        D3D11_USAGE_STAGING, ID3D11Texture2D,
    },
    Dxgi::IDXGISwapChain1,
};

use super::Painter;

const MARK: &[u8; 4] = b"VLF1";
/// The still's width, or a little more: it is shown soft.
const WIDTH: usize = 640;

fn path() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(r"Veluna\jonli-fon.bin"))
}

/// Each pixel the mean of the `step` by `step` it covers.
fn smaller(row: impl Fn(usize) -> Vec<u8>, width: usize, height: usize, step: usize) -> IconImage {
    let (w, h) = (width / step, height / step);
    let share = (step * step) as u32;
    let mut bgra = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        let mut sums = vec![[0u32; 3]; w];
        for line in 0..step {
            for (pixels, sum) in row(y * step + line).chunks_exact(step * 4).zip(&mut sums) {
                for pixel in pixels.as_chunks::<4>().0 {
                    for (sum, &channel) in sum.iter_mut().zip(pixel) {
                        *sum += u32::from(channel);
                    }
                }
            }
        }
        for [b, g, r] in sums {
            bgra.extend([(b / share) as u8, (g / share) as u8, (r / share) as u8, 255]);
        }
    }
    IconImage {
        width: w as u32,
        height: h as u32,
        bgra,
    }
}

fn write(image: &IconImage) -> Vec<u8> {
    let mut file = Vec::with_capacity(12 + image.bgra.len());
    file.extend(MARK);
    file.extend(image.width.to_le_bytes());
    file.extend(image.height.to_le_bytes());
    file.extend(&image.bgra);
    file
}

/// `None` for anything but a whole still.
fn parse(file: &[u8]) -> Option<IconImage> {
    let (head, bgra) = file.split_at_checked(12)?;
    let number = |at: usize| Some(u32::from_le_bytes(head.get(at..at + 4)?.try_into().ok()?));
    let (width, height) = (number(4)?, number(8)?);
    let sound = &head[..4] == MARK
        && (1..=4096).contains(&width)
        && (1..=4096).contains(&height)
        && bgra.len() == width as usize * height as usize * 4;
    sound.then(|| IconImage {
        width,
        height,
        bgra: bgra.to_vec(),
    })
}

/// The last still the wallpaper left.
pub fn read() -> Option<IconImage> {
    parse(&std::fs::read(path()?).ok()?)
}

impl Painter {
    /// The frame just drawn and not yet shown, made small; waits for the card.
    pub(super) fn still(&self) -> Result<IconImage> {
        let (width, height) = (self.size.0 as usize, self.size.1 as usize);
        let swap: &IDXGISwapChain1 = &self.swap;
        // SAFETY: A readable copy of this device, mapped once at its own pitch
        // and read before it is unmapped.
        unsafe {
            let buffer: ID3D11Texture2D = swap.GetBuffer(0)?;
            let mut about = D3D11_TEXTURE2D_DESC::default();
            buffer.GetDesc(&mut about);
            about.Usage = D3D11_USAGE_STAGING;
            about.BindFlags = 0;
            about.MiscFlags = 0;
            about.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            let mut copy = None;
            self.device
                .CreateTexture2D(&about, None, Some(&mut copy))?;
            let copy = copy.context("no copy")?;
            self.context.CopyResource(&copy, &buffer);
            let mut map = D3D11_MAPPED_SUBRESOURCE::default();
            self.context
                .Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
            let row = |y: usize| {
                std::slice::from_raw_parts(
                    map.pData.cast::<u8>().add(y * map.RowPitch as usize),
                    width * 4,
                )
                .to_vec()
            };
            let image = smaller(row, width, height, (width / WIDTH).max(1));
            self.context.Unmap(&copy, 0);
            Ok(image)
        }
    }

    /// Leaves the still for the dock. Written beside and moved over, so that
    /// it is never read half done.
    pub(super) fn leave_still(&self) -> Result<()> {
        let path = path().context("no folder")?;
        let fresh = path.with_extension("yangi");
        std::fs::write(&fresh, write(&self.still()?))?;
        std::fs::rename(&fresh, &path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_still_survives_its_file_and_a_broken_one_is_no_picture() {
        let row = |y: usize| -> Vec<u8> {
            (0..8u8)
                .flat_map(|x| [x * 10, y as u8 * 20, 7, 0])
                .collect()
        };
        let image = smaller(row, 8, 4, 2);
        assert_eq!((image.width, image.height), (4, 2));
        // The mean of columns 0 and 1, rows 0 and 1.
        assert_eq!(&image.bgra[..4], &[5, 10, 7, 255]);
        let file = write(&image);
        let back = parse(&file).map(|image| (image.width, image.height, image.bgra));
        assert_eq!(back, Some((4, 2, image.bgra)));
        assert!(parse(&file[..file.len() - 1]).is_none());
        assert!(parse(b"VLF1").is_none());
        assert!(parse(&[0; 64]).is_none());
    }
}
