//! Rehearse a cue alongside a local mono or stereo recording at score speed.
use crate::media::recording::Samples;

pub struct Backing {
    pub name: String,
    pub mix: u8,
    pub samples: Samples,
}

impl Backing {
    pub fn decode(name: String, data: &[u8]) -> Result<Self, String> {
        Ok(Self {
            name,
            mix: 35,
            samples: Samples::decode(data)?,
        })
    }

    pub fn mix_into(&self, output: &mut [[f32; 2]], phase: &mut f64, speed: f64) {
        let count = self.samples.pcm.len() / self.samples.channels;
        let step = speed * f64::from(self.samples.rate) / f64::from(super::render::RATE);
        let gain = f32::from(self.mix) / 100. / 32768.;
        for frame in output {
            let i = *phase as usize;
            if i >= count {
                break;
            }
            for (c, x) in frame.iter_mut().enumerate() {
                let read = |j| {
                    f32::from(
                        self.samples.pcm[j * self.samples.channels + c % self.samples.channels],
                    )
                };
                let a = read(i);
                let b = read((i + 1).min(count - 1));
                *x += gain * (a + (b - a) * phase.fract() as f32);
            }
            *phase += step;
        }
    }
}
