//! Average colors of the main screen, for the ambient light effect.

use windows::Win32::{
    Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush, GetDC, ReleaseDC,
        SelectObject, SetStretchBltMode, StretchBlt, BITMAPINFO, BITMAPINFOHEADER, COLORONCOLOR,
        DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ, SRCCOPY,
    },
    UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN},
};

use crate::rgb::{rgb, Color};
use crate::Result;

/// Points to sample. Averaging every pixel instead takes several times longer.
const WIDTH: usize = 128;
const HEIGHT: usize = 72;

/// Holds a tiny copy of the screen. Nothing is stored or sent anywhere.
pub struct Screen {
    memory: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    pixels: *const [u8; 4],
}

impl Screen {
    pub fn new() -> Result<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: WIDTH as i32,
                biHeight: HEIGHT as i32,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            let mut pixels = std::ptr::null_mut();
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut pixels, None, 0)?;
            let memory = CreateCompatibleDC(None);
            let previous = SelectObject(memory, bitmap.into());
            SetStretchBltMode(memory, COLORONCOLOR);
            Ok(Self {
                memory,
                bitmap,
                previous,
                pixels: pixels.cast(),
            })
        }
    }

    /// `None` while the screen cannot be read, such as on the lock screen.
    pub fn zones(&self) -> Option<[Color; 4]> {
        unsafe {
            let screen = GetDC(None);
            let copied = StretchBlt(
                self.memory,
                0,
                0,
                WIDTH as i32,
                HEIGHT as i32,
                Some(screen),
                0,
                0,
                GetSystemMetrics(SM_CXSCREEN),
                GetSystemMetrics(SM_CYSCREEN),
                SRCCOPY,
            );
            ReleaseDC(None, screen);
            if !copied.as_bool() {
                return None;
            }
            let _ = GdiFlush();
            // The bitmap is 32-bit, so it has exactly this many pixels, and lives as long as `self`.
            Some(average(std::slice::from_raw_parts(
                self.pixels,
                WIDTH * HEIGHT,
            )))
        }
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.memory, self.previous);
            let _ = DeleteDC(self.memory);
            let _ = DeleteObject(self.bitmap.into());
        }
    }
}

/// `pixels` are blue, green, red, unused.
fn average(pixels: &[[u8; 4]]) -> [Color; 4] {
    let mut sums = [[0u32; 3]; 4];
    for (i, pixel) in pixels.iter().enumerate() {
        for (sum, value) in sums[i % WIDTH * 4 / WIDTH].iter_mut().zip(pixel) {
            *sum += u32::from(*value);
        }
    }
    let count = (pixels.len() / 4) as u32;
    sums.map(|[b, g, r]| rgb((r / count) as u8, (g / count) as u8, (b / count) as u8))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn averages_each_quarter() {
        let row = (0..WIDTH).map(|x| [(x * 4 / WIDTH) as u8, 0, 100, 0]);
        let pixels: Vec<_> = row.cycle().take(WIDTH * HEIGHT).collect();
        assert_eq!(
            average(&pixels),
            [
                rgb(100, 0, 0),
                rgb(100, 0, 1),
                rgb(100, 0, 2),
                rgb(100, 0, 3)
            ]
        );
    }

    #[test]
    fn reading_the_screen_does_not_crash() {
        let screen = Screen::new().unwrap();
        let start = std::time::Instant::now();
        for _ in 0..10 {
            screen.zones();
        }
        println!("{:?} each, {:?}", start.elapsed() / 10, screen.zones());
    }
}
