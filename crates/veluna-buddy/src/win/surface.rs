//! A picture in memory that both Rust and Windows can draw on.

use windows::{
    Win32::{
        Foundation::E_FAIL,
        Graphics::Gdi::{
            BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection,
            DIB_RGB_COLORS, DeleteDC, DeleteObject, HBITMAP, HDC, HGDIOBJ, SelectObject,
        },
    },
    core::{Error, Result},
};

pub struct Surface {
    pub dc: HDC,
    bitmap: HBITMAP,
    before: HGDIOBJ,
    bits: *mut u8,
    pub width: i32,
    pub height: i32,
}

impl Surface {
    pub fn new(width: i32, height: i32) -> Result<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                // From the top down.
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        // SAFETY: The context and bitmap are released in `drop`; `bits` is
        // the bitmap's own memory and lives as long as it.
        unsafe {
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() {
                return Err(Error::from(E_FAIL));
            }
            let mut bits = std::ptr::null_mut();
            let bitmap = match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)
            {
                Ok(bitmap) if !bits.is_null() => bitmap,
                Ok(_) | Err(_) => {
                    let _ = DeleteDC(dc);
                    return Err(Error::from(E_FAIL));
                }
            };
            let before = SelectObject(dc, bitmap.into());
            Ok(Self {
                dc,
                bitmap,
                before,
                bits: bits.cast(),
                width,
                height,
            })
        }
    }

    /// Copies a whole premultiplied BGRA picture of the same size.
    pub fn fill(&mut self, pixels: &[u8]) {
        let size = self.width as usize * self.height as usize * 4;
        if pixels.len() == size {
            // SAFETY: The section is exactly `size` bytes and only used here.
            unsafe { std::ptr::copy_nonoverlapping(pixels.as_ptr(), self.bits, size) };
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: Our own objects, released once.
        unsafe {
            SelectObject(self.dc, self.before);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}
