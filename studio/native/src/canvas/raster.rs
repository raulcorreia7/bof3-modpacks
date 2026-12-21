//! Rune's browser CPU painter has a direct 1:1 path. Prepare the two display
//! surfaces once, so moving a wipe only changes the clip, never the source art.
use rune::Pixels;
use std::cell::RefCell;

const MAX_PIXELS: u64 = 4 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq)]
struct Key {
    signature: (u64, u64),
    size: [u32; 2],
    dpi: f32,
}

struct Display {
    key: Key,
    pixels: Option<Pixels>,
}

thread_local! {
    static PAIR: RefCell<[Option<Display>; 2]> = const { RefCell::new([None, None]) };
}

fn fits([width, height]: [u32; 2]) -> bool {
    width.min(height) > 0
        && width.max(height) <= 8192
        && u64::from(width) * u64::from(height) <= MAX_PIXELS
}

/// Two slots are shared across tools so hidden panels cannot retain monitor-sized images.
pub(crate) fn surface(source: &Pixels, size: [u32; 2], dpi: f32, edited: bool) -> Option<Pixels> {
    if !fits(size) || !dpi.is_finite() || dpi <= 0. {
        return None;
    }
    let key = Key {
        signature: source.signature(),
        size,
        dpi,
    };
    PAIR.with_borrow_mut(|pair| {
        let slot = &mut pair[usize::from(edited)];
        if let Some(display) = slot
            && display.key == key
        {
            return display.pixels.clone();
        }
        let pixels = source
            .with_rgba(|w, h, bytes| {
                scale(bytes, [w, h], size, Some(dpi), Vec::new())
                    .map(|rgba| Pixels::from_rgba(size[0], size[1], rgba))
            })
            .flatten();
        *slot = Some(Display {
            key,
            pixels: pixels.clone(),
        });
        pixels
    })
}

fn sample(i: usize, source: usize, output: usize) -> usize {
    ((2 * i + 1) * source) / (2 * output)
}

/// Opaque video and map frames need neither a checkerboard nor alpha repair.
pub(crate) fn opaque_frame(
    frame: image::RgbaImage,
    size: [u32; 2],
    spare: Vec<u8>,
) -> ([u32; 2], Vec<u8>) {
    let source = [frame.width(), frame.height()];
    if size != source
        && fits(size)
        && let Some(data) = scale(frame.as_raw(), source, size, None, spare)
    {
        return (size, data);
    }
    (source, frame.into_raw())
}

fn scale(
    bytes: &[u8],
    [w, h]: [u32; 2],
    size: [u32; 2],
    checker: Option<f32>,
    mut buffer: Vec<u8>,
) -> Option<Vec<u8>> {
    let [width, height] = size.map(|n| n as usize);
    let source = bytes.as_chunks::<4>().0;
    if w == 0 || h == 0 || source.len() != w as usize * h as usize {
        return None;
    }
    let x_index: Vec<usize> = (0..width).map(|x| sample(x, w as usize, width)).collect();
    buffer.resize(width * height * 4, 0);
    let pixels = buffer.as_chunks_mut::<4>().0;
    let tile = 10. * checker.unwrap_or(1.);
    let mut prior = None;
    for y in 0..height {
        let sy = sample(y, h as usize, height);
        let shade = if checker.is_some() {
            ((y as f32 + 0.5) / tile) as usize & 1
        } else {
            0
        };
        if prior == Some((sy, shade)) {
            pixels.copy_within((y - 1) * width..y * width, y * width);
            continue;
        }
        prior = Some((sy, shade));
        let input = &source[sy * w as usize..][..w as usize];
        let output = &mut pixels[y * width..][..width];
        if checker.is_none() {
            for (dest, &sx) in output.iter_mut().zip(&x_index) {
                *dest = input[sx];
            }
            continue;
        }
        for (x, dest) in output.iter_mut().enumerate() {
            let rgba = input[x_index[x]];
            *dest = match rgba[3] {
                255 => rgba,
                0 if ((x as f32 + 0.5) / tile) as usize & 1 == shade => [30, 30, 35, 255],
                0 => [41, 41, 48, 255],
                // Keep Rune's color-managed blend for semi-transparent layers.
                _ => return None,
            };
        }
    }
    Some(buffer)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn streamed_opaque_frames_match_stills_and_reuse_a_buffer() {
        let raw = vec![71, 8, 24, 255, 7, 0, 100, 255];
        let image = image::RgbaImage::from_raw(2, 1, raw.clone()).unwrap();
        let still = Pixels::from_rgba(2, 1, raw);
        let spare = vec![64; 17 * 15 * 4];
        let addr = spare.as_ptr();
        let (size, frame) = opaque_frame(image.clone(), [17, 15], spare);
        assert_eq!(size, [17, 15]);
        assert_eq!(frame.as_ptr(), addr);
        assert_eq!(frame, surface(&still, [17, 15], 1., false).unwrap().rgba());
        assert_eq!(opaque_frame(image, [8192, 8192], frame).0, [2, 1]);
    }

    #[test]
    fn wipe_reuses_display_but_new_paint_and_zoom_invalidate_it() {
        let src = Pixels::from_rgba(2, 1, vec![4, 5, 6, 255, 1, 2, 3, 255]);
        let first = surface(&src, [5, 1], 1., false).unwrap();
        let same = surface(&src, [5, 1], 1., false).unwrap();
        assert_eq!(first.signature(), same.signature());
        assert_eq!(
            first.rgba().as_chunks::<4>().0,
            &[
                [4, 5, 6, 255],
                [4, 5, 6, 255],
                [1, 2, 3, 255],
                [1, 2, 3, 255],
                [1, 2, 3, 255]
            ]
        );
        let zoom = surface(&src, [4, 1], 1., false).unwrap();
        assert_ne!(first.signature(), zoom.signature());
        src.set(2, 1, vec![1, 2, 3, 255, 4, 5, 6, 255]);
        let next = surface(&src, [4, 1], 1., false).unwrap();
        assert_ne!(zoom.signature(), next.signature());
        assert_eq!(&next.rgba()[..4], &[1, 2, 3, 255]);
    }

    #[test]
    fn checker_is_display_only_and_fractional_alpha_uses_native_blending() {
        let src = Pixels::from_rgba(1, 1, vec![9, 8, 7, 0]);
        let shown = surface(&src, [21, 21], 2., true).unwrap().rgba();
        assert_eq!(&shown[..4], &[30, 30, 35, 255]);
        assert_eq!(&shown[80..84], &[41, 41, 48, 255]);
        assert_eq!(src.rgba(), vec![9, 8, 7, 0]);
        assert!(surface(&src, [5000, 5000], 1., true).is_none());
        let soft = Pixels::from_rgba(1, 1, vec![9, 8, 7, 128]);
        assert!(surface(&soft, [5, 5], 1., true).is_none());
    }
}
