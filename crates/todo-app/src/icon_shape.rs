//! The shape of the app icon: a rounded square in the app's gradient, teal
//! into sky blue (as `--grad` in theme.rs), with a white check mark.
//!
//! This file is also compiled into `build.rs`, so it must not depend on the
//! rest of the crate.

/// RGBA rows, top to bottom, of the icon at `size` x `size` pixels.
pub fn icon_rgba(size: u32) -> (Vec<u8>, u32, u32) {
    let mut buf = Vec::with_capacity((size * size * 4) as usize);
    // 4x4 supersampling keeps the edges smooth at small sizes.
    let samples: [(u32, u32); 4] = [(2, 2), (6, 2), (2, 6), (6, 6)];
    for y in 0..size {
        for x in 0..size {
            let (mut r, mut g, mut b, mut hits) = (0u32, 0u32, 0u32, 0u32);
            for (dx, dy) in samples {
                let p = (
                    (x * 8 + dx) as f32 / (size * 8) as f32,
                    (y * 8 + dy) as f32 / (size * 8) as f32,
                );
                if !inside(p) {
                    continue;
                }
                if on_check(p) {
                    r += 255;
                    g += 255;
                    b += 255;
                } else {
                    // From the top-left corner to the bottom-right one.
                    let t = ((p.0 + p.1) / 2.0).clamp(0.0, 1.0);
                    r += (15.0 + 13.0 * t) as u32;
                    g += (158.0 - 15.0 * t) as u32;
                    b += (143.0 + 65.0 * t) as u32;
                }
                hits += 1;
            }
            let px = |sum: u32| sum.checked_div(hits).map_or(0, |value| value as u8);
            buf.extend_from_slice(&[px(r), px(g), px(b), (hits * 255 / 4) as u8]);
        }
    }
    (buf, size, size)
}

const RADIUS: f32 = 0.22;

/// Inside the rounded square?
fn inside(p: (f32, f32)) -> bool {
    let qx = (p.0 - 0.5).abs() - (0.5 - RADIUS);
    let qy = (p.1 - 0.5).abs() - (0.5 - RADIUS);
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    let inside = qx.max(qy).min(0.0);
    outside + inside - RADIUS <= 0.0
}

fn segment_distance(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let ab = (b.0 - a.0, b.1 - a.1);
    let ap = (p.0 - a.0, p.1 - a.1);
    let t = ((ap.0 * ab.0 + ap.1 * ab.1) / (ab.0 * ab.0 + ab.1 * ab.1)).clamp(0.0, 1.0);
    let q = (a.0 + t * ab.0, a.1 + t * ab.1);
    ((p.0 - q.0).powi(2) + (p.1 - q.1).powi(2)).sqrt()
}

/// On the thick check mark?
fn on_check(p: (f32, f32)) -> bool {
    let d1 = segment_distance(p, (0.25, 0.53), (0.44, 0.72));
    let d2 = segment_distance(p, (0.44, 0.72), (0.77, 0.32));
    d1.min(d2) <= 0.075
}

/// A Windows `.ico` file holding the icon at the given sizes.
/// Only `build.rs` and the tests call it, hence the allowance.
#[allow(dead_code)]
pub fn icon_file(sizes: &[u32]) -> Vec<u8> {
    // ICONDIR: reserved, type 1 (icon), number of images.
    let mut out = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut images = Vec::new();
    let mut offset = 6 + 16 * sizes.len() as u32;
    for &size in sizes {
        let (rgba, w, h) = icon_rgba(size);
        // Each mask row is padded to a 32-bit boundary.
        let mask_row = w.div_ceil(32) * 4;
        let mut image = Vec::with_capacity((40 + w * h * 4 + mask_row * h) as usize);
        image.extend_from_slice(&40u32.to_le_bytes());
        image.extend_from_slice(&w.to_le_bytes());
        // The height is doubled: colour data followed by the transparency mask.
        image.extend_from_slice(&(h * 2).to_le_bytes());
        image.extend_from_slice(&1u16.to_le_bytes());
        image.extend_from_slice(&32u16.to_le_bytes());
        // biCompression, biSizeImage, resolution and colour counts: all zero.
        image.extend_from_slice(&[0; 24]);
        // Bottom-up rows, blue first.
        for y in (0..h).rev() {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                image.extend_from_slice(&[rgba[i + 2], rgba[i + 1], rgba[i], rgba[i + 3]]);
            }
        }
        for y in (0..h).rev() {
            let mut row = vec![0u8; mask_row as usize];
            for x in 0..w {
                // Fully transparent pixels are masked out.
                if rgba[((y * w + x) * 4 + 3) as usize] == 0 {
                    row[(x / 8) as usize] |= 0x80 >> (x % 8);
                }
            }
            image.extend_from_slice(&row);
        }
        out.extend_from_slice(&[w as u8, h as u8, 0, 0, 1, 0, 32, 0]);
        out.extend_from_slice(&(image.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += image.len() as u32;
        images.push(image);
    }
    for image in images {
        out.extend_from_slice(&image);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_has_transparent_corners_and_a_check() {
        let (buf, w, h) = icon_rgba(32);
        assert_eq!((w, h), (32, 32));
        assert_eq!(buf.len(), 32 * 32 * 4);
        let px = |x: usize, y: usize| &buf[(y * 32 + x) * 4..(y * 32 + x) * 4 + 4];
        assert_eq!(px(0, 0)[3], 0, "corner is transparent");
        assert_eq!(px(16, 16)[3], 255, "centre is opaque");
        assert_eq!(px(14, 23)[0], 255, "the corner of the check mark is white");
        let (top_left, bottom_right) = (px(6, 6), px(27, 27));
        assert!(
            top_left[0] < 40 && top_left[1] > 140,
            "teal at the top left"
        );
        assert!(
            bottom_right[2] > 190 && bottom_right[2] > bottom_right[1],
            "sky blue at the bottom right"
        );
    }

    #[test]
    fn ico_file_layout() {
        // ICONDIR (6 bytes) + one 16-byte entry per image, then the image data.
        let file = icon_file(&[16, 32]);
        assert_eq!(&file[..6], &[0, 0, 1, 0, 2, 0], "header: icon, two images");
        assert_eq!(&file[6..8], &[16, 16], "first image is 16x16");
        assert_eq!(
            &file[8..14],
            &[0, 0, 1, 0, 32, 0],
            "no palette, one plane, 32 bits per pixel"
        );
        assert_eq!(file[22], 32, "second entry is 32x32");
        let first_len = u32::from_le_bytes(file[14..18].try_into().unwrap()) as usize;
        assert_eq!(
            &file[38..42],
            &40u32.to_le_bytes(),
            "image data starts with a BITMAPINFOHEADER of 40 bytes"
        );
        // The height is doubled: colour rows followed by the transparency mask.
        assert_eq!(&file[42..46], &16u32.to_le_bytes(), "width 16");
        assert_eq!(&file[46..50], &32u32.to_le_bytes(), "height 16 * 2");
        assert_eq!(
            first_len,
            40 + 16 * 16 * 4 + 4 * 16,
            "header, pixels, 4-byte mask rows"
        );
        assert_eq!(file.len(), 6 + 32 + first_len + 40 + 32 * 32 * 4 + 4 * 32);
    }
}
