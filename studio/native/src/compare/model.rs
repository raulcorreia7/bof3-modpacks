//! Session identities come from the tool that owns each asset. The preview
//! can be a rendering of a different resource than either downloadable file.
use rune::Pixels;
use std::{path::PathBuf, sync::Arc};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Side {
    A,
    B,
}

impl Side {
    pub(super) const BOTH: [Self; 2] = [Self::A, Self::B];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::A => "A",
            Self::B => "B",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Origin {
    File,
    Archive,
    Raster,
    Layer,
    Scene,
    Capture,
    Revision,
    Recording,
    Import,
}

impl Origin {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::File => "File",
            Self::Archive => "Archive",
            Self::Raster => "Raster",
            Self::Layer => "Layer",
            Self::Scene => "Scene",
            Self::Capture => "Capture",
            Self::Revision => "Revision",
            Self::Recording => "Recording",
            Self::Import => "Local file",
        }
    }
}

#[derive(Clone)]
pub(crate) enum Source {
    File(PathBuf),
    Bytes(String, Arc<[u8]>),
    Pixels(Pixels),
    #[cfg(target_arch = "wasm32")]
    Blob(String, web_sys::Blob),
}

#[derive(Clone)]
pub(crate) struct Pin {
    pub id: String,
    pub label: String,
    pub origin: Origin,
    pub detail: String,
    pub preview: Source,
    pub original: Option<Source>,
    pub modern: Option<Source>,
    pub draws: Vec<(String, String)>,
    pub revision: Option<(String, usize, Option<String>)>,
}

impl Pin {
    pub(crate) fn new(
        id: impl Into<String>,
        label: impl Into<String>,
        origin: Origin,
        preview: Source,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            origin,
            detail: String::new(),
            preview,
            original: None,
            modern: None,
            draws: vec![],
            revision: None,
        }
    }

    pub(crate) fn original(mut self, source: Source) -> Self {
        self.original = Some(source);
        self
    }

    pub(crate) fn modern(mut self, source: Source) -> Self {
        self.modern = Some(source);
        self
    }

    pub(crate) fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = detail.into();
        self
    }

    pub(crate) fn draws(mut self, draws: Vec<(String, String)>) -> Self {
        self.draws = draws;
        self
    }

    pub(crate) fn revision(
        mut self,
        id: String,
        version: usize,
        runtime_key: Option<String>,
    ) -> Self {
        self.revision = Some((id, version, runtime_key));
        self
    }
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum View {
    #[default]
    Pinned,
    Original,
    Modern,
}

impl View {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pinned => "Preview",
            Self::Original => "Original",
            Self::Modern => "Modern",
        }
    }
}

impl Source {
    pub(super) fn same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::File(a), Self::File(b)) => a == b,
            (Self::Bytes(_, a), Self::Bytes(_, b)) => Arc::ptr_eq(a, b),
            (Self::Pixels(a), Self::Pixels(b)) => a.signature() == b.signature(),
            #[cfg(target_arch = "wasm32")]
            (Self::Blob(_, a), Self::Blob(_, b)) => a == b,
            _ => false,
        }
    }
}

impl Pin {
    pub(super) fn source(&self, view: View) -> Option<&Source> {
        match view {
            View::Pinned => Some(&self.preview),
            View::Original => self.original.as_ref(),
            View::Modern => self.modern.as_ref(),
        }
    }

    pub(super) fn views(&self) -> Vec<View> {
        let mut views = Vec::with_capacity(3);
        for view in [View::Original, View::Modern, View::Pinned] {
            if let Some(source) = self.source(view)
                && !views
                    .iter()
                    .any(|&old| self.source(old).is_some_and(|s| s.same(source)))
            {
                views.push(view);
            }
        }
        views
    }

    pub(super) fn initial(&self) -> View {
        self.views()
            .into_iter()
            .find(|&v| self.source(v).is_some_and(|s| s.same(&self.preview)))
            .unwrap_or_default()
    }
}
