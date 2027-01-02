//! Search metadata once per query and decode only the active page.
use super::Textures;
use crate::{Project, Studio, ui::*};
use rune::{Color, El, Pixels, ScrollSpec, col, row};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

const PAGE: usize = 8;
#[derive(serde::Deserialize)]
pub struct Asset {
    #[serde(rename = "id")]
    pub key: String,
    pub pack: String,
    pub width: u32,
    pub height: u32,
}

impl Asset {
    pub fn path(&self, root: &Path) -> PathBuf {
        root.join("originals")
            .join(&self.pack)
            .join(format!("{}.png", self.key))
    }
    pub fn group(&self) -> &str {
        self.pack.split('-').nth(1).unwrap_or("other")
    }
}

fn name(group: &str) -> &str {
    match group {
        "" => "All groups",
        "areas" => "Fields",
        "battle" => "Battle",
        "spells" => "Spells",
        "camp" => "Camp",
        "dauna" => "Dauna",
        "glaus" => "Mt. Glaus",
        "journey" => "Journey",
        "lettering" => "Fonts & lettering",
        "map" => "World map",
        "mcneil" => "McNeil",
        "menus" => "Menus",
        "portraits" => "Portraits",
        "party" => "Party",
        "shop" => "Shop",
        "terrain" => "Terrain",
        "title" => "Title screen",
        "wide" => "Widescreen",
        "woods" => "Woods",
        "commands" => "Command icons",
        "steelshore" => "Steel Shore",
        "steelpier" => "Steel pier",
        "fieldviews" => "Field views",
        "icons" => "Icons",
        _ => group,
    }
}

struct Spell {
    caption: String,
    keywords: String,
}

impl Spell {
    fn new(aliases: &[(u16, String)]) -> Option<Self> {
        let (_, caption) = aliases.first()?;
        let keywords = aliases
            .iter()
            .map(|(id, name)| format!("{} #{id}", name.to_lowercase()))
            .collect::<Vec<_>>()
            .join(" ");
        Some(Self {
            caption: caption.clone(),
            keywords,
        })
    }
}

pub(super) enum Target {
    Key(String, String),
    Pack(String),
    Edition(String),
}

impl Textures {
    pub fn original_path(&self, project: &Project, key: &str) -> Option<PathBuf> {
        let items = &self.browser.items;
        items
            .get(self.current)
            .filter(|asset| asset.key == key)
            .or_else(|| items.iter().find(|asset| asset.key == key))
            .map(|asset| asset.path(&project.root))
    }

    /// Resolve the draw's actual owner and preserve the dirty-document guard.
    pub fn open_key(s: &mut Studio, key: &str, edition: &str) -> bool {
        Self::open_target(s, Target::Key(key.into(), edition.into()))
    }

    pub(crate) fn open_pack(s: &mut Studio, part: &str) -> bool {
        Self::open_target(s, Target::Pack(format!("faithful-{part}")))
    }

    pub(crate) fn open_edition(s: &mut Studio, name: &str) -> bool {
        Self::open_target(s, Target::Edition(name.to_owned()))
    }

    pub(super) fn open_target(s: &mut Studio, target: Target) -> bool {
        #[cfg(target_arch = "wasm32")]
        if s.textures.browser.items.is_empty() {
            s.textures.requested = Some(target);
            s.textures.error.clear();
            return true;
        }
        #[cfg(target_arch = "wasm32")]
        if matches!(
            s.textures.task,
            Some(super::network::Task::Import(..) | super::network::Task::Cook(..))
        ) {
            return false;
        }
        let editor = &mut s.textures;
        let browser = &mut editor.browser;
        if browser.items.is_empty() {
            return false;
        }
        let (index, edition) = match target {
            Target::Edition(edition) => {
                let index = if editor.doc.is_some() {
                    editor.current
                } else {
                    browser.initial_page(&s.project)
                };
                (index, Some(edition))
            }
            Target::Pack(pack) => {
                let indices: Vec<_> = browser
                    .items
                    .iter()
                    .enumerate()
                    .filter_map(|(i, asset)| (asset.pack == pack).then_some(i))
                    .collect();
                let Some(&first) = indices.first() else {
                    return false;
                };
                browser.reveal(&s.project, pack, indices);
                (first, None)
            }
            Target::Key(key, edition) => {
                let Some(index) = browser.items.iter().position(|asset| asset.key == key) else {
                    return false;
                };
                browser.reveal(&s.project, key, vec![index]);
                (index, Some(edition))
            }
        };
        Self::choose(s, index, edition);
        true
    }
}

