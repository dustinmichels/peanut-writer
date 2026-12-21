//! Embedded assets: icons (lucide) and the mascot.

use gpui::{AssetSource, Result, SharedString};
use std::borrow::Cow;

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(match path {
            "icons/at-sign.svg" => {
                Some(Cow::Borrowed(include_bytes!("../assets/icons/at-sign.svg")))
            }
            "icons/bold.svg" => Some(Cow::Borrowed(include_bytes!("../assets/icons/bold.svg"))),
            "icons/circle-check.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/circle-check.svg"
            ))),
            "icons/circle.svg" => Some(Cow::Borrowed(include_bytes!("../assets/icons/circle.svg"))),
            "icons/library.svg" => {
                Some(Cow::Borrowed(include_bytes!("../assets/icons/library.svg")))
            }
            "icons/zap.svg" => Some(Cow::Borrowed(include_bytes!("../assets/icons/zap.svg"))),
            "icons/wrench.svg" => Some(Cow::Borrowed(include_bytes!("../assets/icons/wrench.svg"))),
            "icons/book-marked.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/book-marked.svg"
            ))),
            "icons/notebook-text.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/notebook-text.svg"
            ))),
            "icons/swatch-book.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/swatch-book.svg"
            ))),
            "icons/bookmark-plus.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/bookmark-plus.svg"
            ))),
            "icons/folder-cog.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/folder-cog.svg"
            ))),
            "icons/layout-grid.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/layout-grid.svg"
            ))),
            "icons/settings-2.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/settings-2.svg"
            ))),
            "icons/eye.svg" => Some(Cow::Borrowed(include_bytes!("../assets/icons/eye.svg"))),
            "icons/eye-off.svg" => {
                Some(Cow::Borrowed(include_bytes!("../assets/icons/eye-off.svg")))
            }
            "icons/pencil.svg" => Some(Cow::Borrowed(include_bytes!("../assets/icons/pencil.svg"))),
            "icons/share.svg" => Some(Cow::Borrowed(include_bytes!("../assets/icons/share.svg"))),
            "icons/trash-2.svg" => {
                Some(Cow::Borrowed(include_bytes!("../assets/icons/trash-2.svg")))
            }
            "icons/rust.svg" => Some(Cow::Borrowed(include_bytes!("../assets/icons/rust.svg"))),
            "icons/book-open.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/book-open.svg"
            ))),
            "icons/check.svg" => Some(Cow::Borrowed(include_bytes!("../assets/icons/check.svg"))),
            "icons/chevron-up.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/chevron-up.svg"
            ))),
            "icons/chevron-down.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/chevron-down.svg"
            ))),
            "icons/code-xml.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/code-xml.svg"
            ))),
            "icons/code.svg" => Some(Cow::Borrowed(include_bytes!("../assets/icons/code.svg"))),
            "icons/command.svg" => {
                Some(Cow::Borrowed(include_bytes!("../assets/icons/command.svg")))
            }
            "icons/focus.svg" => Some(Cow::Borrowed(include_bytes!("../assets/icons/focus.svg"))),
            "icons/file-clock.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/file-clock.svg"
            ))),
            "icons/file-code.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/file-code.svg"
            ))),
            "icons/file-down.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/file-down.svg"
            ))),
            "icons/file-plus.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/file-plus.svg"
            ))),
            "icons/file-text.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/file-text.svg"
            ))),
            "icons/file-type.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/file-type.svg"
            ))),
            "icons/folder-open.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/folder-open.svg"
            ))),
            "icons/folder.svg" => Some(Cow::Borrowed(include_bytes!("../assets/icons/folder.svg"))),
            "icons/footprints.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/footprints.svg"
            ))),
            "icons/highlighter.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/highlighter.svg"
            ))),
            "icons/image.svg" => Some(Cow::Borrowed(include_bytes!("../assets/icons/image.svg"))),
            "icons/image-off.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/image-off.svg"
            ))),
            "icons/book-x.svg" => Some(Cow::Borrowed(include_bytes!("../assets/icons/book-x.svg"))),
            "icons/indent-decrease.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/indent-decrease.svg"
            ))),
            "icons/indent-increase.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/indent-increase.svg"
            ))),
            "icons/italic.svg" => Some(Cow::Borrowed(include_bytes!("../assets/icons/italic.svg"))),
            "icons/link.svg" => Some(Cow::Borrowed(include_bytes!("../assets/icons/link.svg"))),
            "icons/list-ordered.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/list-ordered.svg"
            ))),
            "icons/list.svg" => Some(Cow::Borrowed(include_bytes!("../assets/icons/list.svg"))),
            "icons/minus.svg" => Some(Cow::Borrowed(include_bytes!("../assets/icons/minus.svg"))),
            "icons/palette.svg" => {
                Some(Cow::Borrowed(include_bytes!("../assets/icons/palette.svg")))
            }
            "icons/panel-left-close.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/panel-left-close.svg"
            ))),
            "icons/pilcrow.svg" => {
                Some(Cow::Borrowed(include_bytes!("../assets/icons/pilcrow.svg")))
            }
            "icons/plus.svg" => Some(Cow::Borrowed(include_bytes!("../assets/icons/plus.svg"))),
            "icons/redo-2.svg" => Some(Cow::Borrowed(include_bytes!("../assets/icons/redo-2.svg"))),
            "icons/refresh-cw.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/refresh-cw.svg"
            ))),
            "icons/remove-formatting.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/remove-formatting.svg"
            ))),
            "icons/save.svg" => Some(Cow::Borrowed(include_bytes!("../assets/icons/save.svg"))),
            "icons/search.svg" => Some(Cow::Borrowed(include_bytes!("../assets/icons/search.svg"))),
            "icons/separator-horizontal.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/separator-horizontal.svg"
            ))),
            "icons/sigma.svg" => Some(Cow::Borrowed(include_bytes!("../assets/icons/sigma.svg"))),
            "icons/sliders-horizontal.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/sliders-horizontal.svg"
            ))),
            "icons/square-code.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/square-code.svg"
            ))),
            "icons/strikethrough.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/strikethrough.svg"
            ))),
            "icons/table-of-contents.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/table-of-contents.svg"
            ))),
            "icons/table.svg" => Some(Cow::Borrowed(include_bytes!("../assets/icons/table.svg"))),
            "icons/text-quote.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/text-quote.svg"
            ))),
            "icons/undo-2.svg" => Some(Cow::Borrowed(include_bytes!("../assets/icons/undo-2.svg"))),
            "icons/x.svg" => Some(Cow::Borrowed(include_bytes!("../assets/icons/x.svg"))),
            "icons/unlink.svg" => Some(Cow::Borrowed(include_bytes!("../assets/icons/unlink.svg"))),
            "icons/crop.svg" => Some(Cow::Borrowed(include_bytes!("../assets/icons/crop.svg"))),
            "icons/image-plus.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/image-plus.svg"
            ))),
            "icons/image-up.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/image-up.svg"
            ))),
            "icons/locate-fixed.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/locate-fixed.svg"
            ))),
            "icons/align-left.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/align-left.svg"
            ))),
            "icons/align-center.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/align-center.svg"
            ))),
            "icons/align-right.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/align-right.svg"
            ))),
            "icons/chevron-left.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/chevron-left.svg"
            ))),
            "icons/chevron-right.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/chevron-right.svg"
            ))),
            "icons/columns-3.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/columns-3.svg"
            ))),
            "icons/rows-3.svg" => Some(Cow::Borrowed(include_bytes!("../assets/icons/rows-3.svg"))),
            "icons/arrow-up-to-line.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/arrow-up-to-line.svg"
            ))),
            "icons/arrow-down-to-line.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/arrow-down-to-line.svg"
            ))),
            "icons/arrow-left-to-line.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/arrow-left-to-line.svg"
            ))),
            "icons/arrow-right-to-line.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/arrow-right-to-line.svg"
            ))),
            "icons/quote.svg" => Some(Cow::Borrowed(include_bytes!("../assets/icons/quote.svg"))),
            "icons/file-up.svg" => {
                Some(Cow::Borrowed(include_bytes!("../assets/icons/file-up.svg")))
            }
            "icons/braces.svg" => Some(Cow::Borrowed(include_bytes!("../assets/icons/braces.svg"))),
            "icons/external-link.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/external-link.svg"
            ))),
            "icons/import.svg" => Some(Cow::Borrowed(include_bytes!("../assets/icons/import.svg"))),
            "icons/sparkles.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/sparkles.svg"
            ))),
            "icons/info.svg" => Some(Cow::Borrowed(include_bytes!("../assets/icons/info.svg"))),
            "icons/globe.svg" => Some(Cow::Borrowed(include_bytes!("../assets/icons/globe.svg"))),
            "icons/rotate-ccw.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/rotate-ccw.svg"
            ))),
            "icons/panel-left-open.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/panel-left-open.svg"
            ))),
            "icons/panel-right-open.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/panel-right-open.svg"
            ))),
            "icons/panel-right-close.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/panel-right-close.svg"
            ))),
            "icons/triangle-alert.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/triangle-alert.svg"
            ))),
            "icons/folder-search.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/folder-search.svg"
            ))),
            "icons/milestone.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/milestone.svg"
            ))),
            "icons/loader-circle.svg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/loader-circle.svg"
            ))),
            _ => None,
        })
    }

    fn list(&self, _: &str) -> Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

pub const PEANUT_SVG: &[u8] = include_bytes!("../assets/peanut.svg");
