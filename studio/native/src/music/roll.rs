use super::{
    Music, Session,
    midi::{Note, Score},
};
use crate::{Studio, ui::*};
use rune::{Color, El, Phase, Shape, canvas};

const COLORS: [u32; 16] = [
    ACCENT, GOLD, 0x9acde5, 0xd9a4d5, 0xd5e782, 0xe9a287, 0x96a6e2, 0x8be3d3, 0xefe181, 0xd992ad,
    0xa6d284, 0xcbb2ee, 0xd2c6ad, 0xef948d, 0x81d0a6, 0x9dbdc4,
];

#[derive(Clone, Copy)]
struct Roll {
    size: [f32; 2],
    start: f64,
    span: f64,
    top: u8,
    row: f32,
}

impl Roll {
    fn new(score: &Score, size: [f32; 2], cursor: f64, zoom: bool) -> Self {
        let span = if zoom {
            score.duration.min(10.)
        } else {
            score.duration
        };
        let start = (cursor - span / 2.).clamp(0., score.duration - span);
        let (lo, hi) = score.pitch_range;
        Self {
            size,
            start,
            span,
            top: hi + 3,
            row: size[1] / f32::from(hi - lo + 7),
        }
    }

    fn x(self, t: f64) -> f32 {
        ((t - self.start) / self.span) as f32 * self.size[0]
    }

    fn bounds(self, n: &Note) -> Option<[f32; 4]> {
        if n.end < self.start || n.start > self.start + self.span {
            return None;
        }
        let x = self.x(n.start).max(0.);
        let y = f32::from(self.top - n.values.key) * self.row;
        let w = (self.x(n.end) - x).max(2.).min(self.size[0] - x);
        Some([x, y, w, (self.row - 0.6).max(2.)])
    }

    fn hit(self, doc: &Session, x: f32, y: f32) -> Option<usize> {
        let selected = doc.score.notes[doc.selected].channel;
        doc.score
            .notes_in(self.start, self.start + self.span)
            .filter(|(_, n)| {
                self.bounds(n).is_some_and(|[left, top, w, h]| {
                    x >= left - 0.5 && x <= left + w + 0.5 && y >= top && y <= top + h + 0.5
                })
            })
            .min_by_key(|(_, n)| n.channel != selected)
            .map(|(i, _)| i)
    }

    fn shape(self, doc: &Session, cursor: f64) -> Shape {
        let [w, h] = self.size;
        let selected = &doc.score.notes[doc.selected];
        let mut shape = Shape::new();
        for bar in 1..16 {
            let color = if bar % 4 == 0 { BORDER } else { RAISED };
            shape = shape.rect([w * bar as f32 / 16., 0., 1., h], Color::srgb(color));
        }
        for key in (0..=self.top).step_by(12) {
            let y = f32::from(self.top - key) * self.row;
            if y < h {
                shape = shape.rect([0., y, w, 1.], Color::srgb(RAISED));
            }
        }
        let audible: [_; 16] = std::array::from_fn(|i| doc.score.audible(i));
        for (_, n) in doc.score.notes_in(self.start, self.start + self.span) {
            let Some(rect) = self.bounds(n) else { continue };
            let alpha = if !audible[n.channel] {
                0.14
            } else if selected.channel == n.channel {
                1.
            } else {
                0.48
            };
            shape = shape.rect(rect, Color::srgb(COLORS[n.channel]).alpha(alpha));
        }
        if let Some([x, y, width, height]) = self.bounds(selected) {
            let left = (x - 1.5).max(0.);
            let right = (x + width + 1.5).min(w);
            shape = shape
                .rect(
                    [left, y - 1.5, right - left, height + 3.],
                    Color::srgb(TEXT),
                )
                .rect([x, y, width, height], Color::srgb(0x675cae));
        }
        shape.rect(
            [self.x(cursor).min((w - 2.).max(0.)), 0., 2., h],
            Color::srgb(GOLD),
        )
    }
}

impl Music {
    pub(super) fn roll(&self, doc: &Session, height: f32) -> El {
        let roll = Roll::new(&doc.score, self.chart, self.cursor, self.zoom);
        canvas(roll.shape(doc, self.cursor))
            .key("music.roll")
            .label("Piano roll")
            .w_full()
            .h(height)
            .fill(Color::srgb(BG))
            .on_layout_tx(|s: &mut Studio, [_, _, w, h], _| s.music.chart = [w.max(1.), h.max(1.)])
            .on_drag(move |s: &mut Studio, d, _| {
                if !matches!(d.phase, Phase::Down) {
                    return;
                }
                let m = &mut s.music;
                let Some(doc) = &m.session else { return };
                if let Some(index) = roll.hit(doc, d.x, d.y) {
                    m.select(index, true);
                } else {
                    m.seek(roll.start + f64::from((d.x / d.w.max(1.)).clamp(0., 1.)) * roll.span);
                }
            })
    }

    pub(super) fn wave(&self, pcm: &[i16]) -> El {
        let width = self.chart[0];
        let stride = pcm.len().div_ceil((width as usize / 2).max(1));
        let mut shape = Shape::new();
        let step = width / pcm.len().div_ceil(stride) as f32;
        for (i, chunk) in pcm.chunks(stride).enumerate() {
            let peak = chunk
                .iter()
                .map(|x| x.unsigned_abs())
                .max()
                .unwrap_or_default();
            let h = (f32::from(peak) * 58. / 32768.).max(1.);
            shape = shape.rect(
                [i as f32 * step, (60. - h) / 2., (step - 1.).max(1.), h],
                Color::srgb(ACCENT),
            );
        }
        canvas(shape).w_full().h(60.).fill(Color::srgb(BG))
    }
}
