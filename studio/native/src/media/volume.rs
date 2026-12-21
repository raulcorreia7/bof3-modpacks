//! Listening level only. Never change decoded samples or exported gain.
use crate::{Studio, ui::*};
#[cfg(not(target_arch = "wasm32"))]
use rodio::Sink;
use rune::{Color, El, Shape, canvas, row, shape::LineCap};

#[derive(Clone, Copy)]
pub(crate) struct Volume {
    last_audible: u8,
    muted: bool,
}

impl Default for Volume {
    fn default() -> Self {
        Self::new(65)
    }
}

impl Volume {
    pub fn new(level: u8) -> Self {
        Self {
            last_audible: level.clamp(1, 100),
            muted: level == 0,
        }
    }

    pub fn percent(self) -> u8 {
        if self.muted { 0 } else { self.last_audible }
    }

    fn toggle_level(self) -> u8 {
        if self.muted { self.last_audible } else { 0 }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn apply(self, sink: &Sink) {
        sink.set_volume(f32::from(self.percent()) / 100.);
    }

    pub fn set_level(&mut self, level: u8) {
        self.muted = level == 0;
        if !self.muted {
            self.last_audible = level.min(100);
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn set(&mut self, level: u8, sink: Option<&Sink>) {
        self.set_level(level);
        if let Some(sink) = sink {
            self.apply(sink);
        }
    }

    fn speaker(self) -> El {
        let ink = Color::srgb(if self.muted { GOLD } else { ACCENT });
        let cone = Shape::new().fill_svg("M1 7 H5 L10 3 V17 L5 13 H1 Z", ink);
        let waves = match self.percent() {
            0 => "M13 7.5 L18 12.5 M18 7.5 L13 12.5",
            1..=49 => "M13 7 Q16 10 13 13",
            _ => "M13 7 Q16 10 13 13 M16 4 Q22 10 16 16",
        };
        canvas(cone.stroke_svg(waves, 1.65, LineCap::Round, ink)).size(20., 20.)
    }

    pub fn controls(self, scope: &str, change: impl Fn(&mut Studio, u8) + Copy + 'static) -> El {
        let action = if self.muted { "Unmute" } else { "Mute" };
        let percent = self.percent();
        row()
            .key(format!("{scope}.sound"))
            .items_center()
            .gap(7.)
            .child(
                control(format!("{scope}.mute"), action, self.muted)
                    .px(7.)
                    .justify_center()
                    .child(self.speaker())
                    .on_press(move |s: &mut Studio| change(s, self.toggle_level())),
            )
            .child(
                slider(
                    format!("{scope}.volume"),
                    f32::from(percent),
                    0.,
                    100.,
                    move |s, value| change(s, value.round() as u8),
                )
                .label(format!("Playback volume {percent}%"))
                .w(116.),
            )
            .child(
                txt(
                    format!("{percent}%"),
                    12.,
                    if self.muted { GOLD } else { TEXT },
                )
                .w(34.),
            )
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::media::{Player, View};
    use rodio::buffer::SamplesBuffer;

    #[test]
    fn live_sink_mutes_and_restores_samples_without_restarting() {
        let (sink, mut output) = Sink::new_idle();
        let mut volume = Volume::new(65);
        volume.apply(&sink);
        sink.append(SamplesBuffer::new(1, 8000, vec![0.5_f32; 4096]));
        // Rodio updates its gain every 5 ms, so sample a little later.
        let mut sample = || output.nth(80).unwrap();
        assert_eq!(sample(), 0.325);
        volume.set(36, Some(&sink));
        assert_eq!(sample(), 0.18);
        volume.set(volume.toggle_level(), Some(&sink));
        assert_eq!(sample(), 0.);
        volume.set(0, Some(&sink));
        volume.set(volume.toggle_level(), Some(&sink));
        assert_eq!(sample(), 0.18);
        volume.set(0, Some(&sink));
        volume.set(27, Some(&sink));
        assert_eq!(sample(), 0.135);
        assert_eq!(sink.len(), 1);
        assert!(!sink.is_paused());
    }

    #[test]
    fn pair_uses_legacy_sound_and_preserves_level_across_reloads() {
        let mut player = Player {
            sources: vec!["a.webm".into(), "b.webm".into()],
            view: View::Pair,
            ..Player::default()
        };
        assert_eq!(player.primary(), player.sources[0]);
        player.set_volume(44);
        player.view = View::Revamp;
        assert_eq!(player.primary(), player.sources[1]);
        player.set_volume(0);
        player.clear();
        let (sink, _output) = Sink::new_idle();
        player.volume.apply(&sink);
        assert_eq!(sink.volume(), 0.);
        player.set_volume(player.volume.toggle_level());
        player.volume.apply(&sink);
        assert_eq!(sink.volume(), 0.44);
    }
}
