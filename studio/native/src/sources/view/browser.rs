use super::*;
use bof3_formats::Format;

impl Sources {
    pub(super) fn browser(&self, width: f32) -> El {
        let catalog = &self.catalog;
        let count = catalog.filtered;
        let rows = col()
            .w_full()
            .key("sources.rows")
            .growth(rune::GrowthSpec::default())
            .virtual_rows(
                catalog.rows.len(),
                32.,
                |s: &Studio, i| format!("sources.{}.{}", s.sources.catalog.generation, i).into(),
                |s: &Studio, i| s.sources.tree_row(i),
            );
        let key = format!("sources.tree.{}", catalog.generation);
        let selected = catalog
            .rows
            .iter()
            .position(|row| matches!(row, Row::File(i) if Some(*i) == self.current));
        let list = col()
            .key(&key)
            .on_mount_any(move |tx| {
                if let Some(i) = selected {
                    tx.scroll_to_instant(key.clone(), 0., i.saturating_sub(3) as f32 * 32.);
                }
            })
            .grow(1.)
            .min_h(0.)
            .w_full()
            .scroll(ScrollSpec::default())
            .child(rows);
        panel()
            .h_full()
            .w(width)
            .gap(8.)
            .padding(10.)
            .child(
                toolbar()
                    .child(txt(format!("{count} files"), 15., TEXT).grow(1.))
                    .child(button(
                        "sources.changed",
                        "Edited",
                        catalog.edited_only,
                        |s| {
                            s.sources.catalog.edited_only ^= true;
                            s.sources.filter();
                        },
                    )),
            )
            .child(
                search(
                    "sources.search",
                    &catalog.search,
                    "Search file, area or group",
                    |s, query| {
                        s.sources.catalog.search = query;
                        s.sources.filter();
                    },
                )
                .w_full()
                .on_submit(|s: &mut Studio, _| {
                    if let Some(i) = s.sources.catalog.first() {
                        s.sources.open(i, None);
                    }
                }),
            )
            .child(list)
    }

    fn tree_row(&self, i: usize) -> El {
        let Some(row) = self.catalog.rows.get(i) else {
            return spacer();
        };
        match row {
            Row::Folder(name, count) => {
                let folder = name.clone();
                let mark = if self.catalog.expanded(name) {
                    "−"
                } else {
                    "+"
                };
                let label = format!("{mark}  {name} · {}", catalog::group(name));
                control(format!("sources.folder.{name}"), &label, false)
                    .child(txt(label, 12., TEXT).grow(1.).min_w(0.).truncate())
                    .child(txt(count.to_string(), 11., MUTED))
                    .on_press(move |s: &mut Studio| {
                        let c = &mut s.sources.catalog;
                        if c.edited_only || !c.search.is_empty() {
                            c.search.clear();
                            c.edited_only = false;
                            c.collapsed.remove(&folder);
                        } else if !c.collapsed.remove(&folder) {
                            c.collapsed.insert(folder.clone());
                        }
                        s.sources.filter();
                    })
            }
            Row::File(index) => {
                let i = *index;
                let file = &self.catalog.files[i];
                let selected = self.current == Some(i);
                let changed = if selected {
                    self.doc.as_ref().is_some_and(|d| d.draft.len() > 0)
                } else {
                    self.drafts.get(&i).is_some_and(|draft| draft.len() > 0)
                };
                let name = catalog::title(&file.path);
                let ink = if selected { ACCENT } else { TEXT };
                let tag = if changed {
                    "Edited".into()
                } else {
                    size(file.bytes)
                };
                control(format!("sources.file.{i}"), name, selected)
                    .fill(Color::srgb(if selected { BORDER } else { PANEL }))
                    .border(0., Color::srgb(BORDER))
                    .gap(5.)
                    .child(txt(name, 12., ink).grow(1.).min_w(0.).truncate())
                    .child(txt(tag, 11., if changed { GOLD } else { MUTED }))
                    .on_press(move |s: &mut Studio| {
                        if let Some(file) = s.sources.catalog.files.get(i) {
                            s.navigate(&format!("sources?file={}", file.path));
                        }
                    })
            }
        }
    }

    pub(super) fn entries(&self, doc: &Document, width: f32) -> El {
        let key = format!("sources.slots.{}", doc.stem());
        let slot = doc.slot;
        let mut list = col()
            .key(&key)
            .on_mount_any(move |tx| {
                tx.scroll_to_instant(key.clone(), 0., slot.saturating_sub(5) as f32 * 37.);
            })
            .w_full()
            .min_h(0.)
            .grow(1.)
            .gap(3.)
            .scroll(ScrollSpec::default());
        for (i, &format) in doc.formats.iter().enumerate() {
            let label = short(format);
            let active = doc.slot == i;
            let changed = doc.draft.contains(i);
            let ink = if changed {
                GOLD
            } else if active {
                ACCENT
            } else {
                TEXT
            };
            let mut item = control(format!("sources.slot.{i}"), label, active)
                .px(6.)
                .gap(7.)
                .h(34.)
                .child(txt(
                    format!("{i:02}"),
                    11.,
                    if active { ACCENT } else { MUTED },
                ))
                .child(txt(label, 13., ink).min_w(0.).grow(1.).truncate());
            if changed {
                item = item.child(txt("●", 11., GOLD));
            }
            list = list.child(item.on_press(move |s: &mut Studio| {
                if let Some(doc) = &s.sources.doc {
                    s.navigate(&format!("sources?file={}&entry={i}", doc.source.path()));
                }
            }));
        }
        panel()
            .h_full()
            .w(width)
            .gap(8.)
            .padding(10.)
            .child(
                toolbar()
                    .child(txt("Entries", 15., TEXT).grow(1.))
                    .child(txt(doc.formats.len().to_string(), 12., MUTED)),
            )
            .child(list)
    }
}

fn short(format: Format) -> &'static str {
    use Format::*;
    match format {
        VramUpload => "Texture",
        ClutBlock => "Palette",
        VabHeader => "Bank header",
        VabBody => "Samples",
        SepPackage => "Music",
        CharacterSpritesLz77 | CharacterSprites => "Sprites",
        AreaMessageTable => "Dialogue",
        AreaCellGrid => "Battle grid",
        AreaScriptTable => "Area scripts",
        BattleScriptTable => "Battle scripts",
        AreaActorDefsTable => "Actors",
        AreaEncounterTable => "Encounters",
        AreaMapBundle => "Terrain",
        AreaAuxWindow => "Area data",
        SharedResourceTable => "Resources",
        CueTable => "Sound cues",
        MagicScriptTable => "Effect scripts",
        CodeImage => "Program",
        Reserve => "Reserved",
        Unclassified => "Binary",
    }
}
