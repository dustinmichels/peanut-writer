//! Templates and design: the Templates gallery, Customize, Save as Template, Manage Templates,
//! Document Properties and Template Studio, and the gallery thumbnails the Design ribbon shows.
//!
//! The views that change a document's own template write `Name.template.json` themselves (an
//! untitled document's stays in memory) and report the new [`Custom`] for the preview's request.

mod customize;
mod gallery;
mod inspector;
mod manage;
mod properties;
mod studio;
mod widgets;

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use gpui::{App, BorrowAppContext, Global, Image, ImageFormat};
use render::Engine;
use render::templates::{self, Custom, Template};

pub use customize::{CustomizeEvent, CustomizePane, SaveTemplateDialog, SaveTemplateEvent};
pub use gallery::{TemplatesDialog, TemplatesEvent};
pub use manage::{ManageEvent, ManageTemplates};
pub use properties::{PropertiesDialog, PropertiesEvent, read_properties, set_properties};
pub use studio::{StudioEvent, TemplateStudio};

/// Pixels a point of the gallery's sample pages: a letter page 306 px wide.
const THUMB_DENSITY: f32 = 0.5;

/// Gallery thumbnails and the fonts Typst knows, made on a background thread with an engine of
/// their own. Views showing them observe this global (`cx.observe_global::<Thumbnails>`) to
/// redraw as each one arrives.
#[derive(Default)]
pub struct Thumbnails {
    engine: Arc<Mutex<Option<Engine>>>,
    /// By template id, when its files changed and a custom template's changes: None while
    /// drawn, or when it can't be.
    images: HashMap<String, Option<Arc<Image>>>,
    fonts: Option<Arc<Vec<String>>>,
    fonts_asked: bool,
}

impl Global for Thumbnails {}

fn thumb_key(t: &Template, custom: Option<&Custom>) -> String {
    let changes = match custom {
        Some(c) if t.id == templates::CUSTOM_ID => serde_json::to_string(c).unwrap_or_default(),
        _ => String::new(),
    };
    format!("{}:{}:{changes}", t.id, t.modified)
}

/// The engine the thumbnails, fonts and Template Studio's pages share.
pub(crate) fn shared_engine(cx: &mut App) -> Arc<Mutex<Option<Engine>>> {
    match cx.try_global::<Thumbnails>() {
        Some(g) => g.engine.clone(),
        None => cx.default_global::<Thumbnails>().engine.clone(),
    }
}

/// The first page of a sample document in template `t` (the document's own, `custom`, for
/// `custom`), for the Design ribbon and the Templates dialog; None while it's drawn (the
/// [`Thumbnails`] global changes when it's ready). Drawings are cached on disk across runs.
pub fn thumbnail(t: &Template, custom: Option<&Custom>, cx: &mut App) -> Option<Arc<Image>> {
    let key = thumb_key(t, custom);
    // Reading must not touch the global mutably: that notifies its observers, who redraw.
    if let Some(img) = cx
        .try_global::<Thumbnails>()
        .and_then(|g| g.images.get(&key))
    {
        return img.clone();
    }
    let g = cx.default_global::<Thumbnails>();
    g.images.insert(key.clone(), None);
    let engine = g.engine.clone();
    let (id, custom) = (t.id.clone(), custom.cloned());
    cx.spawn(async move |cx| {
        let png = cx
            .background_executor()
            .spawn(async move {
                let mut e = engine.lock().unwrap();
                let e = e.get_or_insert_with(Engine::new);
                templates::sample_png(e, &id, custom.as_ref(), THUMB_DENSITY).ok()
            })
            .await;
        cx.update(|cx| {
            cx.update_global::<Thumbnails, _>(|g, _| {
                let img = png.map(|b| Arc::new(Image::from_bytes(ImageFormat::Png, b)));
                g.images.insert(key, img);
            })
        });
    })
    .detach();
    None
}

/// The font families Typst can use; None while they're listed (the [`Thumbnails`] global
/// changes when they are).
pub fn typst_fonts(cx: &mut App) -> Option<Arc<Vec<String>>> {
    if let Some(g) = cx.try_global::<Thumbnails>()
        && (g.fonts.is_some() || g.fonts_asked)
    {
        return g.fonts.clone();
    }
    let g = cx.default_global::<Thumbnails>();
    g.fonts_asked = true;
    let engine = g.engine.clone();
    cx.spawn(async move |cx| {
        let fonts = cx
            .background_executor()
            .spawn(async move {
                let mut e = engine.lock().unwrap();
                templates::fonts(e.get_or_insert_with(Engine::new))
            })
            .await;
        cx.update(|cx| cx.update_global::<Thumbnails, _>(|g, _| g.fonts = Some(Arc::new(fonts))));
    })
    .detach();
    None
}

/// The document's own template: from `Name.template.json` beside `md`, or None.
pub fn read_custom(md: Option<&Path>) -> Result<Option<Custom>, String> {
    md.map_or(Ok(None), |md| {
        templates::read_custom(&templates::custom_path(md))
    })
}

/// Keeps `c` as the document's own template (beside `md`; an untitled one's stays in memory),
/// tidied.
pub(crate) fn write_custom(md: Option<&Path>, c: &mut Custom) -> Result<(), String> {
    match md {
        Some(md) => templates::write_custom(&templates::custom_path(md), c),
        None => c.check(),
    }
}

/// Removes the document's own template file.
pub(crate) fn remove_custom(md: Option<&Path>) -> Result<(), String> {
    let Some(md) = md else { return Ok(()) };
    match std::fs::remove_file(templates::custom_path(md)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    }
}

/// Shows `p` in Finder.
pub(crate) fn reveal(p: &Path) {
    std::process::Command::new("open")
        .arg("-R")
        .arg(p)
        .spawn()
        .ok();
}

/// Opens a folder in Finder, creating it first.
pub(crate) fn open_folder(p: &Path) -> Result<(), String> {
    std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
    std::process::Command::new("open")
        .arg(p)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}
