use super::*;
use crate::sources::motion::Motion;

impl Motion {
    pub(super) fn tools(&self) -> El {
        let tag = &self.tags[self.selected];
        toolbar()
            .child(
                select_lazy(
                    "sources.motion.tags",
                    tag.name.clone(),
                    |s| {
                        let Some(motion) = s
                            .sources
                            .doc
                            .as_ref()
                            .and_then(|d| d.preview.as_ref().ok())
                            .and_then(|p| p.motion.as_ref())
                        else {
                            return vec![];
                        };
                        motion
                            .tags
                            .iter()
                            .enumerate()
                            .map(|(i, tag)| {
                                (
                                    i.to_string(),
                                    format!("{} · {} frames", tag.name, tag.to - tag.from + 1),
                                )
                            })
                            .collect()
                    },
                    |s, value| {
                        if let Ok(i) = value.parse()
                            && let Some(motion) = s.sources.motion()
                        {
                            motion.choose(i);
                            s.sources.canvas.fit();
                        }
                    },
                )
                .min_w(0.)
                .grow(1.),
            )
            .child(txt(format!("{} ms", self.duration()), 12., MUTED))
            .child(button(
                "sources.motion.overview",
                if self.show_sheet {
                    "Show frames"
                } else {
                    "Show atlas"
                },
                self.show_sheet,
                |s| {
                    if let Some(motion) = s.sources.motion() {
                        motion.clock.deadline = None;
                        motion.show_sheet = !motion.show_sheet;
                        s.sources.canvas.fit();
                    }
                },
            ))
    }

    pub(super) fn controls(&self) -> El {
        self.clock
            .transport("sources.motion", &self.tags[self.selected], |s, command| {
                if let Some(motion) = s.sources.motion() {
                    motion.control(command);
                }
            })
    }
}
