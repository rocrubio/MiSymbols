//! What the glass shows: a picture of the screen behind the panel, taken just
//! before it opens, kept in memory only and freed when it closes.

use windows::Win32::Graphics::Gdi::*;

/// Opaque BGRA pixels, top row first.
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// Copies a part of the screen, in physical pixels. Called before the panel is
/// shown, so that it is never part of its own backdrop.
pub fn capture(left: i32, top: i32, width: u32, height: u32) -> Option<Image> {
    let (w, h) = (i32::try_from(width).ok()?, i32::try_from(height).ok()?);
    unsafe {
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let section = CreateDIBSection(Some(screen), &info, DIB_RGB_COLORS, &mut bits, None, 0);
        let image = section.ok().and_then(|bitmap| {
            let old = SelectObject(memory, bitmap.into());
            let copied = BitBlt(
                memory,
                0,
                0,
                w,
                h,
                Some(screen),
                left,
                top,
                SRCCOPY | CAPTUREBLT,
            )
            .is_ok();
            let _ = GdiFlush();
            let image = (copied && !bits.is_null()).then(|| {
                let size = width as usize * height as usize * 4;
                let pixels = std::slice::from_raw_parts(bits.cast::<u8>(), size).to_vec();
                Image {
                    width,
                    height,
                    pixels,
                }
            });
            SelectObject(memory, old);
            let _ = DeleteObject(bitmap.into());
            image
        });
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        image
    }
}

/// One box blur along the rows. The first and last pixels repeat beyond the ends.
fn blur_rows(source: &[u8], target: &mut [u8], width: usize, r: usize) {
    let window = (2 * r + 1) as u32;
    let rows = source.chunks_exact(width * 4);
    for (from, to) in rows.zip(target.chunks_exact_mut(width * 4)) {
        let at = |i: usize, c: usize| u32::from(from[i.min(width - 1) * 4 + c]);
        let mut sum: [u32; 3] =
            std::array::from_fn(|c| at(0, c) * r as u32 + (0..=r).map(|i| at(i, c)).sum::<u32>());
        for i in 0..width {
            for (c, total) in sum.iter_mut().enumerate() {
                to[i * 4 + c] = ((*total + window / 2) / window) as u8;
                *total = *total + at(i + r + 1, c) - at(i.saturating_sub(r), c);
            }
            to[i * 4 + 3] = 255;
        }
    }
}

/// The same down the columns, a whole row of running sums at a time, which
/// reads memory in order.
fn blur_columns(source: &[u8], target: &mut [u8], width: usize, height: usize, r: usize) {
    let window = (2 * r + 1) as u32;
    let stride = width * 4;
    let row = |y: usize| &source[y.min(height - 1) * stride..][..stride];
    let mut sums: Vec<u32> = row(0).iter().map(|&v| u32::from(v) * r as u32).collect();
    for y in 0..=r {
        for (sum, &v) in sums.iter_mut().zip(row(y)) {
            *sum += u32::from(v);
        }
    }
    // Division by multiplying, with enough bits to be exact here.
    let inverse = (1 << 24) / window + 1;
    for y in 0..height {
        let out = &mut target[y * stride..][..stride];
        let (enters, leaves) = (row(y + r + 1), row(y.saturating_sub(r)));
        for (((sum, to), &a), &b) in sums.iter_mut().zip(out).zip(enters).zip(leaves) {
            *to = ((u64::from(*sum + window / 2) * u64::from(inverse)) >> 24) as u8;
            *sum = *sum + u32::from(a) - u32::from(b);
        }
    }
}

/// `passes` box blurs each way; three are close to a Gaussian.
pub fn blur(image: &Image, radius: usize, passes: usize) -> Image {
    let (w, h) = (image.width as usize, image.height as usize);
    let mut pixels = image.pixels.clone();
    let mut other = pixels.clone();
    for _ in 0..passes {
        blur_rows(&pixels, &mut other, w, radius);
        blur_columns(&other, &mut pixels, w, h, radius);
    }
    Image {
        width: image.width,
        height: image.height,
        pixels,
    }
}

/// The two pictures of the screen that the glass samples.
pub struct Backdrop {
    /// Lightly blurred, for the refracting rim.
    pub soft: Image,
    /// Deeply blurred and small, for the body.
    pub deep: Image,
}

pub fn prepare(image: &Image, scale: f32) -> Backdrop {
    let soft = blur(image, scale.round().max(1.0) as usize, 1);
    let small = shrink(image, 4);
    // Strong: nothing behind may compete with what is on the glass.
    let deep = blur(&small, (scale * 4.0).round().max(1.0) as usize, 3);
    Backdrop { soft, deep }
}

