use super::{Effects, Mode};
use crate::{
    Project,
    compare::{Origin, Pin, Side, Source},
};

impl Effects {
    pub(crate) fn pin(&self, _: &Project, side: Side) -> Result<Pin, String> {
        let card = self.current().ok_or("Select an effect first")?;
        let title = format!("{} · {}", card.code, card.name);
        let id = format!("effect:{}:{}", card.family, card.code);
        if self.mode == Mode::Live {
            let p = self
                .live
                .playback
                .as_ref()
                .filter(|p| p.ready())
                .ok_or("Wait for the live textures")?;
            let (legacy, edition) = p.pair();
            let (pixels, variant) = if side == Side::A {
                (legacy, "Legacy")
            } else {
                (edition, crate::label(&self.live.edition))
            };
            let tick = p.stream.tick(p.transport.frame);
            let (w, h) = pixels.size();
            let (image, revision) = pixels.signature();
            let still = Source::Pixels(rune::Pixels::from_rgba(w, h, pixels.rgba()));
            return Ok(Pin::new(
                format!("{id}:live:{tick}:{variant}:{image}:{revision}"),
                format!("{title} · {variant}"),
                Origin::Layer,
                still,
            )
            .detail(format!(
                "Live preview · Frame {} · Tick {tick} · No field or HUD",
                p.transport.frame + 1
            ))
            .draws(p.keys()));
        }
        if self.mode == Mode::Video {
            let clip = card.clip.as_ref().ok_or("Missing cast recording")?;
            let legacy = Source::File(clip.original.clone());
            let revamp = clip.revamp.clone().map(Source::File);
            let video = if side == Side::B {
                revamp.clone().unwrap_or_else(|| legacy.clone())
            } else {
                legacy.clone()
            };
            let pin = Pin::new(
                format!("{id}:video:{}", side.label()),
                title,
                Origin::Recording,
                video,
            )
            .original(legacy)
            .detail(&card.detail);
            return Ok(match revamp {
                Some(file) => pin.modern(file),
                None => pin,
            });
        }
        let visual = if side == Side::A && (self.compare || self.mode == Mode::Textures) {
            self.reference.as_ref().or(self.preview.as_ref())
        } else {
            self.preview.as_ref().or(self.reference.as_ref())
        };
        let pixels = visual
            .ok_or("Wait for the selected image")?
            .as_ref()
            .map_err(Clone::clone)?;
        let mut pin = Pin::new(
            format!("{id}:image:{}", pixels.signature().0),
            title,
            Origin::Raster,
            Source::Pixels(pixels.clone()),
        )
        .detail(&card.detail);
        let original = match self.mode {
            Mode::Capture => card.capture.as_ref().map(|(p, _)| p),
            Mode::Faithful | Mode::Cutout => card.capture.as_ref().map(|(p, _)| p),
            Mode::Source | Mode::Edited => card.art.get(self.variant).map(|a| &a.source),
            _ => None,
        };
        let modern = match self.mode {
            Mode::Faithful => card.faithful.as_ref(),
            Mode::Cutout => card.cutout.as_ref(),
            Mode::Edited => card.art.get(self.variant).map(|a| &a.edit),
            _ => None,
        };
        if let Some(path) = original {
            pin = pin.original(Source::File(path.clone()));
        }
        if let Some(path) = modern {
            pin = pin.modern(Source::File(path.clone()));
        }
        Ok(pin)
    }
}
