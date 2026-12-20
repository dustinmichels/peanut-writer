//! The citation manager: the open document's references (its BibLaTeX file, `Name.bib`)
//! listed, edited, imported and looked up, and the dialogs and pane that do it (a port of the
//! original's internal/citations and frontend/src/features/citations). Rendering citations is
//! `render`'s and works without it.

pub mod bib;
mod citation_dialog;
mod import_dialog;
pub mod lookup;
mod reference_form;
mod references_pane;
pub mod refs;
mod style_dialog;
pub mod zotero;

use std::path::Path;

use gpui::{App, Div, ElementId, Entity, SharedString, Stateful, div, prelude::*, px};
use theme::theme;

use crate::{
    text_field::TextField,
    ui::{icon, tooltip},
};

pub use citation_dialog::{CitationDialog, CitationEvent};
pub use import_dialog::{ImportDialog, ImportEvent};
pub use reference_form::{ReferenceForm, ReferenceFormEvent};
pub use references_pane::{ReferencesPane, ReferencesPaneEvent};
pub use refs::Reference;
pub use style_dialog::{StyleDialog, StyleEvent};

/// The document's BibLaTeX file at `p`; "" when it has none yet.
pub fn read(p: &Path) -> Result<String, String> {
    match std::fs::read(p) {
        Ok(b) => Ok(String::from_utf8_lossy(&b).into_owned()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(format!("Couldn't read {}: {e}", p.display())),
    }
}

/// Writes `b` to the BibLaTeX file at `p`, or removes it when `b` holds no reference.
pub fn write(p: &Path, b: &str) -> Result<(), String> {
    let r = if bib::entries(b).is_empty() {
        match std::fs::remove_file(p) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    } else {
        crate::atomicfile::write(p, b.as_bytes())
    };
    r.map_err(|e| format!("Couldn't save the references: {e}"))
}

/// The web page a reference links to, if its URL is one.
pub fn website(r: &Reference) -> Option<&str> {
    let u = r.url.as_str();
    let (scheme, address) = u.split_once("://")?;
    (!address.is_empty()
        && (scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")))
    .then_some(u)
}

#[test]
fn website_only_accepts_web_addresses() {
    for (url, allowed) in [
        ("HTTP://x", true),
        ("https://例子.com", true),
        ("file:///tmp/test", false),
        ("文献の場所", false),
    ] {
        let r = Reference {
            url: url.into(),
            ..Default::default()
        };
        assert_eq!(website(&r), allowed.then_some(url));
    }
}

/// The kinds of file a reference's link opens in their app. Others (an app, a script) are only
/// shown in Finder: a document from someone else could link to anything.
const VIEWABLE: &[&str] = &[
    "pdf", "epub", "djvu", "html", "htm", "txt", "md", "rtf", "doc", "docx", "odt", "ppt", "pptx",
    "xls", "xlsx", "csv", "png", "jpg", "jpeg", "gif", "webp", "tif", "tiff", "mp3", "m4a", "wav",
    "mp4", "mov",
];

/// Opens the file `r` links to (its `file` field; a relative path is from the folder of `bib`)
/// in its app, or shows it in Finder if it isn't a kind of document. A file in My Library's
/// Zotero storage opens in Zotero's reader, at the page labelled `page` ("245", "ix") if it has
/// one, unless no app takes zotero:// links.
pub fn open_source_file(bib: &Path, r: &Reference, page: &str, cx: &mut App) -> Result<(), String> {
    if r.file.is_empty() {
        return Err(format!("@{} links to no file", r.key));
    }
    let f = bib.parent().unwrap_or(Path::new("")).join(&r.file);
    let info = std::fs::metadata(&f).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => format!("{} isn't there any more", f.display()),
        _ => e.to_string(),
    })?;
    if let Some(mut u) = zotero::reader_link(r, &f) {
        if let Some(n) = zotero::labelled_page(&f, page) {
            u.push_str(&format!("?page={n}"));
        }
        if std::process::Command::new("open")
            .arg(&u)
            .status()
            .is_ok_and(|s| s.success())
        {
            return Ok(());
        }
    }
    let ext = f
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if !info.is_dir() && VIEWABLE.contains(&ext.as_str()) {
        cx.open_with_system(&f);
    } else {
        cx.reveal_path(&f);
    }
    Ok(())
}

/// Where a reference came from (Zotero or entered by hand), and buttons opening the website or
/// file it links to. `on_error` hears why a file can't open.
pub(super) fn source_links(
    r: &Reference,
    bib: &Path,
    locator: &str,
    on_error: impl Fn(String, &mut App) + 'static,
) -> Div {
    let t = theme();
    let zotero = !r.zotero.is_empty();
    let id = |what: &str| SharedString::from(format!("src-{what}-{}", r.key));
    let link = |id: SharedString, name: &str, tip: String| {
        div()
            .id(id)
            .flex()
            .items_center()
            .justify_center()
            .size(px(22.))
            .rounded(px(5.))
            .cursor_pointer()
            .hover(|s| s.bg(t.hover))
            .tooltip(tooltip(tip))
            .child(icon(name).size(px(14.)))
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(4.))
        .child(
            div()
                .id(id("origin"))
                .px(px(7.))
                .rounded_full()
                .border_1()
                .border_color(if zotero { t.accent } else { t.border })
                .text_color(if zotero { t.accent_ink } else { t.muted })
                .text_size(px(11.))
                .tooltip(tooltip(if zotero {
                    format!("Copied from Zotero ({})", r.zotero)
                } else {
                    "Entered by hand".into()
                }))
                .child(if zotero { "Zotero" } else { "Manual" }),
        )
        .when_some(website(r).map(str::to_string), |d, url| {
            d.child(
                link(id("web"), "external-link", format!("Open {url}")).on_click(
                    move |_, _, cx| {
                        cx.stop_propagation();
                        cx.open_url(&url);
                    },
                ),
            )
        })
        .when(!r.file.is_empty(), |d| {
            let (r, bib, locator) = (r.clone(), bib.to_path_buf(), locator.to_owned());
            d.child(
                link(id("file"), "file-text", format!("Open {}", r.file)).on_click(
                    move |_, _, cx| {
                        cx.stop_propagation();
                        let page = zotero::locator_page(&locator);
                        if let Err(e) = open_source_file(&bib, &r, &page, cx) {
                            on_error(format!("Open file: {e}"), cx);
                        }
                    },
                ),
            )
        })
}

/// A dialog's text button, with an icon maybe; the primary one filled.
pub(crate) fn text_button(
    id: impl Into<ElementId>,
    icon_name: Option<&str>,
    label: impl Into<SharedString>,
    primary: bool,
    enabled: bool,
) -> Stateful<Div> {
    let t = theme();
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.))
        .h(px(28.))
        .px(px(12.))
        .rounded(px(7.))
        .border_1()
        .when(primary, |d| {
            d.bg(t.accent)
                .border_color(t.accent_ink)
                .text_color(gpui::white())
        })
        .when(!primary, |d| {
            d.bg(t.surface)
                .border_color(t.border_strong)
                .text_color(t.ink)
        })
        .when(enabled, |d| {
            d.cursor_pointer().hover(move |s| {
                if primary {
                    s.bg(t.accent_ink)
                } else {
                    s.bg(t.cream)
                }
            })
        })
        .when(!enabled, |d| d.opacity(0.5))
        .when_some(icon_name, |d, n| {
            d.child(
                icon(n)
                    .size(px(15.))
                    .text_color(if primary { gpui::white() } else { t.ink }),
            )
        })
        .child(label.into())
}

/// A text field in its box.
pub(crate) fn input(field: &Entity<TextField>) -> Div {
    let t = theme();
    div()
        .h(px(28.))
        .px(px(8.))
        .flex()
        .items_center()
        .rounded(px(6.))
        .border_1()
        .border_color(t.border_strong)
        .bg(t.field)
        .overflow_hidden()
        .child(field.clone())
}

/// A labelled control.
pub(crate) fn labelled(label: impl Into<SharedString>, control: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            div()
                .text_size(px(12.))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child(label.into()),
        )
        .child(control)
}

/// A checkbox's box.
pub(crate) fn checkbox(on: bool) -> Div {
    let t = theme();
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(18.))
        .rounded(px(4.))
        .border_1()
        .border_color(if on { t.accent } else { t.border_strong })
        .when(on, |d| {
            d.bg(t.accent)
                .child(icon("check").size(px(13.)).text_color(gpui::white()))
        })
}

/// A muted note under a dialog's content.
pub(crate) fn hint(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(12.))
        .text_color(theme().muted)
        .child(text.into())
}