/// The average of every `factor` by `factor` block.
pub fn shrink(image: &Image, factor: u32) -> Image {
    let width = image.width.div_ceil(factor).max(1);
    let height = image.height.div_ceil(factor).max(1);
    let mut pixels = vec![255u8; (width * height * 4) as usize];
    for y in 0..height {
        for x in 0..width {
            let mut sum = [0u32; 3];
            let mut n = 0;
            for sy in y * factor..((y + 1) * factor).min(image.height) {
                for sx in x * factor..((x + 1) * factor).min(image.width) {
                    let i = ((sy * image.width + sx) * 4) as usize;
                    for (c, total) in sum.iter_mut().enumerate() {
                        *total += u32::from(image.pixels[i + c]);
                    }
                    n += 1;
                }
            }
            let o = ((y * width + x) * 4) as usize;
            for c in 0..3 {
                pixels[o + c] = (sum[c] / n.max(1)) as u8;
            }
        }
    }
    Image {
        width,
        height,
        pixels,
    }
}

/// A colourful picture standing in for a screen, for `--render`.
pub fn sample(width: u32, height: u32, scale: f32) -> Image {
    const BLOBS: [([f32; 3], f32, f32); 6] = [
        ([255.0, 94.0, 91.0], 0.05, 0.10),
        ([255.0, 196.0, 61.0], 0.95, 0.05),
        ([0.0, 194.0, 168.0], 0.15, 0.80),
        ([142.0, 91.0, 255.0], 0.92, 0.62),
        ([47.0, 140.0, 255.0], 0.55, 1.00),
        ([255.0, 255.0, 255.0], 0.50, 0.38),
    ];
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for py in 0..height {
        for px in 0..width {
            let (x, y) = (px as f32 / width as f32, py as f32 / height as f32);
            let mut rgb = [110.0f32, 126.0, 158.0];
            for (colour, bx, by) in BLOBS {
                let d = ((x - bx) * (x - bx) + (y - by) * (y - by)).sqrt();
                let a = (1.0 - d / 0.55).clamp(0.0, 1.0);
                for c in 0..3 {
                    rgb[c] += (colour[c] - rgb[c]) * a;
                }
            }
            // Lines of "text" and a window edge, to show what the glass does to
            // detail.
            let (lx, ly) = (px as f32 / scale, py as f32 / scale);
            let line = (ly / 22.0).floor();
            let length = 150.0 + 140.0 * ((line * 2.3).sin() * 0.5 + 0.5);
            let dx = (36.0 - lx).max(lx - length).max(0.0);
            let dy = (ly - line * 22.0 - 11.0).abs();
            let ink = (3.5 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0);
            rgb = rgb.map(|c| c * (1.0 - 0.42 * ink));
            if (lx - 22.0).abs() < 4.0 {
                rgb = [245.0, 245.0, 248.0];
            }
            pixels.extend([rgb[2] as u8, rgb[1] as u8, rgb[0] as u8, 255]);
        }
    }
    Image {
        width,
        height,
        pixels,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(width: u32, height: u32, f: impl Fn(u32, u32) -> u8) -> Image {
        let pixels = (0..height)
            .flat_map(|y| (0..width).map(move |x| (x, y)))
            .flat_map(|(x, y)| [f(x, y), f(x, y), f(x, y), 255])
            .collect();
        Image {
            width,
            height,
            pixels,
        }
    }

    #[test]
    fn blurring_keeps_flat_colour_and_spreads_a_dot() {
        let flat = blur(&image(9, 7, |_, _| 200), 3, 3);
        assert!(flat.pixels.chunks(4).all(|p| p == [200, 200, 200, 255]));
        let dot = image(11, 11, |x, y| if (x, y) == (5, 5) { 255 } else { 0 });
        let dot = blur(&dot, 1, 3);
        let at = |x: usize, y: usize| dot.pixels[(y * 11 + x) * 4];
        assert!(at(5, 5) > at(7, 5) && at(7, 5) > 0);
        assert_eq!(at(0, 0), 0);
    }

    #[test]
    fn shrinking_averages_blocks() {
        let small = shrink(&image(5, 4, |x, _| if x % 2 == 0 { 100 } else { 0 }), 2);
        assert_eq!((small.width, small.height), (3, 2));
        assert_eq!(small.pixels[0], 50);
        assert_eq!(small.pixels[8], 100);
    }
}
