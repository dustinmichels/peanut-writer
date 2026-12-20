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
            _ => None,
        })
    }

    fn list(&self, _: &str) -> Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

pub const PEANUT_SVG: &[u8] = include_bytes!("../assets/peanut.svg");