#[derive(Default)]
pub struct Browser {
    spells: HashMap<String, Spell>,
    pub items: Vec<Asset>,
    groups: BTreeMap<String, Vec<usize>>,
    visible: Vec<usize>,
    query: String,
    group: String,
    page: usize,
    thumbs: Vec<Option<Pixels>>,
    #[cfg(target_arch = "wasm32")]
    loading: Vec<Option<crate::web::Job<Vec<u8>>>>,
}
impl Browser {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new(project: &Project) -> Result<Self, String> {
        let path = project.root.join("originals/textures.json");
        let file = crate::storage::read(&path).map_err(|e| format!("{} · {e}", path.display()))?;
        let items: Vec<Asset> = serde_json::from_slice(&file).map_err(|e| e.to_string())?;
        let mut browser = Self::empty(&project.root);
        for (index, item) in items.iter().enumerate() {
            browser.index(index, item)?;
        }
        browser.items = items;
        browser.finish()
    }

    pub(super) fn empty(root: &Path) -> Self {
        let spells = crate::effects::spell_keys(root)
            .into_iter()
            .filter_map(|(key, aliases)| Spell::new(&aliases).map(|spell| (key, spell)))
            .collect();
        Self {
            spells,
            ..Self::default()
        }
    }

    pub(super) fn index(&mut self, index: usize, asset: &Asset) -> Result<(), String> {
        if !asset.pack.starts_with("faithful-")
            || !asset
                .pack
                .bytes()
                .chain(asset.key.bytes())
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            return Err("Invalid texture path in originals/textures.json".into());
        }
        let group = asset.group();
        if let Some(indices) = self.groups.get_mut(group) {
            indices.push(index);
        } else {
            self.groups.insert(group.into(), vec![index]);
        }
        // Keep a shared field draw in both filters without changing its owning pack.
        if group != "spells" && self.spells.contains_key(&asset.key) {
            self.groups.entry("spells".into()).or_default().push(index);
        }
        Ok(())
    }

    pub(super) fn finish(self) -> Result<Self, String> {
        if self.items.is_empty() {
            return Err("The project has no indexed textures.".into());
        }
        Ok(self)
    }

    pub(super) fn initial_page(&mut self, project: &Project) -> usize {
        let current = self
            .items
            .iter()
            .position(|a| a.key == "40x48-570d1eb6246e8e6c")
            .unwrap_or(0);
        self.group = self.items[current].group().to_owned();
        self.search();
        let page = self
            .visible
            .iter()
            .position(|&i| i == current)
            .unwrap_or_default()
            / PAGE;
        self.set_page(project, page);
        current
    }

    fn reveal(&mut self, project: &Project, query: String, visible: Vec<usize>) {
        self.query = query;
        self.group.clear();
        self.visible = visible;
        self.set_page(project, 0);
    }

    fn search(&mut self) {
        let q = self.query.to_lowercase();
        let terms: Vec<_> = q
            .split_whitespace()
            .map(|word| {
                let term = word
                    .strip_suffix(".zip")
                    .or_else(|| word.strip_suffix(".pk4"))
                    .unwrap_or(word);
                let labels: Vec<_> = self
                    .groups
                    .keys()
                    .filter(|group| name(group).to_ascii_lowercase().contains(term))
                    .map(String::as_str)
                    .collect();
                (term, labels)
            })
            .collect();
        self.visible.clear();
        if self.group.is_empty() {
            self.visible.extend(0..self.items.len());
        } else if let Some(indices) = self.groups.get(&self.group) {
            self.visible.extend_from_slice(indices);
        }
        if terms.is_empty() {
            return;
        }
        self.visible.retain(|&index| {
            let r = &self.items[index];
            terms.iter().all(|(t, labels)| {
                r.pack.contains(t)
                    || r.key.contains(t)
                    || (!labels.is_empty() && labels.contains(&r.group()))
                    || self
                        .spells
                        .get(&r.key)
                        .is_some_and(|spell| "spells".contains(t) || spell.keywords.contains(t))
            })
        });
    }

    fn page_items(&self) -> impl Iterator<Item = &Asset> {
        self.visible
            .iter()
            .skip(self.page * PAGE)
            .take(PAGE)
            .map(|&i| &self.items[i])
    }

    fn set_page(&mut self, _project: &Project, page: usize) {
        self.page = page.min(self.visible.len().saturating_sub(1) / PAGE);
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.thumbs = self
                .page_items()
                .map(|item| load(&item.path(&_project.root)).ok())
                .collect();
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.loading.clear();
            self.thumbs = self.page_items().map(|_| None).collect();
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub(super) fn poll(&mut self, project: &Project) -> bool {
        if self.loading.is_empty() && !self.thumbs.is_empty() {
            self.loading = self
                .page_items()
                .map(|item| Some(crate::web::fetch(&item.path(&project.root))))
                .collect();
        }
        let mut changed = false;
        for (job, thumb) in self.loading.iter_mut().zip(&mut self.thumbs) {
            let Some(result) = job.as_mut().and_then(crate::web::Job::take) else {
                continue;
            };
            *job = None;
            if let Ok(bytes) = result
                && let Ok(image) = image::load_from_memory(&bytes)
            {
                *thumb = Some(pixels(&image.into_rgba8()));
                changed = true;
            }
        }
        changed
    }

    fn filter(&mut self, project: &Project) {
        self.search();
        self.set_page(project, 0);
    }
    pub fn view(&self, current: usize) -> El {
        let all = (
            String::new(),
            format!("{} · {}", name(""), self.items.len()),
        );
        let options = std::iter::once(all)
            .chain(
                self.groups
                    .iter()
                    .map(|(key, rows)| (key.clone(), format!("{} · {}", name(key), rows.len()))),
            )
            .collect();
        let left = panel()
            .w(214.)
            .h_full()
            .px(10.)
            .py(10.)
            .gap(7.)
            .child(
                select("textures.group", name(&self.group), options, |s, group| {
                    let b = &mut s.textures.browser;
                    b.group = group;
                    b.filter(&s.project);
                })
                .w_full(),
            )
            .child(
                search(
                    "textures.search",
                    &self.query,
                    "Key, spell, group or size",
                    |s, q| {
                        let b = &mut s.textures.browser;
                        b.query = q;
                        if !b.query.is_empty() {
                            b.group.clear();
                        }
                        b.filter(&s.project);
                    },
                )
                .w_full(),
            )
            .child(txt(
                format!(
                    "{} asset{}",
                    self.visible.len(),
                    if self.visible.len() == 1 { "" } else { "s" }
                ),
                12.,
                MUTED,
            ));
        let offset = self.page * PAGE;
        let mut items = col()
            .key(format!(
                "textures.page-{offset}-{}",
                self.visible.get(offset).copied().unwrap_or_default()
            ))
            .w_full()
            .grow(1.)
            .min_h(0.)
            .gap(5.)
            .scroll(ScrollSpec::default());
        for (i, thumb) in self.thumbs.iter().enumerate() {
            let index = self.visible[offset + i];
            let item = &self.items[index];
            let selected = index == current;
            let mut line = row()
                .w_full()
                .h(48.)
                .items_center()
                .gap(9.)
                .px(6.)
                .radius(6.)
                .key(format!("textures.asset-{index}"))
                .role("button")
                .label(&item.key)
                .fill(Color::srgb(if selected { BORDER } else { PANEL }))
                .on_press(move |s: &mut Studio| Textures::choose(s, index, None));
            if let Some(thumb) = thumb {
                line = line.child(picture(thumb).w(38.).h(38.));
            }
            let hash = item.key.split_once('-').map_or(&item.key[..], |(_, s)| s);
            let name = name(item.group());
            let caption = if let Some(spell) = self.spells.get(&item.key) {
                spell.caption.clone()
            } else if self.group.is_empty() {
                name.to_owned()
            } else {
                format!("{} × {}", item.width, item.height)
            };
            items = items.child(
                line.child(
                    col()
                        .gap(3.)
                        .child(txt(caption, 13., if selected { ACCENT } else { TEXT }))
                        .child(txt(hash, 11., MUTED)),
                ),
            );
        }
        let page = self.page;
        let pages = self.visible.len().div_ceil(PAGE).max(1);
        left.child(items).child(
            row()
                .items_center()
                .gap(7.)
                .child(button("textures.prev", "‹", false, move |s| {
                    s.textures
                        .browser
                        .set_page(&s.project, page.saturating_sub(1))
                }))
                .child(txt(format!("{} / {pages}", page + 1), 12., TEXT).grow(1.))
                .child(button("textures.next", "›", false, move |s| {
                    s.textures.browser.set_page(&s.project, page + 1)
                })),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_spell_keeps_its_field_archive_and_aliases() {
        let mut browser = Browser::default();
        let spell = Spell::new(&[(9, "Chlorine".into()), (10, "Alias".into())]).unwrap();
        browser.spells.insert("b".into(), spell);
        for (key, pack) in [
            ("a", "faithful-spells-01"),
            ("b", "faithful-dauna-03"),
            ("c", "faithful-dauna-03"),
        ] {
            let item = Asset {
                key: key.into(),
                pack: pack.into(),
                width: 16,
                height: 16,
            };
            browser.index(browser.items.len(), &item).unwrap();
            browser.items.push(item);
        }
        browser.group = "spells".into();
        browser.search();
        assert_eq!(browser.visible, [0, 1]);
        for q in ["chlorine", "ALIAS", "#10", "faithful-dauna-03.pk4"] {
            browser.query = q.into();
            browser.search();
            assert_eq!(browser.visible, [1]);
        }
        assert_eq!(browser.items[1].pack, "faithful-dauna-03");
    }
}
